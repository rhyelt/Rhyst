//! Type inference and unboxed code for integer functions.
//!
//! A function qualifies if, assuming its parameters are ints, every local, every callee and every
//! return value is provably an int. It is compiled twice: once generic, once unboxed. The entry
//! point checks that the arguments really are ints and picks between the two.
//!
//! Unboxed values are kept as `n << 1`, so the CPU's overflow flag is exactly the 63-bit range
//! check, and boxing is setting the low bit.
use super::*;

const ARG_REGS: [u8; 6] = [7, 6, 2, 1, 8, 9]; // rdi rsi rdx rcx r8 r9
const VAR_REGS: [u8; 4] = [3, 12, 13, 14]; // rbx r12 r13 r14, all callee-saved
/// Also usable when no real call survives inlining and r8-r11 hold no arguments.
const LEAF_REGS: [u8; 8] = [3, 12, 13, 14, 8, 9, 10, 11];
const RAX: u8 = 0;
const RCX: u8 = 1;
const RBP: u8 = 5;
const R10: u8 = 10;
/// How deep calls are inlined, and how many AST nodes one function may grow by.
/// How deep calls are inlined, and how many AST nodes one function may grow by.
/// Depth 3 measured fastest on fib(32); deeper inlining loses to code size.
const INLINE_DEPTH: usize = 3;
const INLINE_BUDGET: usize = 1500;

fn size(body: &[S]) -> usize {
    let mut n = body.len();
    walk(body, &mut |_| n += 1);
    n
}

/// Multiplier and shift for signed 64-bit division by a constant d >= 2 (Hacker's Delight 10-1).
pub(super) fn magic(d: i64) -> (i64, u8) {
    let two63 = 1u64 << 63;
    let ad = d as u64;
    let anc = two63 - 1 - two63 % ad;
    let (mut p, mut q1, mut r1, mut q2, mut r2) = (63u32, two63 / anc, two63 % anc, two63 / ad, two63 % ad);
    loop {
        p += 1;
        q1 = q1.wrapping_mul(2);
        r1 = r1.wrapping_mul(2);
        if r1 >= anc {
            q1 = q1.wrapping_add(1);
            r1 = r1.wrapping_sub(anc);
        }
        q2 = q2.wrapping_mul(2);
        r2 = r2.wrapping_mul(2);
        if r2 >= ad {
            q2 = q2.wrapping_add(1);
            r2 = r2.wrapping_sub(ad);
        }
        let delta = ad - r2;
        if !(q1 < delta || (q1 == delta && r1 == 0)) {
            return (q2.wrapping_add(1) as i64, (p - 64) as u8);
        }
    }
}

/// The tagged form of a literal, if it fits a sign-extended 32-bit immediate.
fn small(e: &E) -> Option<i32> {
    match e {
        E::Int(n) => i32::try_from(n.checked_mul(2)?).ok(),
        _ => None,
    }
}

/// Names of the functions that can be compiled unboxed.
pub fn infer(p: &Program) -> HashSet<String> {
    let mut ok: HashSet<String> = p.funcs.iter().map(|f| f.name.clone()).collect();
    // Start optimistic and remove until stable, so recursive functions can qualify.
    loop {
        let next: HashSet<String> = p.funcs.iter().filter(|f| ok.contains(&f.name) && qualifies(f, p, &ok)).map(|f| f.name.clone()).collect();
        if next.len() == ok.len() {
            return ok;
        }
        ok = next;
    }
}

fn qualifies(f: &Func, p: &Program, ok: &HashSet<String>) -> bool {
    let distinct: HashSet<&String> = f.params.iter().collect();
    if f.params.len() > ARG_REGS.len() || distinct.len() != f.params.len() || ["try", "fail", "spawn"].contains(&f.name.as_str()) {
        return false;
    }
    let mut set: HashSet<String> = f.params.iter().cloned().collect();
    let c = Check { p, ok };
    // The body must be valid and must not be able to fall off the end (that would return none).
    matches!(c.block(&f.body, &mut set), Some(false))
}

struct Check<'a> {
    p: &'a Program,
    ok: &'a HashSet<String>,
}

impl Check<'_> {
    /// None: not int code. Some(true): can fall through. Some(false): always leaves.
    /// `set` holds the locals that are definitely assigned at this point.
    fn block(&self, body: &[S], set: &mut HashSet<String>) -> Option<bool> {
        let mut falls = true;
        for s in body {
            let f = self.stmt(s, set)?;
            falls = falls && f;
        }
        Some(falls)
    }

    fn stmt(&self, s: &S, set: &mut HashSet<String>) -> Option<bool> {
        match &s.k {
            K::Assign { name, global: false, value, stc: None, cst: None } => {
                self.int(value, set)?;
                set.insert(name.clone());
                Some(true)
            }
            K::Expr(e @ E::Call(..)) => self.int(e, set).map(|_| true),
            K::Return(Some(e)) => self.int(e, set).map(|_| false),
            K::Break | K::Continue => Some(false),
            K::Block(b) => self.block(b, set),
            K::If(arms, other) => {
                let mut after: Option<HashSet<String>> = None;
                let mut falls = false;
                let empty = vec![];
                let bodies = arms.iter().map(|(c, b)| (Some(c), b)).chain([(None, if other.is_empty() { &empty } else { other })]);
                for (c, b) in bodies {
                    if let Some(c) = c {
                        self.cond(c, set)?;
                    }
                    let mut inner = set.clone();
                    if self.block(b, &mut inner)? {
                        falls = true;
                        after = Some(match after {
                            Some(a) => a.intersection(&inner).cloned().collect(),
                            None => inner,
                        });
                    }
                }
                if let Some(a) = after {
                    *set = a;
                }
                Some(falls)
            }
            K::While(c, b) => {
                self.cond(c, set)?;
                self.block(b, &mut set.clone())?;
                Some(true)
            }
            K::For(v, from, Some(to), b) => {
                self.int(from, set)?;
                self.int(to, set)?;
                let mut inner = set.clone();
                inner.insert(v.clone());
                self.block(b, &mut inner)?;
                Some(true)
            }
            _ => None,
        }
    }

    fn int(&self, e: &E, set: &HashSet<String>) -> Option<()> {
        match e {
            E::Int(n) if (-(1 << 62)..1 << 62).contains(n) => Some(()),
            E::Var(v, _) if set.contains(v) => Some(()),
            E::Neg(x) => self.int(x, set),
            E::Bin("+" | "-" | "*" | "%", l, r) => {
                self.int(l, set)?;
                self.int(r, set)
            }
            E::Call(n, args, _) if self.ok.contains(n) => {
                if self.p.funcs.iter().find(|f| f.name == *n)?.params.len() != args.len() {
                    return None;
                }
                args.iter().try_for_each(|a| self.int(a, set))
            }
            _ => None,
        }
    }

    fn cond(&self, e: &E, set: &HashSet<String>) -> Option<()> {
        match e {
            E::Bool(_) => Some(()),
            E::Not(x) => self.cond(x, set),
            E::Bin("and" | "or", l, r) => {
                self.cond(l, set)?;
                self.cond(r, set)
            }
            E::Bin("==" | "!=" | "<" | "<=" | ">" | ">=", l, r) => {
                self.int(l, set)?;
                self.int(r, set)
            }
            _ => self.int(e, set),
        }
    }
}

#[derive(Clone, Copy)]
enum Loc {
    Reg(u8),
    Stack(i32),
}

struct Fun {
    vars: HashMap<String, Loc>,
    nvars: usize,
    loops: Vec<(Vec<usize>, Vec<usize>)>,
    /// (jump to patch, source line, runtime op that reports the error)
    traps: Vec<(usize, usize, u32)>,
    line: usize,
    max: usize,
    /// One entry per call being inlined: the jumps its return: statements take.
    inlined: Vec<Vec<usize>>,
    budget: usize,
    regs: &'static [u8],
    called: bool,
}

impl Fun {
    fn slot(&mut self) -> Loc {
        let i = self.nvars;
        self.nvars += 1;
        self.max = self.max.max(self.nvars);
        match self.regs.get(i) {
            Some(r) => Loc::Reg(*r),
            None => Loc::Stack(-8 * (VAR_REGS.len() + 1 + i - self.regs.len()) as i32),
        }
    }
}

impl Gen<'_> {
    fn mov(&mut self, dst: u8, src: u8) {
        self.b(&[0x48 | (src >> 3) << 2 | dst >> 3, 0x89, 0xc0 | (src & 7) << 3 | (dst & 7)]);
    }
    fn mem(&mut self, op: u8, reg: u8, base: u8, disp: i32) {
        self.b(&[0x48 | (reg >> 3) << 2 | base >> 3, op, 0x80 | (reg & 7) << 3 | (base & 7)]);
        self.d32(disp as u32);
    }
    fn get(&mut self, dst: u8, l: Loc) {
        match l {
            Loc::Reg(r) => self.mov(dst, r),
            Loc::Stack(d) => self.mem(0x8b, dst, RBP, d),
        }
    }
    fn put(&mut self, l: Loc) {
        match l {
            Loc::Reg(r) => self.mov(r, RAX),
            Loc::Stack(d) => self.mem(0x89, RAX, RBP, d),
        }
    }
    fn push_reg(&mut self, r: u8) {
        if r > 7 {
            self.b(&[0x41]);
        }
        self.b(&[0x50 + (r & 7)]);
    }
    fn pop_reg(&mut self, r: u8) {
        if r > 7 {
            self.b(&[0x41]);
        }
        self.b(&[0x58 + (r & 7)]);
    }

    /// Emits the guarded entry point for `f`. The generic body must follow immediately.
    pub(super) fn int_entry(&mut self, f: &Func) -> usize {
        let n = f.params.len();
        let mut generic = vec![];
        for i in 0..n {
            self.b(&[0xf6, 0x82]); // test byte [rdx + disp32], 1
            self.d32(8 * i as u32);
            self.b(&[1]);
            generic.push(self.jcc(0x84));
        }
        // Try the optimized version. Save what it may clobber, plus a place to bail out to.
        self.b(&[0x55, 0x53, 0x41, 0x54, 0x41, 0x55, 0x41, 0x56]); // push rbp, rbx, r12, r13, r14
        self.b(&[0x41, 0xff, 0x77, 0x20, 0x52]); // push [r15+32] ; push rdx
        self.b(&[0x48, 0x8d, 0x05]); // lea rax, [rip + bail]
        let bail = self.code.len();
        self.d32(0);
        self.b(&[0x50, 0x49, 0x89, 0x67, 0x20]); // push rax ; mov [r15+32], rsp
        self.int_call(f, "fast");
        self.b(&[0x48, 0xff, 0xc0, 0x48, 0x83, 0xc4, 0x10]); // inc rax ; add rsp, 16
        self.b(&[0x41, 0x8f, 0x47, 0x20]); // pop [r15+32]
        self.b(&[0x41, 0x5e, 0x41, 0x5d, 0x41, 0x5c, 0x5b, 0x5d, 0xc3]); // pop r14, r13, r12, rbx, rbp ; ret
        self.land(bail);
        // Bailed out: restore everything and run the exact version, which reports any error.
        self.b(&[0x5a, 0x41, 0x8f, 0x47, 0x20]); // pop rdx ; pop [r15+32]
        self.b(&[0x41, 0x5e, 0x41, 0x5d, 0x41, 0x5c, 0x5b, 0x5d]);
        self.int_call(f, "int");
        self.b(&[0x48, 0xff, 0xc0, 0xc3]); // inc rax ; ret
        for at in generic {
            self.land(at);
        }
        self.code.len()
    }

    /// Untags the arguments at rdx into registers and calls the given version of `f`.
    fn int_call(&mut self, f: &Func, version: &str) {
        let n = f.params.len();
        self.mov(R10, 2);
        for i in 0..n {
            let r = ARG_REGS[i];
            self.mem(0x8b, r, R10, 8 * (n - 1 - i) as i32);
            self.b(&[0x48 | r >> 3, 0xff, 0xc8 | (r & 7)]); // dec r
        }
        self.b(&[0xe8]);
        self.calls.push((self.code.len(), format!("{version}/{}", f.name)));
        self.d32(0);
    }

    pub(super) fn int_function(&mut self, f: &Func) {
        if f.params.len() <= 4 {
            let (code, calls, fixes) = (self.code.len(), self.calls.len(), self.data_fix.len());
            if !self.int_body(f, &LEAF_REGS) {
                return;
            }
            // A real call would clobber r8-r11: throw that attempt away.
            self.code.truncate(code);
            self.calls.truncate(calls);
            self.data_fix.truncate(fixes);
        }
        self.int_body(f, &VAR_REGS);
    }

    /// Emits the unboxed body. Returns whether it contains a real call.
    fn int_body(&mut self, f: &Func, regs: &'static [u8]) -> bool {
        let mut fun = Fun { vars: HashMap::new(), nvars: 0, loops: vec![], traps: vec![], line: f.line, max: 0, inlined: vec![], budget: INLINE_BUDGET, regs, called: false };
        self.int_base_case(f);
        let (mut names, mut globs) = (f.params.clone(), vec![]);
        collect(&f.body, &mut names, &mut globs);
        for n in names {
            if !fun.vars.contains_key(&n) {
                let l = fun.slot();
                fun.vars.insert(n, l);
            }
        }
        let fors = count_fors(&f.body);
        let mut calls = false;
        walk(&f.body, &mut |e| calls |= matches!(e, E::Call(..)));
        // Inlined calls add variables, so a function with calls saves every variable register.
        let saved = if calls { VAR_REGS.len() } else { (fun.nvars + 2 * fors).min(VAR_REGS.len()) };
        self.b(&[0x55, 0x48, 0x89, 0xe5]); // push rbp ; mov rbp, rsp
        for r in &VAR_REGS[..saved] {
            self.push_reg(*r);
        }
        // Stack slots start below the register save slots. The size is patched in at the end.
        self.b(&[0x48, 0x81, 0xec]);
        let frame = self.code.len();
        self.d32(0);
        self.b(&[0x49, 0x3b, 0x67, 0x18]); // cmp rsp, [r15+24]
        let at = self.jcc(0x86); // jbe
        fun.traps.push((at, f.body.first().map_or(f.line, |s| s.line), 28));
        for (i, p) in f.params.iter().enumerate() {
            let l = fun.vars[p];
            self.mov(RAX, ARG_REGS[i]);
            self.put(l);
        }
        self.int_block(&f.body, &mut fun, saved);
        self.b(&[0x0f, 0x0b]); // ud2: inference proved every path returns
        let spilled = fun.max.saturating_sub(regs.len()) as u32;
        self.code[frame..frame + 4].copy_from_slice(&(8 * spilled).to_le_bytes());
        for (at, line, op) in std::mem::take(&mut fun.traps) {
            self.land(at);
            self.mark(line);
            self.rt(op, 0);
        }
        fun.called
    }

    /// `if: a < 2; return: a; end:` at the top of a function returns before any frame is set up.
    pub(super) fn int_base_case(&mut self, f: &Func) {
        let Some(S { k: K::If(arms, other), .. }) = f.body.first() else { return };
        let ([(E::Bin(op, l, r), body)], true) = (arms.as_slice(), other.is_empty()) else { return };
        let [S { k: K::Return(Some(value)), .. }] = body.as_slice() else { return };
        let cc: u8 = match *op {
            "==" => 0x84, "!=" => 0x85, "<" => 0x8c, "<=" => 0x8e, ">" => 0x8f, ">=" => 0x8d, _ => return,
        };
        let reg = |e: &E| match e {
            E::Var(v, _) => f.params.iter().position(|p| p == v).map(|i| ARG_REGS[i]),
            _ => None,
        };
        let simple = |e: &E| reg(e).is_some() || small(e).is_some();
        if !simple(l) || !simple(r) || !simple(value) {
            return;
        }
        let load = |g: &mut Self, dst: u8, e: &E| match reg(e) {
            Some(src) => g.mov(dst, src),
            None => {
                g.b(&[0x48, 0xc7, 0xc0 | dst]);
                g.d32(small(e).unwrap() as u32);
            }
        };
        // Only rax and r10 are touched: the argument registers must survive.
        load(self, RAX, l);
        match reg(r) {
            Some(src) => self.mov(R10, src),
            None => {
                self.b(&[0x49, 0xc7, 0xc2]);
                self.d32(small(r).unwrap() as u32);
            }
        }
        self.b(&[0x4c, 0x39, 0xd0]); // cmp rax, r10
        let over = self.jcc(cc ^ 1);
        load(self, RAX, value);
        self.b(&[0xc3]);
        self.land(over);
    }

    fn int_inline(&mut self, f: &Func, args: &[E], fun: &mut Fun, saved: usize) {
        for a in args {
            self.int_expr(a, fun, saved);
            self.push();
        }
        let outer = std::mem::take(&mut fun.vars);
        let (nvars, line, loops) = (fun.nvars, fun.line, std::mem::take(&mut fun.loops));
        let (mut names, mut globs) = (f.params.clone(), vec![]);
        collect(&f.body, &mut names, &mut globs);
        for n in names {
            if !fun.vars.contains_key(&n) {
                let l = fun.slot();
                fun.vars.insert(n, l);
            }
        }
        for p in f.params.iter().rev() {
            self.pop_reg(RAX);
            let l = fun.vars[p];
            self.put(l);
        }
        fun.inlined.push(vec![]);
        self.int_block(&f.body, fun, saved);
        for at in fun.inlined.pop().unwrap() {
            self.land(at);
        }
        fun.vars = outer;
        (fun.nvars, fun.line, fun.loops) = (nvars, line, loops);
    }

    fn loop_top(&mut self) -> usize {
        while self.code.len() % 32 != 0 {
            self.b(&[0x90]);
        }
        self.code.len()
    }
    fn land_at(&mut self, at: usize, target: usize) {
        let rel = (target as i64 - (at as i64 + 4)) as i32;
        self.code[at..at + 4].copy_from_slice(&rel.to_le_bytes());
    }

    fn int_block(&mut self, body: &[S], fun: &mut Fun, saved: usize) {
        for s in body {
            fun.line = s.line;
            match &s.k {
                K::Assign { name, value, .. } => {
                    self.int_expr(value, fun, saved);
                    let l = fun.vars[name];
                    self.put(l);
                }
                K::Expr(e) => self.int_expr(e, fun, saved),
                K::Return(e) => {
                    self.int_expr(e.as_ref().unwrap(), fun, saved);
                    if !fun.inlined.is_empty() {
                        let at = self.jmp();
                        fun.inlined.last_mut().unwrap().push(at);
                        continue;
                    }
                    self.b(&[0x48, 0x8d, 0x65, (-8 * saved as i8) as u8]); // lea rsp, [rbp - 8*saved]
                    for r in VAR_REGS[..saved].iter().rev() {
                        self.pop_reg(*r);
                    }
                    self.b(&[0x5d, 0xc3]); // pop rbp ; ret
                }
                K::Break | K::Continue => {
                    let at = self.jmp();
                    let l = fun.loops.last_mut().unwrap();
                    if matches!(s.k, K::Break) { l.0.push(at) } else { l.1.push(at) }
                }
                K::Block(b) => self.int_block(b, fun, saved),
                K::If(arms, other) => {
                    let mut done = vec![];
                    for (c, b) in arms {
                        fun.line = s.line;
                        let mut no = vec![];
                        self.int_cond(c, false, &mut no, fun, saved);
                        self.int_block(b, fun, saved);
                        done.push(self.jmp());
                        for at in no {
                            self.land(at);
                        }
                    }
                    self.int_block(other, fun, saved);
                    for at in done {
                        self.land(at);
                    }
                }
                // Loops test their condition at the bottom: one jump per iteration instead of two.
                K::While(c, b) => {
                    let enter = self.jmp();
                    let top = self.loop_top();
                    fun.loops.push((vec![], vec![]));
                    self.int_block(b, fun, saved);
                    let (breaks, conts) = fun.loops.pop().unwrap();
                    for at in conts.into_iter().chain([enter]) {
                        self.land(at);
                    }
                    fun.line = s.line;
                    let mut again = vec![];
                    self.int_cond(c, true, &mut again, fun, saved);
                    for at in again {
                        self.land_at(at, top);
                    }
                    for at in breaks {
                        self.land(at);
                    }
                }
                K::For(v, from, Some(to), b) => {
                    let (a, z) = (fun.slot(), fun.slot());
                    self.int_expr(from, fun, saved);
                    self.put(a);
                    self.int_expr(to, fun, saved);
                    self.put(z);
                    let enter = self.jmp();
                    let top = self.loop_top();
                    self.get(RAX, a);
                    let var = fun.vars[v];
                    self.put(var);
                    fun.loops.push((vec![], vec![]));
                    self.int_block(b, fun, saved);
                    let (breaks, conts) = fun.loops.pop().unwrap();
                    for at in conts {
                        self.land(at);
                    }
                    self.get(RAX, a);
                    self.b(&[0x48, 0x83, 0xc0, 0x02]); // add rax, 2
                    let last = self.jcc(0x80); // jo: that was the largest int
                    self.put(a);
                    self.land(enter);
                    self.get(RCX, z);
                    self.get(RAX, a);
                    self.b(&[0x48, 0x39, 0xc8]); // cmp rax, rcx
                    let again = self.jcc(0x8e); // jle
                    self.land_at(again, top);
                    for at in breaks.into_iter().chain([last]) {
                        self.land(at);
                    }
                }
                _ => unreachable!(),
            }
        }
    }

    /// Leaves the left operand in rax and the right one in rcx.
    fn int_operands(&mut self, l: &E, r: &E, fun: &mut Fun, saved: usize) {
        match (l, r) {
            (_, E::Int(n)) => {
                self.int_expr(l, fun, saved);
                self.b(&[0x48, 0xb9]); // mov rcx, imm64
                self.b(&(n << 1).to_le_bytes());
            }
            (_, E::Var(v, _)) => {
                self.int_expr(l, fun, saved);
                self.get(RCX, fun.vars[v]);
            }
            // Reading a variable has no side effects, so the right side can go first.
            (E::Var(v, _), _) => {
                self.int_expr(r, fun, saved);
                self.mov(RCX, RAX);
                self.get(RAX, fun.vars[v]);
            }
            _ => {
                self.int_expr(l, fun, saved);
                self.push();
                self.int_expr(r, fun, saved);
                self.mov(RCX, RAX);
                self.pop_reg(RAX);
            }
        }
    }

    fn overflow_check(&mut self, fun: &mut Fun) {
        let at = self.jcc(0x80);
        fun.traps.push((at, fun.line, 35));
    }

    fn int_expr(&mut self, e: &E, fun: &mut Fun, saved: usize) {
        match e {
            E::Int(n) => self.imm((*n << 1) as u64),
            E::Var(v, _) => self.get(RAX, fun.vars[v]),
            E::Neg(x) => {
                self.int_expr(x, fun, saved);
                self.b(&[0x48, 0xf7, 0xd8]); // neg rax
                self.overflow_check(fun);
            }
            E::Bin(op @ ("+" | "-"), l, r) if small(r).is_some() => {
                self.int_expr(l, fun, saved);
                self.b(&[0x48, if *op == "+" { 0x05 } else { 0x2d }]); // add/sub rax, imm32
                self.d32(small(r).unwrap() as u32);
                self.overflow_check(fun);
            }
            E::Bin("%", l, r) if matches!(**r, E::Int(d) if (2..1 << 61).contains(&d)) => {
                let E::Int(d) = **r else { unreachable!() };
                // Tagged values are 2n, and 2n % 2d == 2(n % d), so divide by 2d directly.
                let (m, shift) = magic(d << 1);
                self.int_expr(l, fun, saved);
                self.mov(RCX, RAX);
                self.b(&[0x48, 0xb8]); // mov rax, m
                self.b(&m.to_le_bytes());
                self.b(&[0x48, 0xf7, 0xe9]); // imul rcx
                if m < 0 {
                    self.b(&[0x48, 0x01, 0xca]); // add rdx, rcx
                }
                if shift > 0 {
                    self.b(&[0x48, 0xc1, 0xfa, shift]); // sar rdx, shift
                }
                self.b(&[0x48, 0x89, 0xc8, 0x48, 0xc1, 0xe8, 63, 0x48, 0x01, 0xc2]); // rdx += sign bit of n
                self.b(&[0x48, 0xb8]); // mov rax, 2d
                self.b(&(d << 1).to_le_bytes());
                self.b(&[0x48, 0x0f, 0xaf, 0xd0, 0x48, 0x89, 0xc8, 0x48, 0x29, 0xd0]); // rax = n - q * 2d
            }
            E::Bin(op, l, r) => {
                self.int_operands(l, r, fun, saved);
                match *op {
                    "+" => self.b(&[0x48, 0x01, 0xc8]),
                    "-" => self.b(&[0x48, 0x29, 0xc8]),
                    "*" => self.b(&[0x48, 0xd1, 0xf9, 0x48, 0x0f, 0xaf, 0xc1]), // sar rcx, 1 ; imul rax, rcx
                    _ => {
                        self.b(&[0x48, 0x85, 0xc9]); // test rcx, rcx
                        let at = self.jcc(0x84);
                        fun.traps.push((at, fun.line, 36));
                        // A 32-bit divide is several times faster, and most values fit.
                        self.b(&[0x48, 0x89, 0xc2, 0x48, 0x09, 0xca, 0x48, 0xc1, 0xea, 32]); // rdx = (rax | rcx) >> 32
                        let wide = self.jcc(0x85);
                        self.b(&[0x31, 0xd2, 0xf7, 0xf1, 0x89, 0xd0]); // xor edx, edx ; div ecx ; mov eax, edx
                        let done = self.jmp();
                        self.land(wide);
                        self.b(&[0x48, 0x99, 0x48, 0xf7, 0xf9, 0x48, 0x89, 0xd0]); // cqo ; idiv rcx ; mov rax, rdx
                        self.land(done);
                        return;
                    }
                }
                self.overflow_check(fun);
            }
            E::Call(name, args, _) => {
                let p = self.p;
                let f = p.funcs.iter().find(|f| f.name == *name).unwrap();
                let cost = size(&f.body);
                if fun.inlined.len() < INLINE_DEPTH && cost <= fun.budget {
                    fun.budget -= cost;
                    self.int_inline(f, args, fun, saved);
                    return;
                }
                fun.called = true;
                for a in args {
                    self.int_expr(a, fun, saved);
                    self.push();
                }
                for i in (0..args.len()).rev() {
                    self.pop_reg(ARG_REGS[i]);
                }
                self.b(&[0xe8]);
                self.calls.push((self.code.len(), format!("int/{name}")));
                self.d32(0);
            }
            _ => unreachable!(),
        }
    }

    /// Emits jumps (added to `out`) taken when `e` is truthy == `when`; otherwise falls through.
    fn int_cond(&mut self, e: &E, when: bool, out: &mut Vec<usize>, fun: &mut Fun, saved: usize) {
        match e {
            E::Bool(x) => {
                if *x == when {
                    out.push(self.jmp());
                }
            }
            E::Not(x) => self.int_cond(x, !when, out, fun, saved),
            E::Bin(op @ ("and" | "or"), l, r) => {
                if (*op == "or") == when {
                    self.int_cond(l, when, out, fun, saved);
                    self.int_cond(r, when, out, fun, saved);
                } else {
                    let mut skip = vec![];
                    self.int_cond(l, !when, &mut skip, fun, saved);
                    self.int_cond(r, when, out, fun, saved);
                    for at in skip {
                        self.land(at);
                    }
                }
            }
            E::Bin(op @ ("==" | "!=" | "<" | "<=" | ">" | ">="), l, r) => {
                if let Some(n) = small(r) {
                    self.int_expr(l, fun, saved);
                    self.b(&[0x48, 0x3d]); // cmp rax, imm32
                    self.d32(n as u32);
                } else {
                    self.int_operands(l, r, fun, saved);
                    self.b(&[0x48, 0x39, 0xc8]); // cmp rax, rcx
                }
                let cc = match *op {
                    "==" => 0x84, "!=" => 0x85, "<" => 0x8c, "<=" => 0x8e, ">" => 0x8f, _ => 0x8d,
                };
                out.push(self.jcc(if when { cc } else { cc ^ 1 }));
            }
            _ => {
                self.int_expr(e, fun, saved);
                self.b(&[0x48, 0x85, 0xc0]); // test rax, rax
                out.push(self.jcc(if when { 0x85 } else { 0x84 }));
            }
        }
    }
}

fn count_fors(body: &[S]) -> usize {
    body.iter()
        .map(|s| match &s.k {
            K::For(_, _, _, b) => 1 + count_fors(b),
            K::While(_, b) | K::Block(b) => count_fors(b),
            K::If(arms, other) => arms.iter().map(|(_, b)| count_fors(b)).sum::<usize>() + count_fors(other),
            _ => 0,
        })
        .sum()
}
