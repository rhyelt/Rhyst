use std::{fs, process::Command};

/// The compiler under test. RHYST_BIN points it at another build, such as a release binary.
fn rhyst() -> String {
    std::env::var("RHYST_BIN").unwrap_or_else(|_| env!("CARGO_BIN_EXE_rhyst").to_string())
}

fn run(path: &str) -> (bool, String, String) {
    let o = Command::new(rhyst()).args(["run", path]).output().unwrap();
    (o.status.success(), String::from_utf8(o.stdout).unwrap(), String::from_utf8(o.stderr).unwrap())
}

fn example(name: &str) {
    let (ok, out, err) = run(&format!("examples/{name}.rhy"));
    assert!(ok, "{err}");
    assert_eq!(out, fs::read_to_string(format!("tests/{name}.out")).unwrap());
}

macro_rules! examples {
    ($($name:ident)*) => { $( #[test] fn $name() { example(stringify!($name)) } )* };
}
examples!(console hello add fizzbuzz syntax shapes money workers errors collections gc storage);

#[test]
fn libraries() {
    let (ok, out, err) = run("examples/libraries.rhy");
    assert!(ok, "{err}");
    assert!(out.contains(r#"{"lang":"rhyst","v":[1,2.5,true,null]}"#));
}

fn fails(name: &str, src: &str, message: &str) {
    let path = std::env::temp_dir().join(format!("rhyst-{}-{name}.rhy", std::process::id()));
    fs::write(&path, format!("use: console.rhl\n{src}")).unwrap();
    let (ok, _, err) = run(path.to_str().unwrap());
    let _ = fs::remove_file(&path);
    assert!(!ok && err.contains(message), "wanted '{message}', got: {err}");
}

macro_rules! failures {
    ($($name:ident: $src:expr => $msg:expr;)*) => { $( #[test] fn $name() { fails(stringify!($name), $src, $msg) } )* };
}
failures! {
    constant: "x= 1, cst\nx= 2" => "is cst and can't be changed";
    static_type: "x= 1, stc\nx= \"a\"" => "it can't become text";
    missing_arm: "enum: S;\nA;\nB\n\ns= S.A\nmatch: s;\nA; print: 1" => "doesn't handle B";
    missing_none: "x= 1\nmatch: x;\nsome: v; print: v" => "doesn't handle none";
    shared_var: "n= 1\ndefine: f;\nprint: n\n\nspawn:; f:" => "uses the global 'n'";
    overflow: "x= 4611686018427387903\nprint: x + 1" => "integer overflow";
    divide_by_zero: "print: 1 / 0" => "division by zero";
    out_of_bounds: "x= [1]\nprint: x[5]" => "outside a list";
    unhandled_failure: "define: f;\nfail: \"boom\"\n\nf:" => "unhandled fail: boom";
    deadlock: "b= channel:\nprint:; receive: b" => "deadlock";
    infinite_recursion: "define: f;\nreturn:; f:\n\nf:" => "stack overflow";
    call_without_nest: "print: len: \"a\"" => "needs :; instead of :";
    missing_library: "print:; sqrt: 4" => "Add  use: math.rhl";
    unknown_function: "nope: 1" => "no function called 'nope'";
    unclosed_text: "print: \"abc" => "missing its closing";
}

failures! {
    cst_record_field: "struct: P;\nx= 1\n\np= P: |, cst\np.x= 2" => "this record is cst and can't be changed";
    cst_record_in_list: "struct: P;\nx= 1\n\nl= [P:], cst\np= l[0]\np.x= 2" => "this record is cst and can't be changed";
    cst_list_in_record: "struct: P;\nx= [1]\n\np= P: |, cst\npush: p.x, 2" => "this list is cst and can't be changed";
    cst_for_range: "x= 100, cst\nfor: x, 1 to 3;\nprint: x" => "'x' is cst and can't be changed";
    cst_for_list: "x= 100, cst\nfor: x, [1, 2];\nprint: x" => "'x' is cst and can't be changed";
    cst_for_local: "define: f;\nx= 1, cst;\nfor: x, 1 to 3;\nprint: x\n\nf:" => "'x' is cst and can't be changed";
    cst_match_binding: "v= 5, cst\nx= 1\nmatch: x;\nsome: v; print: v;\nnone; print: 0" => "'v' is cst and can't be changed";
    cst_list_push: "x= [1], cst\npush: x, 2" => "this list is cst and can't be changed";
    cst_list_pop: "use: list.rhl\nx= [1], cst\npop: x" => "this list is cst and can't be changed";
    cst_empty_list_pop: "use: list.rhl\nx= [], cst\npop: x" => "this list is cst and can't be changed";
    cst_list_set: "x= [1], cst\nx[0]= 2" => "this list is cst and can't be changed";
    cst_map_index: "x= {a: 1}, cst\nx[\"b\"]= 2" => "this map is cst and can't be changed";
    cst_map_field: "x= {a: 1}, cst\nx.a= 2" => "this map is cst and can't be changed";
    cst_nested_list: "x= [[1]], cst\npush: x[0], 2" => "this list is cst and can't be changed";
    cst_nested_map: "x= {a: [{b: 1}]}, cst\ny= x.a[0]\ny.b= 2" => "this map is cst and can't be changed";
    cst_alias: "x= [1], cst\ny= x\npush: y, 2" => "this list is cst and can't be changed";
    cst_parameter: "define: f, l;\npush: l, 2\n\nx= [1], cst\nf: x" => "this list is cst and can't be changed";
    cst_local: "define: f;\nl= [1], cst;\npush: l, 2\n\nf:" => "this list is cst and can't be changed";
    cst_stc: "x= [1], stc, cst\npush: x, 2" => "this list is cst and can't be changed";
    cst_through_channel: "b= channel:\nx= [1], cst\nsend: b, x\ny= receive: b\npush: y, 2" => "this list is cst and can't be changed";
}

fn prints(name: &str, src: &str, expected: &str) {
    let path = std::env::temp_dir().join(format!("rhyst-{}-{name}.rhy", std::process::id()));
    fs::write(&path, format!("use: console.rhl\n{src}")).unwrap();
    let (ok, out, err) = run(path.to_str().unwrap());
    let _ = fs::remove_file(&path);
    assert!(ok, "{err}");
    assert_eq!(out, expected);
}

macro_rules! outputs {
    ($($name:ident: $src:expr => $out:expr;)*) => { $( #[test] fn $name() { prints(stringify!($name), $src, $out) } )* };
}
failures! {
    ir_bails_to_exact_error: "define: f, n;\nif: n < 1; return: 2305843009213693951; end:\nreturn:; 2305843009213693951 + f:; n - 1\n\nprint:; f: 5" => "integer overflow";
    int_add_overflow: "define: f, n;\nreturn: n + 1\n\nprint:; f: 4611686018427387903" => "integer overflow";
    int_sub_overflow: "define: f, n;\nreturn: n - 2\n\nprint:; f: -4611686018427387903" => "integer overflow";
    int_mul_overflow: "define: f, n;\nreturn: n * n\n\nprint:; f: 3000000000" => "integer overflow";
    int_mod_zero: "define: f, a, b;\nreturn: a % b\n\nprint:; f: 5, 0" => "division by zero";
    int_recursion: "define: f, n;\nreturn:; f:; n + 1\n\nf: 1" => "stack overflow";
}

outputs! {
    int_mod_constant: "define: f, n;\nreturn: n % 7\n\nprint:; f: 17 | , f: -17 | , f: 0 | , f: 4611686018427387903" => "3, -3, 0, 3\n";
    int_mod_wide: "define: f, a, b;\nreturn: a % b\n\nprint:; f: 5000000007, 1000003 | , f: 1000007, 1000003 | , f: -5000000007, 9" => "985010, 4, -3\n";
    int_inlined_loop_exit: "define: g, n;\nfor: i, 1 to 10;\nif: i == n; return: i * 2; end:\nend:\nreturn: 0\n\ndefine: f, n;\ns= 0;\nfor: k, 1 to n;\ns= s + g: k | ;\nend:\nreturn: s\n\nprint:; f: 12" => "110\n";
    int_recursion_past_inline_depth: "define: fib, n;\nif: n < 2; return: n; end:\nreturn:; fib:; n - 1 | + fib:; n - 2\n\nprint:; fib: 20" => "6765\n";
    ir_accumulator_recursion: "define: f, n;\nif: n < 1; return: 0; end:\nreturn:; n + f:; n - 1\n\nprint:; f: 100000" => "5000050000\n";
    ir_modulo_induction: "define: f, k, n;\ns= 0;\nfor: j, 1 to n;\ns= s + k * j % 7;\nend:\nreturn: s\n\nprint:; f: 3, 23 | , f: -3, 23 | , f: 5, 0" => "72, -72, 0\n";
    ir_divisibility: "define: f, a, b;\nif: a % b == 0; return: 1; end:\nreturn: 0\n\nprint:; f: 91, 7 | , f: 92, 7 | , f: -91, 7 | , f: 9007199254740993, 3 | , f: 9007199254740992, 3" => "1, 0, 1, 1, 0\n";
    int_guard_falls_back: "define: f, n;\nreturn: n + 1\n\nprint:; f: 2 | , f: 2.5 | , f: \"v\"" => "3, 3.5, v1\n";
    int_loops_and_locals: "define: f, n;\ns= 0;\nfor: i, 1 to n;\nif: i % 2 == 0; continue; end:\ns= s + i;\nend:\nk= 0;\nwhile: true;\nk= k + 1;\nif: k >= 5; break; end:\nend:\nreturn: s * 10 + k\n\nprint:; f: 9" => "255\n";
    int_six_params: "define: f, a, b, c, d, e, g;\nreturn: a - b + c * d - e % g\n\nprint:; f: 1, 2, 3, 4, 17, 5" => "9\n";
    int_unassigned_stays_generic: "define: f, n;\nif: n > 5;\nx= 1;\nend:\nreturn: x\n\nprint:; f: 9 | , f: 1" => "1, none\n";
    int_fallthrough_returns_none: "define: f, n;\nif: n > 5; return: n; end:\nend:\n\nprint:; f: 9 | , f: 1" => "9, none\n";
    int_mutual_recursion: "define: even, n;\nif: n == 0; return: 1; end:\nreturn:; odd:; n - 1\n\ndefine: odd, n;\nif: n == 0; return: 0; end:\nreturn:; even:; n - 1\n\nprint:; even: 10 | , odd: 10" => "1, 0\n";
    map_many_keys: "m= {}\nfor: i, 1 to 5000;\nm[\"k\" & i]= i\n\ns= 0\nfor: i, 1 to 5000;\ns= s + m[\"k\" & i]\n\nprint:; s, len: m | , m[\"nope\"]" => "12502500, 5000, none\n";
    map_overwrite_after_growth: "m= {}\nfor: i, 1 to 100;\nm[i]= i\n\nfor: i, 1 to 100;\nm[i]= i * 2\n\nprint:; len: m | , m[1], m[100]" => "100, 2, 200\n";
    map_keeps_insertion_order: "use: list.rhl\nm= {}\nfor: i, 1 to 12;\nm[13 - i]= i\n\nprint:; keys: m" => "[12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1]\n";
    map_key_kinds: "m= {}\nfor: i, 1 to 20;\nm[i]= i\n\nm[2.5]= \"dec\"\nm[true]= \"bool\"\nm[none]= \"none\"\nm[[1, 2]]= \"list\"\nm[\"7\"]= \"text\"\nprint: m[1.25 + 1.25], m[true], m[none], m[[1, 2]], m[7], m[\"7\"]" => "dec, bool, none, list, 7, text\n";
    map_equality_ignores_order: "a= {}\nb= {}\nfor: i, 1 to 50;\na[i]= i\n\nfor: i, 1 to 50;\nb[51 - i]= 51 - i\n\nprint: a == b" => "true\n";
    map_cst_large: "use: list.rhl\na= {}\nfor: i, 1 to 50;\na[i]= i\n\nb= a, cst\na[99]= 1\nprint:; b[37], has: b, 99" => "37, false\n";
    map_through_channel: "use: list.rhl\nc= channel:\na= {}\nfor: i, 1 to 50;\na[\"k\" & i]= i\n\nsend: c, a\nb= receive: c\nprint:; b[\"k42\"], has: b, \"k7\"" => "42, true\n";
    map_from_json: "use: json.rhl\nm= parse_json: \"[1]\"\nt= {}\nfor: i, 1 to 30;\nt[\"k\" & i]= i\n\nj= to_json: t\nu= parse_json: j\nprint: u[\"k29\"], u == t" => "29, true\n";
    cst_record_copies_its_source: "struct: P;\nx= 1\n\na= P:\nb= a, cst\na.x= 2\nprint: a.x, b.x" => "2, 1\n";
    cst_copies_its_source: "a= [[1]]\nb= a, cst\npush: a[0], 2\npush: a, 3\nprint: a, b" => "[[1, 2], 3], [[1]]\n";
    cst_is_readable: "x= {a: [1, 2]}, cst\nprint:; x.a[1], len: x.a" => "2, 2\n";
    cst_self_reference: "a= [1]\npush: a, a\nb= a, cst\nprint:; len: b[1]" => "2\n";
    loop_region_top_level: "s= 0\nfor: i, 1 to 100000;\ns= s + i % 7\n\nprint: s, i" => "300000, 100000\n";
    loop_region_non_int_falls_back: "s= 0.5\nfor: i, 1 to 10;\ns= s + i\n\nprint: s" => "55.5\n";
    split_ranges_reused_name: "define: f, n;\nx= n * 2;\ny= x + 1;\nx= n + 10;\nreturn: x * y\n\nprint:; f: 3" => "91\n";
    loop_invariant_in_loop: "define: f, a, n;\ns= 0;\nfor: i, 1 to n;\ns= s + a * 3 + i;\nend:\nreturn: s\n\nprint:; f: 5, 100" => "6550\n";
    free_temporaries_under_gc: "n= 0\nkeep= \"\"\nfor: i, 1 to 300000;\nt= \"a\" & i & \"-\" & i;\nif: i == 7; keep= t; end:\nif: \"x\" & i == \"x300000\"; n= n + 1; end:\nend:\nprint: keep, t, n" => "a7-7, a300000-300000, 1\n";
    parallel_sum: "define: w, v;\nt= 0;\nfor: q, 1 to 3000;\nt= t + v * q % 97;\nend:\nreturn: t\n\ns= 0\nfor: i, 1 to 4000;\ns= s + w: i | ;\nend:\nprint: s" => "570272191\n";
    parallel_descending: "s= 5\nfor: i, 1 to 0;\nif: i % 3 == 1;\ns= s + i;\nelse;\ns= s + 2;\nend:\nend:\nprint: s" => "5\n";
    unfolded_recurrence: "define: f, n;\nif: n < 2; return: n; end:\nreturn:; f: n - 1 | + f: n - 2\n\nprint:; f: -3 | , f: 1 | , f: 2 | , f: 3 | , f: 40" => "-3, 1, 1, 2, 102334155\n";
    simd_modsum: "s= 0\nk= 3\nfor: j, 1 to 100003;\ns= s + k * j % 97\n\nprint: s" => "4800063\n";
}

#[test]
fn lexer_and_parser_edge_cases() {
    let src = "x= 5\nif: x==5;\nprint: \"a // not a comment\", [1,\n 2], {k: 1}\n";
    let path = std::env::temp_dir().join(format!("rhyst-{}-edge.rhy", std::process::id()));
    fs::write(&path, format!("use: console.rhl\n{src}")).unwrap();
    let (ok, out, err) = run(path.to_str().unwrap());
    let _ = fs::remove_file(&path);
    assert!(ok, "{err}");
    assert_eq!(out, "a // not a comment, [1, 2], {k: 1}\n");
}

#[test]
fn print_needs_console_library() {
    let path = std::env::temp_dir().join(format!("rhyst-{}-noconsole.rhy", std::process::id()));
    fs::write(&path, "print: 1").unwrap();
    let (ok, _, err) = run(path.to_str().unwrap());
    let _ = fs::remove_file(&path);
    assert!(!ok && err.contains("Add  use: console.rhl"), "{err}");
}

#[test]
fn build_never_overwrites_the_source() {
    let dir = std::env::temp_dir().join(format!("rhyst-{}-overwrite", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("keep.rhy"), "x= 1").unwrap();
    for out in ["keep.rhy", "./keep.rhy"] {
        let status = std::process::Command::new(rhyst()).current_dir(&dir).args(["build", "keep.rhy", "-o", out]).output().unwrap();
        assert!(!status.status.success());
        assert_eq!(fs::read_to_string(dir.join("keep.rhy")).unwrap(), "x= 1");
    }
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn storage_library() {
    let dir = std::env::temp_dir().join(format!("rhyst-{}-storage", std::process::id()));
    let (inside, outside) = (dir.join("inside"), dir.join("outside"));
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("precious.txt"), "keep").unwrap();
    let d = inside.display().to_string().replace('\\', "/");
    let setup = format!("use: console.rhl\nuse: storage.rhl\nd= \"{d}\"\n");
    let go = |body: &str| {
        let path = dir.join("t.rhy");
        fs::write(&path, format!("{setup}{body}")).unwrap();
        let (ok, out, err) = run(path.to_str().unwrap());
        assert!(ok, "{err}");
        out
    };
    assert_eq!(go("print:; create_folder: d & \"/a/b\""), "true\n");
    assert!(inside.join("a/b").is_dir());
    assert_eq!(go("print:; create_file: d & \"/a/f.txt\""), "true\n");
    fs::write(inside.join("a/f.txt"), "data").unwrap();
    // create_file: never replaces, and delete_folder: without true never removes contents.
    go("x= create_file: d & \"/a/f.txt\"\ny= delete_folder: d\nprint: 1");
    assert_eq!(fs::read_to_string(inside.join("a/f.txt")).unwrap(), "data");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, inside.join("a/link")).unwrap();
    assert_eq!(go("print:; delete_folder: d, true"), "true\n");
    assert!(!inside.exists());
    assert_eq!(fs::read_to_string(outside.join("precious.txt")).unwrap(), "keep");
    fs::remove_dir_all(&dir).unwrap();
}

fn scratch(name: &str) -> (std::path::PathBuf, String) {
    let dir = std::env::temp_dir().join(format!("rhyst-{}-{name}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let text = dir.display().to_string().replace('\\', "/");
    (dir, text)
}

#[test]
fn list_folder() {
    let (dir, d) = scratch("list");
    fs::create_dir_all(dir.join("in/sub")).unwrap();
    fs::write(dir.join("in/b.txt"), "").unwrap();
    fs::write(dir.join("in/a.txt"), "").unwrap();
    let path = dir.join("t.rhy");
    fs::write(&path, format!("use: console.rhl\nuse: storage.rhl\nprint:; list_folder: \"{d}/in\"\nprint:; list_folder: \"{d}/in/sub\"\nprint:; list_folder: \"{d}/nope\"")).unwrap();
    let (ok, out, err) = run(path.to_str().unwrap());
    assert!(ok, "{err}");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(&lines[..2], [r#"["a.txt", "b.txt", "sub"]"#, "[]"]);
    assert!(lines[2].contains("can't list"), "{out}");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn run_command() {
    let (dir, d) = scratch("command");
    // The program being run is itself a Rhyst program, so the test is the same on every system.
    fs::write(dir.join("child.rhy"), "use: console.rhl\nuse: system.rhl\nprint:; args:\nerror: \"to stderr\"\nexit: 7").unwrap();
    let exe = format!("{d}/child{}", if cfg!(windows) { ".exe" } else { "" });
    let built = Command::new(rhyst()).args(["build", &format!("{d}/child.rhy"), "-o", &exe]).output().unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let path = dir.join("t.rhy");
    fs::write(&path, format!(r#"use: console.rhl
use: system.rhl
r= run_command: "{exe}", "plain", "two words", "a & b; $HOME", "say \"hi\"", "", 42
print: r.code
put: r.output
put: r.error
print:; run_command: "rhyst-no-such-program""#)).unwrap();
    let (ok, out, err) = run(path.to_str().unwrap());
    assert!(ok, "{err}");
    let out = out.replace('\r', "");
    assert!(out.starts_with("7\n[\"plain\", \"two words\", \"a & b; $HOME\", "), "{out}");
    assert!(out.contains(r#"hi"#) && out.contains(r#""42"]"#), "{out}");
    assert!(out.contains("to stderr\n"), "{out}");
    assert!(out.contains("can't find a program called rhyst-no-such-program"), "{out}");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn http_get_and_post() {
    use std::io::{Read, Write};
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = server.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in server.incoming().take(4) {
            let mut stream = stream.unwrap();
            let (mut got, mut buf) = (Vec::new(), [0u8; 2048]);
            let request = loop {
                let n = stream.read(&mut buf).unwrap();
                got.extend_from_slice(&buf[..n]);
                let t = String::from_utf8_lossy(&got).into_owned();
                if let Some((head, body)) = t.split_once("\r\n\r\n") {
                    let head = head.to_ascii_lowercase();
                    let want = head.lines().find_map(|l| l.strip_prefix("content-length:")).map_or(0, |x| x.trim().parse::<usize>().unwrap());
                    if body.len() >= want || n == 0 { break t }
                }
                if n == 0 { break t }
            };
            let (head, body) = request.split_once("\r\n\r\n").unwrap_or((&request, ""));
            let kind = head.lines().find(|l| l.to_ascii_lowercase().starts_with("content-type:")).map_or("-", |l| l.split_once(':').unwrap().1.trim());
            let first = head.lines().next().unwrap_or("");
            let (status, reply) = if first.contains("/missing") {
                ("404 Not Found", "nothing here".to_string())
            } else if first.starts_with("POST") {
                ("201 Created", format!("{kind} {body}"))
            } else {
                ("200 OK", "line one\nline two".to_string())
            };
            let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}", reply.len());
        }
    });
    let (dir, _) = scratch("http");
    let path = dir.join("t.rhy");
    let base = format!("http://127.0.0.1:{port}");
    fs::write(&path, format!(r#"use: console.rhl
use: http.rhl
a= get: "{base}/"
print: a.status, a.body
b= get: "{base}/missing"
print: b.status, b.body
c= post: "{base}/", {{name: "rhyst"}}
print: c.status, c.body
e= post: "{base}/", "x=1", "application/x-www-form-urlencoded"
print: e.status, e.body
print:; get: "file:///etc/passwd""#)).unwrap();
    let (ok, out, err) = run(path.to_str().unwrap());
    assert!(ok, "{err}");
    let expected = "200, line one\nline two\n404, nothing here\n201, application/json {\"name\":\"rhyst\"}\n201, application/x-www-form-urlencoded x=1\n";
    assert!(out.starts_with(expected), "{out}");
    assert!(out.contains("is not a web address"), "{out}");
    fs::remove_dir_all(&dir).unwrap();
}
