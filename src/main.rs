#[cfg(rhyst_nocrt)]
mod wincrt;
mod codegen;
mod lexer;
mod parser;

use std::{collections::HashSet, fs, path::Path, process::Command, time::Instant};

const RUNTIME: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/rhyst-runtime"));

const TARGET: &str = if cfg!(windows) { "win64" } else { "elf64" };

const HELP: &str = "rhyst - the Rhyst compiler

  rhyst build app.rhy [-o name]                compile to a native executable
  rhyst run app.rhy [args...]                compile and run
  rhyst check app.rhy                        report errors without building
  rhyst new myapp                            create a new project folder
  rhyst test [dir]                           run every *_test.rhy
  rhyst bench app.rhy                        time the program
  rhyst version | help";

fn compile(path: &str) -> Result<Vec<u8>, String> {
    let mut all = parser::Program::default();
    let mut libs = HashSet::new();
    // All files share one line space, so a line number identifies file and line.
    let mut lines: Vec<(String, usize, String)> = vec![];
    let mut todo = vec![Path::new(path).to_path_buf()];
    let mut seen = HashSet::new();
    let mut mains = vec![];
    while let Some(file) = todo.pop() {
        if !seen.insert(file.clone()) {
            continue;
        }
        let name = file.display().to_string();
        let src = fs::read_to_string(&file).map_err(|e| format!("error: can't read {name}: {e}"))?;
        let src = src.strip_prefix('\u{feff}').map(str::to_string).unwrap_or(src);
        let offset = lines.len();
        lines.extend(src.lines().enumerate().map(|(i, l)| (name.clone(), i + 1, l.trim().to_string())));
        lines.push((name.clone(), src.lines().count() + 1, String::new()));
        let show = |l: usize, m: &str| {
            let text = src.lines().nth(l.saturating_sub(1)).unwrap_or("").trim();
            format!("error: {m}\n  --> {name}:{l}\n   |  {text}")
        };
        let mut toks = lexer::lex(&src).map_err(|(l, m)| show(l, &m))?;
        for t in &mut toks {
            t.line += offset;
        }
        let p = parser::parse(toks).map_err(|(l, m)| show(l - offset, &m))?;
        for u in &p.uses {
            let lib = u.strip_suffix(".rhl").ok_or(format!("error: libraries end in .rhl, got '{u}'\n  --> {name}"))?;
            if codegen::LIBS.contains(&lib) {
                libs.insert(lib.to_string());
            } else {
                let own = file.parent().unwrap_or(Path::new("")).join(u);
                if !own.exists() {
                    let hint = match codegen::closest_library(lib) {
                        Some(near) => format!("Did you mean {near}.rhl?"),
                        None => format!("The built-in ones are: {}", codegen::LIBS.join(", ")),
                    };
                    return Err(format!("error: there is no built-in library called {u}, and no file {}\n{hint}\n  --> {name}", own.display()));
                }
                todo.push(own);
            }
        }
        all.funcs.extend(p.funcs);
        all.structs.extend(p.structs);
        all.enums.extend(p.enums);
        mains.push(p.main);
    }
    // Libraries' top-level code runs before the program's own.
    for m in mains.into_iter().rev() {
        all.main.extend(m);
    }
    let loc = |l: usize| match lines.get(l.saturating_sub(1)) {
        Some((f, n, t)) => format!("{f}:{n}\n   |  {t}"),
        None => path.to_string(),
    };
    let (code, nglobals) = codegen::compile(&all, libs, &loc).map_err(|(l, m)| format!("error: {m}\n  --> {}", loc(l)))?;
    let mut bin = RUNTIME.to_vec();
    bin.resize((bin.len() + 4095) & !4095, 0);
    let offset = bin.len() as u64;
    bin.extend_from_slice(&code);
    for x in [offset, code.len() as u64, nglobals as u64, 0x5453594852] {
        bin.extend_from_slice(&x.to_le_bytes());
    }
    Ok(bin)
}

fn save(bin: &[u8], out: &Path) -> Result<(), String> {
    let e = |e: std::io::Error| format!("error: can't write {}: {e}", out.display());
    // Write beside the target and rename, so a running binary can be replaced.
    let tmp = out.with_extension(format!("tmp{}", std::process::id()));
    fs::write(&tmp, bin).map_err(e)?;
    #[cfg(unix)]
    fs::set_permissions(&tmp, std::os::unix::fs::PermissionsExt::from_mode(0o755)).map_err(e)?;
    fs::rename(&tmp, out).map_err(e)
}

fn execute(file: &str, args: &[String]) -> Result<i32, String> {
    let bin = compile(file)?;
    let exe = std::env::temp_dir().join(format!("rhyst-run-{}{}", std::process::id(), std::env::consts::EXE_SUFFIX));
    save(&bin, &exe)?;
    let status = Command::new(&exe).args(args).status();
    let _ = fs::remove_file(&exe);
    let status = status.map_err(|e| format!("error: can't run program: {e}"))?;
    Ok(status.code().unwrap_or_else(|| {
        eprintln!("error: program was killed by a signal ({status})");
        1
    }))
}

fn cli(a: &[String]) -> Result<i32, String> {
    let file = || a.get(1).cloned().ok_or(format!("error: missing file name\n\n{HELP}"));
    match a.first().map(String::as_str) {
        Some("build") => {
            let f = file()?;
            let mut out = Path::new(&f).file_stem().unwrap_or_default().to_string_lossy().to_string();
            let mut i = 2;
            while i < a.len() {
                match a[i].as_str() {
                    "-o" => out = a.get(i + 1).cloned().ok_or("error: -o needs a name")?,
                    "-f" => match a.get(i + 1).map(String::as_str) {
                        Some(t) if t == TARGET => {}
                        Some(t @ ("elf64" | "elf32" | "win64" | "win32")) => return Err(format!("error: this build of rhyst can't target {t}. It builds {TARGET} programs")),
                        _ => return Err("error: -f needs elf64, elf32, win64 or win32".into()),
                    },
                    x @ ("--release" | "--pgo" | "--small" | "--native" | "--debug") => return Err(format!("error: {x} is planned but not built yet")),
                    x => return Err(format!("error: unknown option {x}")),
                }
                i += 2;
            }
            if cfg!(windows) && Path::new(&out).extension().is_none() {
                out.push_str(".exe");
            }
            let same = matches!((fs::canonicalize(&out), fs::canonicalize(&f)), (Ok(a), Ok(b)) if a == b);
            let source = matches!(Path::new(&out).extension().and_then(|x| x.to_str()), Some("rhy" | "rhl"));
            if same || source {
                return Err("error: the output would overwrite the source file, choose another -o".into());
            }
            save(&compile(&f)?, Path::new(&out))?;
            Ok(0)
        }
        Some("run") => execute(&file()?, &a[2..]),
        Some("check") => compile(&file()?).map(|_| 0),
        Some("new") => {
            let dir = file()?;
            fs::create_dir(&dir).map_err(|e| format!("error: can't create {dir}: {e}"))?;
            fs::write(Path::new(&dir).join("main.rhy"), "use: console.rhl\n\nrun:\nprint: \"Hello, World!\"\nend:\n").map_err(|e| e.to_string())?;
            println!("created {dir}/main.rhy");
            Ok(0)
        }
        Some("test") => {
            let dir = a.get(1).map(String::as_str).unwrap_or(".");
            let mut files: Vec<_> = fs::read_dir(dir).map_err(|e| e.to_string())?.filter_map(|e| Some(e.ok()?.path()))
                .filter(|p| p.to_string_lossy().ends_with("_test.rhy")).collect();
            files.sort();
            let mut failed = 0;
            for f in &files {
                let ok = match execute(&f.to_string_lossy(), &[]) {
                    Ok(c) => c == 0,
                    Err(e) => { eprintln!("{e}"); false }
                };
                println!("{} {}", if ok { "ok  " } else { "FAIL" }, f.display());
                failed += !ok as i32;
            }
            println!("{} test file(s), {failed} failed", files.len());
            Ok((failed > 0) as i32)
        }
        Some("bench") => {
            let f = file()?;
            let t = Instant::now();
            compile(&f)?;
            let c = t.elapsed();
            let t = Instant::now();
            let code = execute(&f, &[])?;
            eprintln!("compile: {c:?}\nrun:     {:?}", t.elapsed().saturating_sub(c));
            Ok(code)
        }
        Some("fmt") => Err("error: fmt is planned but not built yet".into()),
        Some("version") => {
            println!("rhyst {}", env!("CARGO_PKG_VERSION"));
            Ok(0)
        }
        None | Some("help") => {
            println!("{HELP}");
            Ok(0)
        }
        Some(x) => Err(format!("error: unknown command '{x}'\n\n{HELP}")),
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    // The parser and code generator are recursive, so deeply nested programs need a big stack.
    let run = std::thread::Builder::new().stack_size(2 << 30).spawn(move || cli(&a));
    match run.expect("can't start compiler thread").join().unwrap_or(Ok(101)) {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}
