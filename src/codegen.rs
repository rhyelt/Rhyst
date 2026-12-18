//! Emits x86_64 machine code directly. Conventions:
//! - r15 holds the runtime context for the whole program.
//! - Arguments are pushed left to right; rdx points at them on entry. Result in rax.
//! - Values are tagged: low bit 1 = int, 2 = none, 4 = false, 6 = true, otherwise a pointer.
use crate::parser::*;
use std::collections::{HashMap, HashSet};

mod ir;
mod native;

const BASE: u64 = 0x1000_0000;
const NONE: u64 = 2;
const FALSE: u64 = 4;
const TRUE: u64 = 6;

const BUILTINS: &[(&str, &str, u32, usize, usize)] = &[
    // name, library, runtime op, min args, max args
    ("len", "standard", 101, 1, 1), ("push", "standard", 102, 2, 2),
    ("text", "standard", 103, 1, 1), ("number", "standard", 104, 1, 1), ("type", "standard", 105, 1, 1),
    ("channel", "standard", 106, 0, 0), ("send", "standard", 107, 2, 2), ("receive", "standard", 108, 1, 1),
    ("read", "standard", 180, 1, 1), ("write", "standard", 181, 2, 2),
    ("abs", "math", 120, 1, 1), ("min", "math", 121, 2, 2), ("max", "math", 122, 2, 2),
    ("floor", "math", 123, 1, 1), ("ceil", "math", 124, 1, 1), ("round", "math", 125, 1, 1),
    ("sqrt", "math", 126, 1, 1), ("pow", "math", 127, 2, 2),
    ("upper", "text", 140, 1, 1), ("lower", "text", 141, 1, 1), ("trim", "text", 142, 1, 1),
    ("split", "text", 143, 2, 2), ("join", "text", 144, 2, 2), ("replace", "text", 145, 3, 3),
    ("contains", "text", 146, 2, 2), ("starts", "text", 147, 2, 2), ("ends", "text", 148, 2, 2),
    ("slice", "text", 149, 3, 3), ("code_of", "text", 150, 1, 1), ("char_of", "text", 151, 1, 1),
    ("bytes", "bytes", 310, 0, 1), ("add_bytes", "bytes", 311, 2, 2), ("add_int", "bytes", 312, 3, 3),
    ("get_int", "bytes", 313, 3, 3), ("set_int", "bytes", 314, 4, 4), ("slice_bytes", "bytes", 315, 3, 3),
    ("text_of", "bytes", 316, 1, 3), ("add_hex", "bytes", 319, 2, 2), ("skip_bytes", "bytes", 326, 3, 4), ("find_byte", "bytes", 327, 3, 4), ("cut_bytes", "bytes", 328, 2, 2), ("read_bytes", "bytes|storage", 317, 1, 1), ("write_bytes", "bytes|storage", 318, 2, 2),
    ("bit_and", "bits", 320, 2, 2), ("bit_or", "bits", 321, 2, 2), ("bit_xor", "bits", 322, 2, 2),
    ("bit_not", "bits", 323, 1, 1), ("shift_left", "bits", 324, 2, 2), ("shift_right", "bits", 325, 2, 2),
    ("sort", "list", 160, 1, 1), ("reverse", "list", 161, 1, 1), ("range", "list", 162, 2, 2),
    ("pop", "list", 163, 1, 1), ("keys", "list", 164, 1, 1), ("values", "list", 165, 1, 1),
    ("has", "list", 146, 2, 2),
    ("append", "file|storage", 182, 2, 2), ("exists", "file|storage", 183, 1, 1), ("remove", "file", 184, 1, 1),
    ("lines", "file|storage", 185, 1, 1),
    ("create_file", "storage", 186, 1, 1), ("create_folder", "storage", 187, 1, 1),
    ("delete_file", "storage", 184, 1, 1), ("delete_folder", "storage", 188, 1, 2), ("list_folder", "storage", 189, 1, 1), ("make_executable", "storage", 190, 1, 1),
    ("now", "time", 200, 0, 0), ("clock", "time", 201, 0, 0), ("sleep", "time", 202, 1, 1),
    ("random", "random", 220, 2, 2), ("pick", "random", 221, 1, 1),
    ("args", "system", 240, 0, 0), ("env", "system", 241, 1, 1),
    ("exit", "system", 243, 1, 1), ("run_command", "system", 244, 1, 255),
    ("self_path", "system", 245, 0, 0), ("run_program", "system", 246, 1, 255),
    ("get", "http", 300, 1, 1), ("post", "http", 301, 2, 3),
    ("print", "console", 100, 0, 255), ("input", "console", 242, 0, 1),
    ("put", "console", 280, 0, 255), ("error", "console", 281, 0, 255),
    ("color", "console", 282, 2, 2), ("background", "console", 283, 2, 2),
    ("rgb", "console", 284, 4, 4), ("background_rgb", "console", 285, 4, 4), ("style", "console", 286, 2, 2),
    ("clear", "console", 287, 0, 0), ("cursor", "console", 288, 2, 2),
    ("hide_cursor", "console", 289, 0, 0), ("show_cursor", "console", 290, 0, 0),
    ("title", "console", 291, 1, 1), ("beep", "console", 292, 0, 0),
    ("width", "console", 293, 0, 0), ("height", "console", 294, 0, 0), ("terminal", "console", 295, 0, 0),
    ("secret", "console", 296, 0, 1), ("confirm", "console", 297, 1, 1), ("rule", "console", 298, 0, 1),
    ("window", "gui", 400, 1, 3), ("window_open", "gui", 401, 0, 1), ("frame", "gui", 402, 0, 0),
    ("fill", "gui", 403, 1, 1), ("rect", "gui", 404, 5, 5), ("circle", "gui", 405, 4, 4),
    ("line", "gui", 406, 5, 6), ("triangle", "gui", 407, 7, 7), ("pixel", "gui", 408, 3, 3), ("label", "gui", 409, 1, 5), ("theme", "gui", 429, 0, 1),
    ("button", "gui", 410, 1, 5), ("checkbox", "gui", 411, 2, 4), ("slider", "gui", 412, 3, 6), ("textbox", "gui", 413, 1, 4),
    ("progress", "gui", 430, 1, 4), ("switch", "gui", 431, 2, 4), ("radio", "gui", 432, 3, 5), ("dropdown", "gui", 433, 2, 5),
    ("tabs", "gui", 434, 2, 5), ("textarea", "gui", 435, 2, 5), ("link", "gui", 436, 1, 3), ("paragraph", "gui", 437, 1, 4),
    ("tooltip", "gui", 438, 1, 1), ("gradient", "gui", 439, 6, 7),
    ("row", "gui", 440, 0, 3), ("column", "gui", 441, 0, 3), ("end_layout", "gui", 442, 0, 0), ("spacer", "gui", 443, 1, 1),
    ("scroll_area", "gui", 444, 4, 4), ("end_scroll", "gui", 445, 0, 0),
    ("animate", "gui", 446, 3, 3), ("every", "gui", 447, 1, 1), ("delta", "gui", 448, 0, 0), ("elapsed", "gui", 449, 0, 0),
    ("alert", "gui", 450, 1, 1), ("ask", "gui", 451, 1, 1), ("resizable", "gui", 452, 0, 1),
    ("use_window", "gui", 453, 1, 1), ("menu", "gui", 454, 2, 2),
    ("pick_file", "gui", 455, 0, 1), ("save_file", "gui", 456, 0, 1), ("pick_folder", "gui", 457, 0, 1),
    ("copy_text", "gui", 458, 1, 1), ("paste_text", "gui", 459, 0, 0),
    ("image", "gui", 414, 3, 5), ("mouse_x", "gui", 415, 0, 0), ("mouse_y", "gui", 416, 0, 0),
    ("mouse_down", "gui", 417, 0, 1), ("clicked", "gui", 418, 0, 1),
    ("key_down", "gui", 419, 1, 1), ("key_pressed", "gui", 420, 1, 1), ("typed", "gui", 421, 0, 0), ("scroll", "gui", 422, 0, 0),
    ("window_width", "gui", 423, 0, 0), ("window_height", "gui", 424, 0, 0), ("window_title", "gui", 425, 1, 1),
    ("close_window", "gui", 426, 0, 1), ("screenshot", "gui", 427, 1, 1), ("text_width", "gui", 428, 1, 2),
    ("to_json", "json", 260, 1, 1), ("parse_json", "json", 261, 1, 1),
];
pub const LIBS: &[&str] = &["standard", "console", "math", "text", "list", "file", "storage", "time", "random", "system", "http", "json", "bytes", "bits", "gui"];

pub fn closest_library(name: &str) -> Option<&'static str> {
    closest(name, LIBS.iter().copied())
}

/// The candidate closest to a misspelled name, if any is close enough to be worth suggesting.
fn closest<'a>(name: &str, candidates: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let a: Vec<char> = name.chars().collect();
    let allowed = match a.len() {
        0..=2 => 0,
        3..=5 => 1,
        _ => 2,
    };
    let mut best: Option<(usize, &str)> = None;
    for c in candidates {
        let b: Vec<char> = c.chars().collect();
        if c == name || a.len().abs_diff(b.len()) > allowed {
            continue;
        }
        // Edit distance, counting two swapped neighbours as one mistake.
        let mut d = vec![vec![0; b.len() + 1]; a.len() + 1];
        for (i, row) in d.iter_mut().enumerate() {
            row[0] = i;
        }
        for (j, x) in d[0].iter_mut().enumerate() {
            *x = j;
        }
        for i in 1..=a.len() {
            for j in 1..=b.len() {
                d[i][j] = (d[i - 1][j] + 1).min(d[i][j - 1] + 1).min(d[i - 1][j - 1] + (a[i - 1] != b[j - 1]) as usize);
                if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                    d[i][j] = d[i][j].min(d[i - 2][j - 2] + 1);
                }
            }
        }
        let n = d[a.len()][b.len()];
        if n <= allowed && best.map_or(true, |(m, old)| (n, c) < (m, old)) {
            best = Some((n, c));
        }
    }
    best.map(|x| x.1)
}

#[derive(Clone, Copy)]
enum Slot {
    Local(usize),
    Global(usize),
}

#[derive(Default, Clone, Copy)]
struct Flags {
    stc: bool,
    cst: bool,
    assigned: bool,
}

type R<X> = Result<X, (usize, String)>;

struct Gen<'a> {
    p: &'a Program,
    loc: &'a dyn Fn(usize) -> String,
    libs: HashSet<String>,
    code: Vec<u8>,
    data: Vec<u8>,
    data_fix: Vec<(usize, usize)>,
    lits: HashMap<Vec<u8>, usize>,
    calls: Vec<(usize, String)>,
    code_addrs: Vec<(usize, String)>,
    stubs: HashMap<String, u32>,
    globals: HashMap<String, usize>,
    gflags: HashMap<String, Flags>,
    // per function
    locals: HashMap<String, usize>,
    lflags: HashMap<String, Flags>,
    nlocals: usize,
    in_func: bool,
    loops: Vec<(Vec<usize>, Vec<usize>)>,
    exits: Vec<usize>,
    /// Functions that are entirely integer code.
    ints: HashSet<String>,
    /// Variable names that carry stc or cst anywhere.
    flagged: HashSet<String>,
}

/// RHYST_PLAIN=1 turns the optimizer off. The self-hosted compiler's output is compared against this.
fn plain() -> bool {
    std::env::var_os("RHYST_PLAIN").is_some()
}

pub fn compile(p: &Program, libs: HashSet<String>, loc: &dyn Fn(usize) -> String) -> R<(Vec<u8>, usize)> {
    let mut g = Gen {
        p, loc, libs,
        code: vec![], data: vec![], data_fix: vec![], lits: HashMap::new(),
        calls: vec![], code_addrs: vec![], stubs: HashMap::new(),
        globals: HashMap::new(), gflags: HashMap::new(),
        locals: HashMap::new(), lflags: HashMap::new(), nlocals: 0, in_func: false,
        loops: vec![], exits: vec![], ints: if plain() { HashSet::new() } else { native::infer(p) }, flagged: HashSet::new(),
    };
    fn flags(body: &[S], out: &mut HashSet<String>) {
        for s in body {
            match &s.k {
                K::Assign { name, stc, cst, .. } if *stc == Some(true) || *cst == Some(true) => {
                    out.insert(name.clone());
                }
                K::If(arms, other) => {
                    arms.iter().for_each(|(_, b)| flags(b, out));
                    flags(other, out);
                }
                K::While(_, b) | K::Block(b) | K::For(_, _, _, b) => flags(b, out),
                K::Match(_, arms) => arms.iter().for_each(|a| flags(&a.body, out)),
                _ => {}
            }
        }
    }
    flags(&p.main, &mut g.flagged);
    for f in &p.funcs {
        flags(&f.body, &mut g.flagged);
    }
    let (mut names, mut globs) = (vec![], vec![]);
    collect(&p.main, &mut names, &mut globs);
    for f in &p.funcs {
        collect(&f.body, &mut vec![], &mut globs);
    }
    for n in names.into_iter().chain(globs) {
        let i = g.globals.len();
        g.globals.entry(n).or_insert(i);
    }
    let mut seen = HashSet::new();
    for f in &p.funcs {
        if !seen.insert(&f.name) {
            return Err((f.line, format!("'{}' is defined twice", f.name)));
        }
    }
    g.check_spawns()?;
    let mut addrs: HashMap<String, usize> = HashMap::new();
    g.function(&[], &p.main, false)?;
    let ints = g.ints.clone();
    for f in &p.funcs {
        addrs.insert(f.name.clone(), g.code.len());
        if ints.contains(&f.name) {
            g.int_entry(f);
        }
        g.function(&f.params, &f.body, true)?;
        if ints.contains(&f.name) {
            addrs.insert(format!("int/{}", f.name), g.code.len());
            g.int_function(f);
            addrs.insert(format!("fast/{}", f.name), g.code.len());
            g.int_base_case(f);
            g.fast_function(f);
        }
    }
    // Small wrappers so built-ins can be the target of spawn:
    let mut stubs: Vec<(String, u32)> = g.stubs.clone().into_iter().collect();
    stubs.sort();
    for (name, argc) in stubs {
        addrs.insert(format!("spawn/{name}/{argc}"), g.code.len());
        let op = BUILTINS.iter().find(|b| b.0 == name).unwrap().2;
        g.prologue();
        for i in 0..argc {
            g.b(&[0xff, 0xb2]); // push [rdx + disp32]
            g.d32(8 * (argc - 1 - i));
        }
        g.rt(op, argc as usize);
        g.epilogue();
    }
    for (at, name) in std::mem::take(&mut g.calls) {
        let rel = addrs[&name] as i64 - (at as i64 + 4);
        g.code[at..at + 4].copy_from_slice(&(rel as i32).to_le_bytes());
    }
    for (at, name) in std::mem::take(&mut g.code_addrs) {
        let v = ((BASE + addrs[&name] as u64) << 1) | 1;
        g.code[at..at + 8].copy_from_slice(&v.to_le_bytes());
    }
    while g.code.len() % 16 != 0 {
        g.code.push(0xcc);
    }
    let start = g.code.len();
    for (at, off) in std::mem::take(&mut g.data_fix) {
        g.code[at..at + 8].copy_from_slice(&(BASE + (start + off) as u64).to_le_bytes());
    }
    g.code.extend_from_slice(&g.data);
    // Text is read a word at a time, so the last one may be read past its end.
    g.code.extend_from_slice(&[0; 16]);
    Ok((g.code, g.globals.len()))
}

/// Names assigned in a body (first list) and names assigned with `global` (second).
fn collect(body: &[S], names: &mut Vec<String>, globs: &mut Vec<String>) {
    for s in body {
        match &s.k {
            K::Assign { name, global, .. } => if *global { globs.push(name.clone()) } else { names.push(name.clone()) },
            K::If(arms, other) => {
                for (_, b) in arms {
                    collect(b, names, globs);
                }
                collect(other, names, globs);
            }
            K::While(_, b) | K::Block(b) => collect(b, names, globs),
            K::For(v, _, _, b) => {
                names.push(v.clone());
                collect(b, names, globs);
            }
            K::Match(_, arms) => {
                for a in arms {
                    names.extend(a.binds.clone());
                    collect(&a.body, names, globs);
                }
            }
            _ => {}
        }
    }
}

fn walk_expr<'a>(e: &'a E, f: &mut dyn FnMut(&'a E)) {
    f(e);
    match e {
        E::Call(_, a, _) | E::Variant(_, _, a, _) | E::List(a) => a.iter().for_each(|x| walk_expr(x, f)),
        E::Map(m) => m.iter().for_each(|(_, x)| walk_expr(x, f)),
        E::Index(a, b) | E::Bin(_, a, b) => {
            walk_expr(a, f);
            walk_expr(b, f);
        }
        E::Field(a, _) | E::Not(a) | E::Neg(a) => walk_expr(a, f),
        _ => {}
    }
}

fn walk<'a>(body: &'a [S], f: &mut dyn FnMut(&'a E)) {
    for s in body {
        match &s.k {
            K::Expr(e) | K::Assign { value: e, .. } | K::Return(Some(e)) => walk_expr(e, f),
            K::Set(a, b) => {
                walk_expr(a, f);
                walk_expr(b, f);
            }
            K::If(arms, other) => {
                for (c, b) in arms {
                    walk_expr(c, f);
                    walk(b, f);
                }
                walk(other, f);
            }
            K::While(c, b) => {
                walk_expr(c, f);
                walk(b, f);
            }
            K::For(_, a, b, body) => {
                walk_expr(a, f);
                if let Some(b) = b {
                    walk_expr(b, f);
                }
                walk(body, f);
            }
            K::Match(v, arms) => {
                walk_expr(v, f);
                for a in arms {
                    walk(&a.body, f);
                }
            }
            K::Block(b) => walk(b, f),
            _ => {}
        }
    }
}

impl<'a> Gen<'a> {
    /// A spawned function, and everything it calls, may only read cst globals.
    fn check_spawns(&self) -> R<()> {
        let mut cst = HashSet::new();
        for s in &self.p.main {
            if let K::Assign { name, cst: Some(true), .. } = &s.k {
                cst.insert(name.clone());
            }
        }
        let mut roots = vec![];
        let mut find = |e: &E| {
            if let E::Call(n, a, l) = e {
                if let ("spawn", Some(E::Call(t, _, _))) = (n.as_str(), a.first()) {
                    roots.push((t.clone(), *l));
                }
            }
        };
        walk(&self.p.main, &mut find);
        for f in &self.p.funcs {
            walk(&f.body, &mut find);
        }
        for (root, line) in roots {
            let (mut todo, mut done) = (vec![root], HashSet::new());
            while let Some(n) = todo.pop() {
                let Some(f) = self.p.funcs.iter().find(|f| f.name == n) else { continue };
                if !done.insert(n.clone()) {
                    continue;
                }
                let (mut local, mut globs) = (f.params.clone(), vec![]);
                collect(&f.body, &mut local, &mut globs);
                let mut bad = globs.first().cloned();
                walk(&f.body, &mut |e| match e {
                    E::Var(v, _) if !local.contains(v) && !cst.contains(v) => bad = Some(v.clone()),
                    E::Call(c, _, _) => todo.push(c.clone()),
                    _ => {}
                });
                if let Some(v) = bad {
                    return Err((line, format!("'{n}' runs in another task but uses the global '{v}'. Make '{v}' cst, pass it in, or use a channel")));
                }
            }
        }
        Ok(())
    }

    fn b(&mut self, x: &[u8]) {
        self.code.extend_from_slice(x);
    }
    fn d32(&mut self, x: u32) {
        self.b(&x.to_le_bytes());
    }
    fn imm(&mut self, v: u64) {
        self.b(&[0x48, 0xb8]); // mov rax, imm64
        self.b(&v.to_le_bytes());
    }
    fn lit(&mut self, bytes: Vec<u8>) {
        let off = match self.lits.get(&bytes) {
            Some(o) => *o,
            None => {
                while self.data.len() % 16 != 0 {
                    self.data.push(0);
                }
                let o = self.data.len();
                self.data.extend_from_slice(&bytes);
                self.lits.insert(bytes, o);
                o
            }
        };
        self.b(&[0x48, 0xb8]);
        self.data_fix.push((self.code.len(), off));
        self.b(&[0; 8]);
    }
    fn string(&mut self, s: &str) {
        let mut o = vec![];
        for x in [1u64, 0, s.len() as u64] {
            o.extend_from_slice(&x.to_le_bytes());
        }
        o.extend_from_slice(s.as_bytes());
        self.lit(o);
    }
    fn push(&mut self) {
        self.b(&[0x50]); // push rax
    }
    /// Calls runtime operation `op` on the top `n` stack values and pops them.
    fn rt(&mut self, op: u32, n: usize) {
        self.b(&[0x4c, 0x89, 0xff, 0xbe]); // mov rdi, r15 ; mov esi, op
        self.d32(op);
        self.b(&[0x48, 0x89, 0xe2, 0xb9]); // mov rdx, rsp ; mov ecx, n
        self.d32(n as u32);
        // mov rbx, rsp ; and rsp, -16 ; call [r15] ; mov rsp, rbx
        self.b(&[0x48, 0x89, 0xe3, 0x48, 0x83, 0xe4, 0xf0, 0x41, 0xff, 0x17, 0x48, 0x89, 0xdc]);
        self.drop_stack(n);
    }
    fn drop_stack(&mut self, n: usize) {
        if n > 0 {
            self.b(&[0x48, 0x81, 0xc4]); // add rsp, imm32
            self.d32(8 * n as u32);
        }
    }
    fn jmp(&mut self) -> usize {
        self.b(&[0xe9]);
        self.d32(0);
        self.code.len() - 4
    }
    fn jcc(&mut self, cc: u8) -> usize {
        self.b(&[0x0f, cc]);
        self.d32(0);
        self.code.len() - 4
    }
    fn land(&mut self, at: usize) {
        let rel = (self.code.len() - at - 4) as i32;
        self.code[at..at + 4].copy_from_slice(&rel.to_le_bytes());
    }
    fn back(&mut self, to: usize) {
        let at = self.jmp();
        let rel = to as i64 - (at as i64 + 4);
        self.code[at..at + 4].copy_from_slice(&(rel as i32).to_le_bytes());
    }
    /// Jumps (to be patched) when rax is false, none or 0.
    fn if_false(&mut self) -> [usize; 3] {
        let mut out = [0; 3];
        for (i, v) in [FALSE as u8, NONE as u8, 1].into_iter().enumerate() {
            self.b(&[0x48, 0x83, 0xf8, v]); // cmp rax, v
            out[i] = self.jcc(0x84);
        }
        out
    }
    fn load(&mut self, s: Slot) {
        match s {
            Slot::Local(i) => {
                self.b(&[0x48, 0x8b, 0x85]); // mov rax, [rbp + disp32]
                self.d32((-(24 + 8 * i as i32)) as u32);
            }
            Slot::Global(i) => {
                self.b(&[0x49, 0x8b, 0x47, 0x08, 0x48, 0x8b, 0x80]);
                self.d32(8 * i as u32);
            }
        }
    }
    fn store(&mut self, s: Slot) {
        match s {
            Slot::Local(i) => {
                self.b(&[0x48, 0x89, 0x85]);
                self.d32((-(24 + 8 * i as i32)) as u32);
            }
            Slot::Global(i) => {
                self.b(&[0x49, 0x8b, 0x4f, 0x08, 0x48, 0x89, 0x81]);
                self.d32(8 * i as u32);
            }
        }
    }
    fn temp(&mut self) -> Slot {
        self.nlocals += 1;
        Slot::Local(self.nlocals - 1)
    }
    fn var(&self, name: &str) -> Option<Slot> {
        match self.locals.get(name) {
            Some(i) => Some(Slot::Local(*i)),
            None => self.globals.get(name).map(|i| Slot::Global(*i)),
        }
    }
    /// for: variables and match: bindings assign too, so they must respect cst.
    fn not_cst(&self, name: &str, line: usize) -> R<()> {
        let map = if self.locals.contains_key(name) { &self.lflags } else { &self.gflags };
        match map.get(name) {
            Some(f) if f.assigned && f.cst => Err((line, format!("'{name}' is cst and can't be changed"))),
            _ => Ok(()),
        }
    }
    fn prologue(&mut self) {
        self.b(&[0x55, 0x48, 0x89, 0xe5, 0x53, 0x41, 0x54]); // push rbp; mov rbp,rsp; push rbx; push r12
    }
    fn epilogue(&mut self) {
        // lea rsp, [rbp-16]; pop r12; pop rbx; pop rbp; ret
        self.b(&[0x48, 0x8d, 0x65, 0xf0, 0x41, 0x5c, 0x5b, 0x5d, 0xc3]);
    }

    fn function(&mut self, params: &[String], body: &[S], in_func: bool) -> R<()> {
        self.locals.clear();
        self.lflags.clear();
        self.exits.clear();
        self.in_func = in_func;
        if in_func {
            let (mut names, mut globs) = (params.to_vec(), vec![]);
            collect(body, &mut names, &mut globs);
            for n in names {
                let i = self.locals.len();
                self.locals.entry(n).or_insert(i);
            }
        }
        self.nlocals = self.locals.len();
        self.prologue();
        self.b(&[0x48, 0x81, 0xec]); // sub rsp, frame
        let frame_at = self.code.len();
        self.d32(0);
        // Fill the frame with none. rdx (the args pointer) is preserved.
        self.b(&[0x48, 0x89, 0xe7, 0xb9]); // mov rdi, rsp ; mov ecx, n
        let count_at = self.code.len();
        self.d32(0);
        self.imm(NONE);
        self.b(&[0xf3, 0x48, 0xab]); // rep stosq
        self.b(&[0x49, 0x3b, 0x67, 0x18]); // cmp rsp, [r15+24]
        let fine = self.jcc(0x87); // ja
        self.rt(28, 0);
        self.land(fine);
        let n = params.len();
        for i in 0..n {
            self.b(&[0x48, 0x8b, 0x82]); // mov rax, [rdx + disp32]
            self.d32(8 * (n - 1 - i) as u32);
            let s = Slot::Local(self.locals[&params[i]]);
            self.store(s);
        }
        self.block(body)?;
        self.imm(NONE);
        for at in std::mem::take(&mut self.exits) {
            self.land(at);
        }
        self.epilogue();
        let slots = self.nlocals as u32;
        self.code[frame_at..frame_at + 4].copy_from_slice(&(slots * 8).to_le_bytes());
        self.code[count_at..count_at + 4].copy_from_slice(&slots.to_le_bytes());
        Ok(())
    }

    fn block(&mut self, body: &[S]) -> R<()> {
        for s in body {
            self.stmt(s)?;
        }
        Ok(())
    }

    fn mark(&mut self, line: usize) {
        let text = (self.loc)(line);
        self.string(&text);
        self.b(&[0x49, 0x89, 0x47, 0x10]); // mov [r15+16], rax
    }

    fn stmt(&mut self, s: &S) -> R<()> {
        let fast = if plain() { None } else { self.loop_region(s) };
        self.stmt_inner(s)?;
        if let Some(done) = fast {
            self.land(done);
        }
        Ok(())
    }

    fn stmt_inner(&mut self, s: &S) -> R<()> {
        self.mark(s.line);
        match &s.k {
            K::Expr(e) => {
                self.expr(e)?;
                if matches!(e, E::Call(..)) {
                    // A failure nobody looks at must not pass silently.
                    // Ints, none and bools can't be failures, so only other values need the call.
                    self.b(&[0xa8, 0x01]); // test al, 1
                    let int = self.jcc(0x85);
                    self.b(&[0x48, 0x3d, 0, 0x10, 0, 0]); // cmp rax, 4096
                    let small = self.jcc(0x82);
                    self.b(&[0x48, 0x83, 0x38, 6]); // cmp qword [rax], FAIL
                    let other = self.jcc(0x85);
                    self.push();
                    self.rt(29, 1);
                    self.land(int);
                    self.land(small);
                    self.land(other);
                }
            }
            K::Assign { name, global, value, stc, cst } => {
                let slot = if *global { Slot::Global(self.globals[name]) } else { self.var(name).unwrap() };
                let map = if matches!(slot, Slot::Local(_)) { &mut self.lflags } else { &mut self.gflags };
                let f = map.entry(name.clone()).or_default();
                if f.assigned && f.cst {
                    return Err((s.line, format!("'{name}' is cst and can't be changed")));
                }
                if !f.assigned || stc.is_some() || cst.is_some() {
                    f.stc = stc.unwrap_or(f.stc);
                    f.cst = cst.unwrap_or(f.cst);
                }
                f.assigned = true;
                let frozen = f.cst;
                if f.stc {
                    self.load(slot);
                    self.push();
                    self.expr(value)?;
                    self.push();
                    self.rt(27, 2);
                } else {
                    self.expr(value)?;
                }
                if frozen {
                    self.push();
                    self.rt(34, 1);
                }
                self.store(slot);
            }
            K::Set(target, value) => match target {
                E::Index(o, i) => {
                    self.expr(o)?;
                    self.push();
                    self.expr(i)?;
                    self.push();
                    self.expr(value)?;
                    self.push();
                    self.rt(18, 3);
                }
                E::Field(o, f) => {
                    self.expr(o)?;
                    self.push();
                    self.string(f);
                    self.push();
                    self.expr(value)?;
                    self.push();
                    self.rt(20, 3);
                }
                _ => unreachable!(),
            },
            K::Block(b) => self.block(b)?,
            K::If(arms, other) => {
                let mut done = vec![];
                for (c, b) in arms {
                    self.expr(c)?;
                    let no = self.if_false();
                    self.block(b)?;
                    done.push(self.jmp());
                    for at in no {
                        self.land(at);
                    }
                }
                self.block(other)?;
                for at in done {
                    self.land(at);
                }
            }
            K::While(c, b) => {
                let top = self.code.len();
                self.mark(s.line);
                self.expr(c)?;
                let no = self.if_false();
                self.loops.push((vec![], vec![]));
                self.block(b)?;
                let (breaks, conts) = self.loops.pop().unwrap();
                for at in conts {
                    self.land(at);
                }
                self.back(top);
                for at in no.into_iter().chain(breaks) {
                    self.land(at);
                }
            }
            K::For(v, from, to, b) => {
                self.not_cst(v, s.line)?;
                let var = self.var(v).unwrap();
                let (a, z) = (self.temp(), self.temp());
                self.expr(from)?;
                self.push();
                self.rt(if to.is_some() { 32 } else { 31 }, 1);
                self.store(a);
                if let Some(to) = to {
                    self.expr(to)?;
                    self.push();
                    self.rt(32, 1);
                } else {
                    self.imm(1); // index 0, tagged
                }
                self.store(z);
                let top = self.code.len();
                let exit = if to.is_some() {
                    self.load(z);
                    self.b(&[0x48, 0x89, 0xc1]); // mov rcx, rax
                    self.load(a);
                    self.b(&[0x48, 0x39, 0xc8]); // cmp rax, rcx
                    let e = self.jcc(0x8f); // jg
                    self.store(var);
                    e
                } else {
                    self.load(z);
                    self.b(&[0x48, 0x89, 0xc1, 0x48, 0xd1, 0xf9]); // mov rcx, rax ; sar rcx, 1
                    self.load(a);
                    self.b(&[0x48, 0x3b, 0x48, 0x10]); // cmp rcx, [rax+16]
                    let e = self.jcc(0x83); // jae
                    self.b(&[0x48, 0x8b, 0x40, 0x20, 0x48, 0x8b, 0x44, 0xc8, 0x10]); // rax = buf[rcx]
                    self.store(var);
                    e
                };
                self.loops.push((vec![], vec![]));
                self.block(b)?;
                let (breaks, conts) = self.loops.pop().unwrap();
                for at in conts {
                    self.land(at);
                }
                let step = if to.is_some() { a } else { z };
                self.load(step);
                self.b(&[0x48, 0x83, 0xc0, 0x02]); // add rax, 2
                self.store(step);
                self.back(top);
                self.land(exit);
                for at in breaks {
                    self.land(at);
                }
            }
            K::Break | K::Continue => {
                let at = self.jmp();
                let Some(l) = self.loops.last_mut() else {
                    return Err((s.line, "break and continue only work inside a loop".into()));
                };
                if matches!(s.k, K::Break) { l.0.push(at) } else { l.1.push(at) }
            }
            K::Return(e) => {
                match e {
                    Some(e) => self.expr(e)?,
                    None => self.imm(NONE),
                }
                let at = self.jmp();
                self.exits.push(at);
            }
            K::Match(v, arms) => self.matching(s.line, v, arms)?,
        }
        Ok(())
    }

    fn matching(&mut self, line: usize, v: &E, arms: &[Arm]) -> R<()> {
        let pats: HashSet<&str> = arms.iter().map(|a| a.pat.as_str()).collect();
        let builtin = [["ok", "fail"], ["some", "none"]].into_iter().find(|p| p.iter().any(|x| pats.contains(x)));
        let need: Vec<String> = match builtin {
            Some(p) => p.map(String::from).to_vec(),
            None => match self.p.enums.iter().find(|e| pats.iter().all(|p| e.variants.iter().any(|v| v.0 == *p))) {
                Some(e) => e.variants.iter().map(|v| v.0.clone()).collect(),
                None => return Err((line, "these match: arms don't all belong to the same enum".into())),
            },
        };
        let missing: Vec<&String> = need.iter().filter(|n| !pats.contains(n.as_str())).collect();
        if !missing.is_empty() {
            let m: Vec<&str> = missing.iter().map(|s| s.as_str()).collect();
            return Err((line, format!("match: doesn't handle {}. Add an arm for it", m.join(", "))));
        }
        let val = self.temp();
        self.expr(v)?;
        self.store(val);
        let mut done = vec![];
        for a in arms {
            let skip = match a.pat.as_str() {
                "ok" | "fail" => {
                    self.load(val);
                    self.push();
                    self.rt(23, 1);
                    self.b(&[0x48, 0x83, 0xf8, TRUE as u8]);
                    self.jcc(if a.pat == "ok" { 0x84 } else { 0x85 })
                }
                "some" | "none" => {
                    self.load(val);
                    self.b(&[0x48, 0x83, 0xf8, NONE as u8]);
                    self.jcc(if a.pat == "some" { 0x84 } else { 0x85 })
                }
                p => {
                    self.load(val);
                    self.push();
                    self.string(p);
                    self.push();
                    self.rt(25, 2);
                    self.b(&[0x48, 0x83, 0xf8, TRUE as u8]);
                    self.jcc(0x85)
                }
            };
            for (i, bind) in a.binds.iter().enumerate() {
                match a.pat.as_str() {
                    "ok" | "some" => self.load(val),
                    "fail" => {
                        self.load(val);
                        self.push();
                        self.rt(24, 1);
                    }
                    _ => {
                        self.load(val);
                        self.push();
                        self.imm((i as u64) << 1 | 1);
                        self.push();
                        self.rt(26, 2);
                    }
                }
                self.not_cst(bind, a.line)?;
                let s = self.var(bind).unwrap();
                self.store(s);
            }
            self.block(&a.body).map_err(|e| (e.0.max(a.line), e.1))?;
            done.push(self.jmp());
            self.land(skip);
        }
        self.load(val);
        self.push();
        self.rt(30, 1);
        for at in done {
            self.land(at);
        }
        Ok(())
    }

    fn expr(&mut self, e: &E) -> R<()> {
        match e {
            E::Int(n) => self.imm((*n as u64) << 1 | 1),
            E::Bool(x) => self.imm(if *x { TRUE } else { FALSE }),
            E::None => self.imm(NONE),
            E::Str(s) => self.string(s),
            E::Dec(d) => {
                let (whole, frac) = d.split_once('.').unwrap();
                let frac = frac.trim_end_matches('0');
                let Ok(m) = format!("{whole}{frac}").parse::<i128>() else {
                    return Err((0, format!("{d} has too many digits")));
                };
                if frac.is_empty() {
                    if m >= 1 << 62 {
                        return Err((0, format!("{d} is too big for an int")));
                    }
                    self.imm((m as u64) << 1 | 1);
                } else {
                    let mut o = vec![];
                    for x in [2u64, 0, m as u64, (m >> 64) as u64, frac.len() as u64] {
                        o.extend_from_slice(&x.to_le_bytes());
                    }
                    self.lit(o);
                }
            }
            E::Var(name, line) => match self.var(name) {
                Some(s) => self.load(s),
                None => {
                    let mut names = self.p.funcs.iter().flat_map(|f| {
                        let (mut n, mut g) = (f.params.clone(), vec![]);
                        collect(&f.body, &mut n, &mut g);
                        n
                    }).collect::<Vec<_>>();
                    let mut globs = vec![];
                    collect(&self.p.main, &mut names, &mut globs);
                    names.extend(globs);
                    let is_function = self.p.funcs.iter().any(|f| f.name == *name) || BUILTINS.iter().any(|b| b.0 == name);
                    let hint = match closest(name, names.iter().map(String::as_str)) {
                        Some(near) if !is_function => format!("Did you mean {near}?"),
                        _ => format!("To call a function, write {name}:"),
                    };
                    return Err((*line, format!("'{name}' is not defined. {hint}")));
                }
            },
            E::List(items) => {
                for x in items {
                    self.expr(x)?;
                    self.push();
                }
                self.rt(15, items.len());
            }
            E::Map(items) => {
                for (k, x) in items {
                    self.string(k);
                    self.push();
                    self.expr(x)?;
                    self.push();
                }
                self.rt(16, items.len() * 2);
            }
            E::Index(o, i) => {
                self.expr(o)?;
                self.push();
                self.expr(i)?;
                // A list and an in-range int index are read without calling the runtime.
                self.b(&[0x48, 0x89, 0xc1, 0x5a]); // mov rcx, rax ; pop rdx
                let mut slow = vec![];
                self.b(&[0xf6, 0xc1, 0x01]); // test cl, 1
                slow.push(self.jcc(0x84));
                self.b(&[0x48, 0x81, 0xfa, 0, 0x10, 0, 0]); // cmp rdx, 4096
                slow.push(self.jcc(0x82));
                self.b(&[0xf6, 0xc2, 0x01]); // test dl, 1
                slow.push(self.jcc(0x85));
                self.b(&[0x48, 0x83, 0x3a, 0x03]); // cmp qword [rdx], LIST
                slow.push(self.jcc(0x85));
                self.b(&[0x48, 0x89, 0xce, 0x48, 0xd1, 0xfe]); // mov rsi, rcx ; sar rsi, 1
                self.b(&[0x48, 0x3b, 0x72, 0x10]); // cmp rsi, [rdx + 16]
                slow.push(self.jcc(0x83));
                self.b(&[0x48, 0x8b, 0x42, 0x20, 0x48, 0x8b, 0x44, 0xf0, 0x10]); // mov rax, [rdx + 32] ; mov rax, [rax + rsi * 8 + 16]
                let done = self.jmp();
                for at in slow {
                    self.land(at);
                }
                self.b(&[0x52, 0x51]); // push rdx ; push rcx
                self.rt(17, 2);
                self.land(done);
            }
            E::Field(o, f) => {
                self.expr(o)?;
                self.push();
                self.string(f);
                self.push();
                self.rt(19, 2);
            }
            E::Neg(x) => {
                self.expr(x)?;
                self.push();
                self.rt(13, 1);
            }
            E::Not(x) => {
                self.expr(x)?;
                self.push();
                self.rt(12, 1);
            }
            E::Bin(op @ ("and" | "or"), l, r) => {
                self.expr(l)?;
                let falsy = self.if_false();
                if *op == "and" {
                    self.expr(r)?;
                    let end = self.jmp();
                    for at in falsy {
                        self.land(at);
                    }
                    self.imm(FALSE);
                    self.land(end);
                } else {
                    let end = self.jmp();
                    for at in falsy {
                        self.land(at);
                    }
                    self.expr(r)?;
                    self.land(end);
                }
            }
            E::Bin(op, l, r) => self.binary(op, l, r)?,
            E::Variant(en, v, args, line) => {
                let def = self.p.enums.iter().find(|x| x.name == *en).unwrap();
                let Some((_, fields)) = def.variants.iter().find(|x| x.0 == *v) else {
                    return Err((*line, format!("enum {en} has no variant '{v}'")));
                };
                if fields.len() != args.len() {
                    return Err((*line, format!("{en}.{v} takes {} value(s), got {}", fields.len(), args.len())));
                }
                self.string(v);
                self.push();
                self.string(&fields.join(","));
                self.push();
                for x in args {
                    self.expr(x)?;
                    self.push();
                }
                self.rt(21, args.len() + 2);
            }
            E::Call(name, args, line) => self.call(name, args, *line)?,
        }
        Ok(())
    }

    /// Keeps a copy of a value that nothing but the current operation will ever see.
    fn keep_temporary(&mut self, e: &E, out: &mut Vec<Slot>) {
        if matches!(e, E::Bin("+" | "-" | "*" | "/" | "%" | "&", ..) | E::Neg(_)) {
            let t = self.temp();
            self.store(t);
            out.push(t);
        }
    }
    /// Frees the temporaries of an operation that has just finished, preserving its result.
    fn free_temporaries(&mut self, dead: &[Slot]) {
        if dead.is_empty() {
            return;
        }
        self.push();
        for t in dead {
            self.load(*t);
            self.push();
        }
        self.rt(60, dead.len());
        self.b(&[0x58]); // pop rax
    }

    fn binary(&mut self, op: &str, l: &E, r: &E) -> R<()> {
        let code = match op {
            "+" => 0, "-" => 1, "*" => 2, "/" => 3, "%" => 4, "&" => 5,
            "==" => 6, "!=" => 7, "<" => 8, "<=" => 9, ">" => 10, ">=" => 11, _ => 14,
        };
        // Comparing with a short text needs no call: the text is one word, padded with zeros.
        if let (6 | 7, E::Str(s)) = (code, r) {
            if s.len() <= 8 && !matches!(l, E::Bin("+" | "-" | "*" | "/" | "%" | "&", ..) | E::Neg(_)) {
                self.expr(l)?;
                let mut no = vec![];
                self.b(&[0x48, 0x3d, 0, 0x10, 0, 0]); // cmp rax, 4096
                no.push(self.jcc(0x82));
                self.b(&[0xa8, 0x01]); // test al, 1
                no.push(self.jcc(0x85));
                self.b(&[0x48, 0x83, 0x38, 1]); // cmp qword [rax], STR
                no.push(self.jcc(0x85));
                self.b(&[0x48, 0x83, 0x78, 0x10, s.len() as u8]); // cmp qword [rax + 16], length
                no.push(self.jcc(0x85));
                let mut word = [0u8; 8];
                word[..s.len()].copy_from_slice(s.as_bytes());
                self.b(&[0x48, 0xba]); // mov rdx, the text's first word
                self.b(&word);
                self.b(&[0x48, 0x39, 0x50, 0x18]); // cmp [rax + 24], rdx
                no.push(self.jcc(0x85));
                let (same, other) = if code == 6 { (TRUE, FALSE) } else { (FALSE, TRUE) };
                self.b(&[0xb8, same as u8, 0, 0, 0]);
                let done = self.jmp();
                for at in no {
                    self.land(at);
                }
                self.b(&[0xb8, other as u8, 0, 0, 0]);
                self.land(done);
                return Ok(());
            }
        }
        let mut dead = vec![];
        self.expr(l)?;
        self.keep_temporary(l, &mut dead);
        self.push();
        self.expr(r)?;
        self.keep_temporary(r, &mut dead);
        self.b(&[0x48, 0x89, 0xc1, 0x58]); // mov rcx, rax ; pop rax
        let fast: Option<Vec<u8>> = match code {
            6..=11 => {
                let cmov = [0x44, 0x45, 0x4c, 0x4e, 0x4f, 0x4d][code - 6];
                // cmp rax, rcx ; mov eax, FALSE ; mov edx, TRUE ; cmovcc eax, edx
                Some(vec![0x48, 0x39, 0xc8, 0xb8, 4, 0, 0, 0, 0xba, 6, 0, 0, 0, 0x0f, cmov, 0xc2])
            }
            _ => None,
        };
        let mut slow = vec![];
        let mut done = None;
        if fast.is_some() || code <= 2 {
            self.b(&[0x48, 0x89, 0xc2, 0x48, 0x21, 0xca, 0xf6, 0xc2, 0x01]); // both ints?
            slow.push(self.jcc(0x84));
            match code {
                0 => {
                    self.b(&[0x48, 0x89, 0xc2, 0x48, 0xff, 0xca, 0x48, 0x01, 0xca]);
                    slow.push(self.jcc(0x80));
                    self.b(&[0x48, 0x89, 0xd0]);
                }
                1 => {
                    self.b(&[0x48, 0x89, 0xc2, 0x48, 0x29, 0xca]);
                    slow.push(self.jcc(0x80));
                    self.b(&[0x48, 0x8d, 0x42, 0x01]);
                }
                2 => {
                    self.b(&[0x48, 0x89, 0xc2, 0x48, 0xd1, 0xfa, 0x48, 0x8d, 0x71, 0xff, 0x48, 0x0f, 0xaf, 0xd6]);
                    slow.push(self.jcc(0x80));
                    self.b(&[0x48, 0x8d, 0x42, 0x01]);
                }
                _ => self.b(&fast.unwrap()),
            }
            done = Some(self.jmp());
        }
        for at in slow {
            self.land(at);
        }
        self.b(&[0x50, 0x51]); // push rax ; push rcx
        self.rt(code as u32, 2);
        self.free_temporaries(&dead);
        if let Some(at) = done {
            self.land(at);
        }
        Ok(())
    }

    fn call(&mut self, name: &str, args: &[E], line: usize) -> R<()> {
        let n = args.len();
        match name {
            "try" => {
                let [x] = args else { return Err((line, "try: takes one call".into())) };
                self.expr(x)?;
                let t = self.temp();
                self.store(t);
                self.push();
                self.rt(23, 1);
                self.b(&[0x48, 0x83, 0xf8, TRUE as u8]);
                let ok = self.jcc(0x85);
                self.load(t);
                if self.in_func {
                    let at = self.jmp();
                    self.exits.push(at);
                } else {
                    self.push();
                    self.rt(29, 1);
                }
                self.land(ok);
                self.load(t);
                return Ok(());
            }
            "fail" => {
                let [x] = args else { return Err((line, "fail: takes one message".into())) };
                self.expr(x)?;
                self.push();
                self.rt(22, 1);
                if self.in_func {
                    let at = self.jmp();
                    self.exits.push(at);
                } else {
                    self.push();
                    self.rt(29, 1);
                }
                return Ok(());
            }
            "spawn" => {
                let [E::Call(target, targs, tl)] = args else {
                    return Err((line, "spawn: takes one call, like  spawn:; work: box".into()));
                };
                let key = if let Some(f) = self.p.funcs.iter().find(|f| f.name == *target) {
                    if f.params.len() != targs.len() {
                        return Err((*tl, format!("{target}: takes {} parameter(s), got {}", f.params.len(), targs.len())));
                    }
                    target.clone()
                } else {
                    self.builtin(target, targs.len(), *tl)?;
                    self.stubs.insert(target.clone(), targs.len() as u32);
                    format!("spawn/{target}/{}", targs.len())
                };
                self.b(&[0x48, 0xb8]);
                self.code_addrs.push((self.code.len(), key));
                self.b(&[0; 8]);
                self.push();
                for x in targs {
                    self.expr(x)?;
                    self.push();
                }
                self.rt(33, targs.len() + 1);
                return Ok(());
            }
            _ => {}
        }
        if let Some(f) = self.p.funcs.iter().find(|f| f.name == name) {
            if f.params.len() != n {
                return Err((line, format!("{name}: takes {} parameter(s), got {n}", f.params.len())));
            }
            for x in args {
                self.expr(x)?;
                self.push();
            }
            self.b(&[0x48, 0x89, 0xe2, 0xe8]); // mov rdx, rsp ; call rel32
            self.calls.push((self.code.len(), name.to_string()));
            self.d32(0);
            self.drop_stack(n);
            return Ok(());
        }
        if let Some(st) = self.p.structs.iter().find(|s| s.name == name) {
            if n > st.fields.len() {
                return Err((line, format!("{name} has {} field(s), got {n} values", st.fields.len())));
            }
            self.string(name);
            self.push();
            let names: Vec<&str> = st.fields.iter().map(|f| f.0.as_str()).collect();
            self.string(&names.join(","));
            self.push();
            for (i, (_, default)) in st.fields.iter().enumerate() {
                self.expr(args.get(i).unwrap_or(default))?;
                self.push();
            }
            self.rt(21, st.fields.len() + 2);
            return Ok(());
        }
        let op = self.builtin(name, n, line)?;
        // The length of a list or of bytes is read without calling the runtime.
        if op == 101 && !matches!(&args[0], E::Bin("+" | "-" | "*" | "/" | "%" | "&", ..) | E::Neg(_)) {
            self.expr(&args[0])?;
            let mut slow = vec![];
            self.b(&[0x48, 0x3d, 0, 0x10, 0, 0]); // cmp rax, 4096
            slow.push(self.jcc(0x82));
            self.b(&[0xa8, 0x01]); // test al, 1
            slow.push(self.jcc(0x85));
            self.b(&[0x48, 0x8b, 0x08, 0x48, 0x83, 0xf9, 0x03]); // mov rcx, [rax] ; cmp rcx, LIST
            let list = self.jcc(0x84);
            self.b(&[0x48, 0x83, 0xf9, 0x09]); // cmp rcx, BYTES
            slow.push(self.jcc(0x85));
            self.land(list);
            self.b(&[0x48, 0x8b, 0x40, 0x10, 0x48, 0x8d, 0x44, 0x00, 0x01]); // mov rax, [rax + 16] ; lea rax, [rax + rax + 1]
            let done = self.jmp();
            for at in slow {
                self.land(at);
            }
            self.push();
            self.rt(101, 1);
            self.land(done);
            return Ok(());
        }
        // print:, put: and len: only look at their arguments.
        let mut dead = vec![];
        for x in args {
            self.expr(x)?;
            if matches!(op, 100 | 101 | 280) {
                self.keep_temporary(x, &mut dead);
            }
            self.push();
        }
        self.rt(op, n);
        self.free_temporaries(&dead);
        Ok(())
    }

    fn builtin(&self, name: &str, n: usize, line: usize) -> R<u32> {
        let Some(b) = BUILTINS.iter().find(|b| b.0 == name) else {
            let known = self.p.funcs.iter().map(|f| f.name.as_str()).chain(BUILTINS.iter().map(|b| b.0));
            return Err((line, match closest(name, known) {
                Some(near) => format!("there is no function called '{name}'. Did you mean {near}: ?"),
                None => format!("there is no function called '{name}'"),
            }));
        };
        if b.1 != "standard" && !b.1.split('|').any(|l| self.libs.contains(l)) {
            // A function in several libraries is suggested from the newest.
            return Err((line, format!("{name}: is in the {0} library. Add  use: {0}.rhl  at the top", b.1.rsplit('|').next().unwrap())));
        }
        if n < b.3 || n > b.4 {
            let takes = match (b.3, b.4) {
                (0, 0) => "no parameters".to_string(),
                (1, 1) => "1 parameter".to_string(),
                (x, y) if x == y => format!("{x} parameters"),
                (x, 255) => format!("at least {x} parameter{}", if x == 1 { "" } else { "s" }),
                (x, y) => format!("{x} to {y} parameters"),
            };
            return Err((line, format!("{name}: takes {takes}, got {n}")));
        }
        Ok(b.2)
    }
}
