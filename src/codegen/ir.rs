//! Optimizing backend for integer functions: AST -> IR -> register allocation -> x86_64.
//!
//! Every function handled here also has an exact version in `native.rs`. Integer functions have
//! no side effects, so the code emitted here never reports errors itself: on overflow, division by
//! zero or the stack limit it unwinds to the entry point, which reruns the call in the exact
//! version. That is what allows passes which reorder arithmetic, such as accumulator recursion.
//!
//! Values are tagged as in `native.rs`: an int n is held as `n << 1`.
use super::*;

/// How deep calls are inlined, and how many AST nodes one function may grow by.
const INLINE_DEPTH: usize = 5;
const INLINE_BUDGET: usize = 2500;

type V = usize;

/// For a recurrence such as
///     if: n < 2; return: n; end:  return:; f: n - 1 | + f: n - 2
/// returns a body that first handles large n by expanding the nearest self-call once, which makes
/// calls coincide (f(n-1) itself calls f(n-2)), and then computes each distinct call only once.
/// Sound because int functions have no side effects. Every intermediate value is one the original
/// computes too.
fn unfold(f: &Func) -> Option<Vec<S>> {
    let [n] = &f.params[..] else { return None };
    let [S { k: K::If(arms, other), line }, S { k: K::Return(Some(rec)), .. }] = &f.body[..] else { return None };
    let [(E::Bin(cmp @ ("<" | "<="), x, c), base)] = &arms[..] else { return None };
    let (E::Var(x, at), E::Int(c), [S { k: K::Return(Some(base)), .. }], true) = (&**x, &**c, &base[..], other.is_empty()) else { return None };
    let small = 1i64 << 32;
    if x != n || !(-small..small).contains(c) {
        return None;
    }
    let (at, line) = (*at, *line);
    // The first n for which the base case does not apply.
    let first = if *cmp == "<" { *c } else { c + 1 };
    fn scan(e: &E, f: &str, n: &str, calls: Option<&mut Vec<i64>>) -> bool {
        let mut calls = calls;
        match e {
            E::Int(_) => true,
            E::Var(v, _) => v == n,
            E::Bin("+" | "-" | "*", l, r) => scan(l, f, n, calls.as_deref_mut()) && scan(r, f, n, calls),
            E::Call(name, args, _) if name == f => match (calls, &args[..]) {
                (Some(calls), [E::Bin("-", v, k)]) => match (&**v, &**k) {
                    (E::Var(v, _), E::Int(k)) if v == n && (1..1024).contains(k) => {
                        calls.push(*k);
                        true
                    }
                    _ => false,
                },
                _ => false,
            },
            _ => false,
        }
    }
    let mut calls = vec![];
    if !scan(base, &f.name, n, None) || !scan(rec, &f.name, n, Some(&mut calls)) || calls.len() < 2 {
        return None;
    }
    let near = *calls.iter().min()?;
    let mut distinct: Vec<i64> = vec![];
    let mut total = 0;
    for &k in &calls {
        let inner: Vec<i64> = if k == near { calls.iter().map(|j| j + k).collect() } else { vec![k] };
        for k in inner {
            total += 1;
            if !distinct.contains(&k) {
                distinct.push(k);
            }
        }
    }
    if distinct.len() == total || distinct.len() > 4 {
        return None;
    }
    // `rec` with n replaced by n - shift, and self-calls replaced by the variable holding their result.
    fn build(e: &E, n: &str, at: usize, shift: i64, near: Option<(i64, &E)>) -> E {
        match e {
            E::Int(i) => E::Int(*i),
            E::Var(..) if shift == 0 => E::Var(n.to_string(), at),
            E::Var(..) => E::Bin("-", Box::new(E::Var(n.to_string(), at)), Box::new(E::Int(shift))),
            E::Bin(op, l, r) => E::Bin(op, Box::new(build(l, n, at, shift, near)), Box::new(build(r, n, at, shift, near))),
            E::Call(_, args, _) => {
                let [E::Bin(_, _, k)] = &args[..] else { unreachable!() };
                let E::Int(k) = **k else { unreachable!() };
                match near {
                    Some((m, rec)) if m == k => build(rec, n, at, k, None),
                    _ => E::Var(format!("\0{}", k + shift), at),
                }
            }
            _ => unreachable!(),
        }
    }
    let var = |name: &str| Box::new(E::Var(name.to_string(), at));
    let mut fast: Vec<S> = distinct
        .iter()
        .map(|k| {
            let call = E::Call(f.name.clone(), vec![E::Bin("-", var(n), Box::new(E::Int(*k)))], at);
            S { k: K::Assign { name: format!("\0{k}"), global: false, value: call, stc: None, cst: None }, line }
        })
        .collect();
    fast.push(S { k: K::Return(Some(build(rec, n, at, 0, Some((near, rec))))), line });
    let big = E::Bin(">=", var(n), Box::new(E::Int(first + near)));
    let mut body = vec![S { k: K::If(vec![(big, fast)], vec![]), line }];
    // The original body, for n near the base case.
    let again = |e: &E| -> E {
        fn copy(e: &E) -> E {
            match e {
                E::Int(i) => E::Int(*i),
                E::Var(v, at) => E::Var(v.clone(), *at),
                E::Bin(op, l, r) => E::Bin(op, Box::new(copy(l)), Box::new(copy(r))),
                E::Call(name, args, at) => E::Call(name.clone(), args.iter().map(copy).collect(), *at),
                _ => unreachable!(),
            }
        }
        copy(e)
    };
    let low = E::Bin(cmp, var(n), Box::new(E::Int(*c)));
    body.push(S { k: K::If(vec![(low, vec![S { k: K::Return(Some(again(base))), line }])], vec![]), line });
    body.push(S { k: K::Return(Some(again(rec))), line });
    Some(body)
}

#[derive(Clone, Copy)]
enum O {
    V(V),
    I(i64), // already tagged
}

#[derive(Clone, Copy, PartialEq)]
enum Op {
    Add,
    Sub,
    Mul,
    Rem,
}

enum Ins {
    Mov(V, O),
    Bin(Op, V, O, O),
    /// d = a - k, proven not to overflow
    SubSafe(V, O, i64),
    /// d = a % c, for a constant c >= 2 (untagged)
    RemC(V, O, i64),
    /// r = (r + step) mod c, where 0 <= r, step < c
    ModStep(V, V, i64),
    Call(V, String, Vec<O>),
    /// Calls runtime operation `op` with these values (tagged), after the code address of a chunk
    /// if there is one. d is the untagged result, or 1 if the operation declined.
    Rt(V, u32, Option<usize>, Vec<O>),
    /// d = untagged value of entry k of a loop region's variable buffer
    LoadBuf(V, V, usize),
    /// Writes v back to entry k of the buffer, unless it still holds the "never assigned" marker.
    StoreBuf(V, V, usize),
}

enum T {
    Open,
    Jmp(usize),
    /// Condition code (the second byte of a near jcc), operands, then-block, else-block.
    Br(u8, O, O, usize, usize),
    /// First block if a % b == 0, else the second.
    Divides(O, O, usize, usize),
    /// Advances a for-loop counter; leaves for the second block if it was the largest int.
    Step(V, usize, usize),
    Ret(O),
    Bail,
}

struct Block {
    ins: Vec<Ins>,
    end: T,
    /// Lower bounds (tagged) known on entry, merged over the edges seen so far.
    facts: Option<HashMap<V, i64>>,
}

#[derive(Clone)]
struct Frame {
    vars: HashMap<String, V>,
    loops: Vec<(usize, usize)>, // (break to, continue to)
    /// (modulus, multiplier, loop variable) -> register holding (multiplier * variable) % modulus
    known: Vec<(i64, String, String, V)>,
    /// Where `return` goes when this body is inlined.
    ret: Option<(V, usize)>,
}

struct Lower<'a> {
    p: &'a Program,
    f: &'a Func,
    blocks: Vec<Block>,
    layout: Vec<usize>,
    cur: usize,
    nv: usize,
    fr: Frame,
    depth: usize,
    budget: usize,
    /// Accumulator and loop head, when self-recursion in return position becomes a loop.
    acc: Option<(V, usize)>,
    /// Iterations such a loop may run before handing over to the exact version,
    /// so recursion that never ends still reports a stack overflow.
    fuel: V,
    params: Vec<V>,
    lb: HashMap<V, i64>,
    ints: &'a HashSet<String>,
    /// Loops outlined to run on several cores, emitted ahead of this code.
    chunks: Vec<Lower<'a>>,
    /// Set inside such a chunk: the variable being summed. Its terms must not be negative.
    summing: Option<String>,
}

fn cond_code(op: &str) -> Option<u8> {
    Some(match op {
        "==" => 0x84, "!=" => 0x85, "<" => 0x8c, "<=" => 0x8e, ">" => 0x8f, ">=" => 0x8d,
        _ => return None,
    })
}

impl<'a> Lower<'a> {
    fn new(p: &'a Program, f: &'a Func, ints: &'a HashSet<String>) -> Self {
        Lower {
            ints, chunks: vec![], summing: None,
            p, f, blocks: vec![], layout: vec![], cur: 0, nv: 0,
            fr: Frame { vars: HashMap::new(), loops: vec![], known: vec![], ret: None },
            depth: 0, budget: INLINE_BUDGET, acc: None, fuel: 0, params: vec![], lb: HashMap::new(),
        }
    }
    fn v(&mut self) -> V {
        self.nv += 1;
        self.nv - 1
    }
    fn block(&mut self) -> usize {
        self.blocks.push(Block { ins: vec![], end: T::Open, facts: None });
        self.blocks.len() - 1
    }
    /// Every predecessor of a block is finished before the block is placed, except for loop
    /// tops and the accumulator loop head, which have no usable facts at that point anyway.
    fn place(&mut self, b: usize) {
        self.layout.push(b);
        self.cur = b;
        self.lb = self.blocks[b].facts.clone().unwrap_or_default();
    }
    fn edge(&mut self, to: usize, facts: HashMap<V, i64>) {
        match &mut self.blocks[to].facts {
            Some(have) => {
                have.retain(|v, bound| match facts.get(v) {
                    Some(other) => {
                        *bound = (*bound).min(*other);
                        true
                    }
                    None => false,
                });
            }
            none => *none = Some(facts),
        }
    }
    fn end(&mut self, t: T) {
        if !matches!(self.blocks[self.cur].end, T::Open) {
            return;
        }
        match &t {
            T::Br(cc, O::V(v), O::I(c), yes, no) => {
                let (mut y, mut n) = (self.lb.clone(), self.lb.clone());
                let raise = |m: &mut HashMap<V, i64>, to: i64| {
                    let e = m.entry(*v).or_insert(to);
                    *e = (*e).max(to);
                };
                match cc {
                    0x8c => raise(&mut n, *c),
                    0x8e => raise(&mut n, c.saturating_add(2)),
                    0x8f => raise(&mut y, c.saturating_add(2)),
                    0x8d => raise(&mut y, *c),
                    _ => {}
                }
                self.edge(*yes, y);
                self.edge(*no, n);
            }
            _ => {
                for to in succ(&t) {
                    self.edge(to, self.lb.clone());
                }
            }
        }
        self.blocks[self.cur].end = t;
    }
    fn emit(&mut self, mut i: Ins) {
        let low = |o: &O, lb: &HashMap<V, i64>| match o {
            O::I(n) => Some(*n),
            O::V(v) => lb.get(v).copied(),
        };
        let mut bound = None;
        match &i {
            Ins::Mov(_, a) => bound = low(a, &self.lb),
            Ins::Bin(Op::Sub, d, a, O::I(k)) if *k > 0 => {
                if let Some(b) = low(a, &self.lb).and_then(|b| b.checked_sub(*k)) {
                    // a >= bound and a - k still fits: this subtraction cannot overflow.
                    bound = Some(b);
                    i = Ins::SubSafe(*d, *a, *k);
                }
            }
            _ => {}
        }
        match (def(&i), bound) {
            (Some(d), Some(b)) => {
                self.lb.insert(d, b);
            }
            (Some(d), None) => {
                self.lb.remove(&d);
            }
            _ => {}
        }
        self.blocks[self.cur].ins.push(i);
    }

    /// d = x. If x was just computed into a temporary created after `fresh`, computes it into d.
    fn into(&mut self, d: V, x: O, fresh: V) {
        if let (O::V(t), Some(Ins::Bin(_, out, _, _) | Ins::SubSafe(out, _, _) | Ins::RemC(out, _, _) | Ins::Call(out, _, _))) = (x, self.blocks[self.cur].ins.last_mut()) {
            if t >= fresh && *out == t {
                *out = d;
                match self.lb.remove(&t) {
                    Some(b) => self.lb.insert(d, b),
                    None => self.lb.remove(&d),
                };
                return;
            }
        }
        self.emit(Ins::Mov(d, x));
    }

    fn expr(&mut self, e: &E) -> O {
        match e {
            E::Int(n) => O::I(n << 1),
            E::Var(v, _) => O::V(self.fr.vars[v]),
            E::Neg(x) => {
                let x = self.expr(x);
                let d = self.v();
                self.emit(Ins::Bin(Op::Sub, d, O::I(0), x));
                O::V(d)
            }
            E::Bin(op, l, r) => {
                if let (&"%", E::Int(c)) = (op, &**r) {
                    if let E::Bin("*", a, b) = &**l {
                        if let (E::Var(x, _), E::Var(y, _)) = (&**a, &**b) {
                            let hit = self.fr.known.iter().find(|k| k.0 == *c && ((&k.1, &k.2) == (x, y) || (&k.1, &k.2) == (y, x)));
                            if let Some(k) = hit {
                                return O::V(k.3);
                            }
                        }
                    }
                    if (2..1 << 61).contains(c) {
                        let a = self.expr(l);
                        let d = self.v();
                        self.emit(Ins::RemC(d, a, *c));
                        return O::V(d);
                    }
                }
                let (a, b) = (self.expr(l), self.expr(r));
                let d = self.v();
                let op = match *op {
                    "+" => Op::Add,
                    "-" => Op::Sub,
                    "*" => Op::Mul,
                    _ => Op::Rem,
                };
                self.emit(Ins::Bin(op, d, a, b));
                O::V(d)
            }
            E::Call(name, args, _) => {
                let p = self.p;
                let callee = p.funcs.iter().find(|f| f.name == *name).unwrap();
                let fresh = self.nv;
                let args: Vec<O> = args.iter().map(|a| self.expr(a)).collect();
                let d = self.v();
                let mut cost = callee.body.len();
                walk(&callee.body, &mut |_| cost += 1);
                // An unfolded recurrence is worth far more as a call than inlined.
                if self.depth < INLINE_DEPTH && cost <= self.budget && unfold(callee).is_none() {
                    self.budget -= cost;
                    self.inline(callee, args, d, fresh);
                } else {
                    self.emit(Ins::Call(d, name.clone(), args));
                }
                O::V(d)
            }
            _ => unreachable!(),
        }
    }

    fn inline(&mut self, f: &Func, args: Vec<O>, d: V, fresh: V) {
        let join = self.block();
        let mut vars = HashMap::new();
        let (mut names, mut globs) = (f.params.clone(), vec![]);
        collect(&f.body, &mut names, &mut globs);
        for n in names {
            if !vars.contains_key(&n) {
                let v = self.v();
                vars.insert(n, v);
            }
        }
        for (p, a) in f.params.iter().zip(args) {
            self.into(vars[p], a, fresh);
        }
        let inner = Frame { vars, loops: vec![], known: vec![], ret: Some((d, join)) };
        let outer = std::mem::replace(&mut self.fr, inner);
        self.depth += 1;
        self.body(&f.body);
        // Inference proved every path returns, so whatever is still open is unreachable.
        self.end(T::Jmp(join));
        self.depth -= 1;
        self.fr = outer;
        self.place(join);
    }

    fn cond(&mut self, e: &E, yes: usize, no: usize) {
        match e {
            E::Bool(x) => self.end(T::Jmp(if *x { yes } else { no })),
            E::Not(x) => self.cond(x, no, yes),
            E::Bin(op @ ("and" | "or"), l, r) => {
                let mid = self.block();
                if *op == "and" { self.cond(l, mid, no) } else { self.cond(l, yes, mid) }
                self.place(mid);
                self.cond(r, yes, no);
            }
            E::Bin(op, l, r) if cond_code(op).is_some() => {
                if let ("==" | "!=", E::Bin("%", x, y), E::Int(0)) = (*op, &**l, &**r) {
                    if !matches!(**y, E::Int(_)) {
                        let (a, b) = (self.expr(x), self.expr(y));
                        return self.end(if *op == "==" { T::Divides(a, b, yes, no) } else { T::Divides(a, b, no, yes) });
                    }
                }
                let (a, b) = (self.expr(l), self.expr(r));
                self.end(T::Br(cond_code(op).unwrap(), a, b, yes, no));
            }
            _ => {
                let a = self.expr(e);
                self.end(T::Br(0x85, a, O::I(0), yes, no));
            }
        }
    }

    fn body(&mut self, body: &[S]) {
        for s in body {
            if !matches!(self.blocks[self.cur].end, T::Open) {
                // Code after return, break or continue still needs somewhere to go.
                let dead = self.block();
                self.place(dead);
            }
            self.stmt(s);
        }
    }

    fn give_back(&mut self, value: O, fresh: V) {
        match (self.fr.ret, self.acc) {
            (Some((d, join)), _) => {
                self.into(d, value, fresh);
                self.end(T::Jmp(join));
            }
            (None, Some((acc, _))) => {
                let d = self.v();
                self.emit(Ins::Bin(Op::Add, d, value, O::V(acc)));
                self.end(T::Ret(O::V(d)));
            }
            (None, None) => self.end(T::Ret(value)),
        }
    }

    fn stmt(&mut self, s: &S) {
        match &s.k {
            K::Assign { name, value: E::Bin("+", _, term), .. } if self.summing.as_ref() == Some(name) => {
                let x = self.expr(term);
                let (fine, negative) = (self.block(), self.block());
                self.end(T::Br(0x8d, x, O::I(0), fine, negative));
                self.place(negative);
                self.end(T::Bail);
                self.place(fine);
                let d = self.fr.vars[name];
                self.emit(Ins::Bin(Op::Add, d, O::V(d), x));
            }
            K::Assign { name, value, .. } => {
                let fresh = self.nv;
                let x = self.expr(value);
                let d = self.fr.vars[name];
                self.into(d, x, fresh);
            }
            K::Expr(e) => {
                self.expr(e);
            }
            K::Return(Some(e)) => {
                if let (None, Some((acc, head))) = (self.fr.ret, self.acc) {
                    // return: rest + self: args   becomes   acc += rest, then loop.
                    let is_self = |e: &E| matches!(e, E::Call(n, _, _) if *n == self.f.name);
                    let tail = match e {
                        E::Bin("+", l, r) if is_self(r) => Some((Some(&**l), &**r)),
                        _ if is_self(e) => Some((None, e)),
                        _ => None,
                    };
                    if let Some((rest, E::Call(_, args, _))) = tail {
                        if let Some(rest) = rest {
                            let x = self.expr(rest);
                            self.emit(Ins::Bin(Op::Add, acc, O::V(acc), x));
                        }
                        let vals: Vec<V> = args
                            .iter()
                            .map(|a| {
                                let x = self.expr(a);
                                let t = self.v();
                                self.emit(Ins::Mov(t, x));
                                t
                            })
                            .collect();
                        for (p, t) in self.params.clone().into_iter().zip(vals) {
                            self.emit(Ins::Mov(p, O::V(t)));
                        }
                        let (fuel, dry) = (self.fuel, self.block());
                        self.emit(Ins::Bin(Op::Sub, fuel, O::V(fuel), O::I(2)));
                        self.end(T::Br(0x84, O::V(fuel), O::I(0), dry, head));
                        self.place(dry);
                        return self.end(T::Bail);
                    }
                }
                let fresh = self.nv;
                let x = self.expr(e);
                self.give_back(x, fresh);
            }
            K::Break => self.end(T::Jmp(self.fr.loops.last().unwrap().0)),
            K::Continue => self.end(T::Jmp(self.fr.loops.last().unwrap().1)),
            K::Block(b) => self.body(b),
            K::If(arms, other) => {
                let join = self.block();
                for (c, b) in arms {
                    let (yes, no) = (self.block(), self.block());
                    self.cond(c, yes, no);
                    self.place(yes);
                    self.body(b);
                    self.end(T::Jmp(join));
                    self.place(no);
                }
                self.body(other);
                self.end(T::Jmp(join));
                self.place(join);
            }
            K::While(c, b) => {
                let (top, test, exit) = (self.block(), self.block(), self.block());
                self.end(T::Jmp(test));
                self.place(top);
                self.fr.loops.push((exit, test));
                self.body(b);
                self.end(T::Jmp(test));
                self.fr.loops.pop();
                self.place(test);
                self.cond(c, top, exit);
                self.place(exit);
            }
            K::For(var, from, Some(to), b) => self.for_loop(var, from, to, b),
            _ => unreachable!(),
        }
    }

    fn for_loop(&mut self, var: &str, from: &E, to: &E, b: &[S]) {
        let (a, z) = (self.v(), self.v());
        let x = self.expr(from);
        self.emit(Ins::Mov(a, x));
        let x = self.expr(to);
        self.emit(Ins::Mov(z, x));
        let exit = self.block();
        self.outline(var, a, z, b);
        self.vectorise(var, a, z, b);

        // Modulo induction: (k * var) % c, with k fixed for the whole loop, can be carried from
        // one iteration to the next with an add and a compare instead of multiplying and dividing.
        let (mut changed, mut globs) = (vec![], vec![]);
        collect(b, &mut changed, &mut globs);
        let mut found: Vec<(i64, String)> = vec![];
        let mut size = 0;
        walk(b, &mut |e| {
            size += 1;
            if let E::Bin("%", l, r) = e {
                if let (E::Bin("*", p, q), E::Int(c)) = (&**l, &**r) {
                    if let (E::Var(p, _), E::Var(q, _)) = (&**p, &**q) {
                        let k = if p == var { q } else if q == var { p } else { return };
                        if (2..1 << 31).contains(c) && k != var && !found.contains(&(*c, k.clone())) {
                            found.push((*c, k.clone()));
                        }
                    }
                }
            }
        });
        found.retain(|(_, k)| !changed.contains(k) && self.fr.vars.contains_key(k));
        if changed.iter().any(|n| n == var) || size > 120 || found.len() > 3 {
            found.clear();
        }
        if !found.is_empty() {
            let slow = self.block();
            // Only valid while everything is non-negative and k * to fits.
            let check = |g: &mut Self, value: O| {
                let next = g.block();
                g.end(T::Br(0x8d, value, O::I(0), next, slow));
                g.place(next);
            };
            check(self, O::V(a));
            check(self, O::V(z));
            for (_, k) in &found {
                let kv = O::V(self.fr.vars[k]);
                check(self, kv);
            }
            let outer = self.fr.known.clone();
            let mut steps = vec![];
            for (c, k) in &found {
                let kv = O::V(self.fr.vars[k]);
                let (top, first, r, step) = (self.v(), self.v(), self.v(), self.v());
                self.emit(Ins::Bin(Op::Mul, top, kv, O::V(z)));
                self.emit(Ins::Bin(Op::Mul, first, kv, O::V(a)));
                self.emit(Ins::RemC(r, O::V(first), *c));
                self.emit(Ins::RemC(step, kv, *c));
                self.fr.known.push((*c, k.clone(), var.to_string(), r));
                steps.push((r, step, *c));
            }
            self.counted(var, a, z, b, exit, &steps);
            self.fr.known = outer;
            self.place(slow);
        }
        self.counted(var, a, z, b, exit, &[]);
        self.place(exit);
    }

    /// Continues at a new block with `target` set to the result of a runtime operation and the loop
    /// counter moved to the last pass, or unchanged if the operation declined.
    fn offload(&mut self, op: u32, chunk: Option<usize>, args: Vec<O>, target: V, a: V, z: V) {
        let r = self.v();
        self.emit(Ins::Rt(r, op, chunk, args));
        let (took, join) = (self.block(), self.block());
        self.end(T::Br(0x85, O::V(r), O::I(1), took, join));
        self.place(took);
        self.emit(Ins::Mov(target, O::V(r)));
        self.emit(Ins::Mov(a, O::V(z)));
        self.end(T::Jmp(join));
        self.place(join);
    }

    /// `for: j ...; s= s + k * j % c` is summed with vector instructions.
    fn vectorise(&mut self, var: &str, a: V, z: V, b: &[S]) {
        let [S { k: K::Assign { name, value: E::Bin("+", l, r), .. }, .. }] = b else { return };
        let (E::Var(s, _), E::Bin("%", prod, m)) = (&**l, &**r) else { return };
        let (E::Bin("*", x, y), E::Int(c)) = (&**prod, &**m) else { return };
        let (E::Var(x, _), E::Var(y, _)) = (&**x, &**y) else { return };
        let k = if x == var { y } else if y == var { x } else { return };
        if s != name || k == var || k == s || s == var || !(2..1 << 31).contains(c) {
            return;
        }
        let (kv, sv) = (self.fr.vars[k], self.fr.vars[s]);
        self.offload(62, None, vec![O::V(a), O::V(z), O::V(kv), O::V(sv), O::I(c << 1)], sv, a, z);
    }

    /// An outermost loop whose only effect is adding non-negative terms to one variable
    /// can have its passes run in any order, on any core.
    fn outline(&mut self, var: &str, a: V, z: V, b: &[S]) {
        if self.depth > 0 || !self.fr.loops.is_empty() || self.summing.is_some() || self.acc.is_some() {
            return;
        }
        fn sums<'s>(body: &'s [S], out: &mut Vec<&'s String>) -> bool {
            body.iter().all(|s| match &s.k {
                K::Assign { name, value: E::Bin("+", l, term), .. } if matches!(&**l, E::Var(v, _) if v == name) => {
                    let mut reads_itself = false;
                    walk_expr(term, &mut |e| reads_itself |= matches!(e, E::Var(v, _) if v == name));
                    if !reads_itself {
                        out.push(name);
                    }
                    true
                }
                K::If(arms, other) => arms.iter().all(|(_, b)| sums(b, out)) && sums(other, out),
                K::Block(b) | K::While(_, b) | K::For(_, _, _, b) => sums(b, out),
                K::Return(_) => false,
                _ => true,
            })
        }
        fn breaks(body: &[S]) -> bool {
            body.iter().any(|s| match &s.k {
                K::Break => true,
                K::If(arms, other) => arms.iter().any(|(_, b)| breaks(b)) || breaks(other),
                K::Block(b) => breaks(b),
                _ => false,
            })
        }
        let mut found = vec![];
        if !sums(b, &mut found) || breaks(b) {
            return;
        }
        let mut scan = Scan { p: self.p, ints: self.ints, r: Region::default() };
        let mut set: HashSet<String> = [var.to_string()].into();
        if scan.block(b, &mut set, 1).is_none() {
            return;
        }
        let r = scan.r;
        // Exactly one variable may carry a value from one pass to the next: the sum.
        let carried: Vec<&String> = r.assigned.iter().filter(|v| r.inputs.contains(*v) || !set.contains(*v)).collect();
        let mut inner_loops = HashSet::new();
        fn counters(body: &[S], out: &mut HashSet<String>) {
            for s in body {
                match &s.k {
                    K::For(v, E::Int(f), Some(E::Int(t)), b) if f <= t => {
                        out.insert(v.clone());
                        counters(b, out);
                    }
                    K::Block(b) => counters(b, out),
                    _ => {}
                }
            }
        }
        counters(b, &mut inner_loops);
        let carried: Vec<&String> = carried.into_iter().filter(|v| r.inputs.contains(*v) || !inner_loops.contains(*v)).collect();
        let [acc] = carried[..] else { return };
        if acc == var || r.assigned.contains(var) && b.iter().any(|s| matches!(&s.k, K::Assign { name, .. } if name == var)) {
            return;
        }
        // Every mention of the sum must be one of its own `s= s + term` updates.
        let updates = found.iter().filter(|n| **n == acc).count();
        let (mut names, mut globs, mut reads) = (vec![], vec![], 0);
        collect(b, &mut names, &mut globs);
        walk(b, &mut |e| reads += matches!(e, E::Var(v, _) if v == acc) as usize);
        if updates == 0 || reads != updates || names.iter().filter(|n| *n == acc).count() != updates {
            return;
        }
        let inputs: Vec<String> = r.vars.iter().filter(|v| r.inputs.contains(*v) && *v != acc && *v != var).cloned().collect();
        let mut lo = Lower::new(self.p, self.f, self.ints);
        lo.summing = Some(acc.clone());
        let buf = lo.v();
        lo.params = vec![buf];
        let entry = lo.block();
        lo.place(entry);
        let mut all: Vec<String> = r.vars.clone();
        if !all.iter().any(|v| v == var) {
            all.push(var.to_string());
        }
        for name in &all {
            let v = lo.v();
            lo.fr.vars.insert(name.clone(), v);
            match inputs.iter().position(|x| x == name) {
                Some(k) => lo.emit(Ins::LoadBuf(v, buf, 3 + k)),
                None => lo.emit(Ins::Mov(v, O::I(if name == acc { 0 } else { 1 }))),
            }
        }
        let (first, last) = (lo.v(), lo.v());
        lo.emit(Ins::LoadBuf(first, buf, 0));
        lo.emit(Ins::LoadBuf(last, buf, 1));
        let exit = lo.block();
        lo.vectorise(var, first, last, b);
        lo.counted(var, first, last, b, exit, &[]);
        lo.place(exit);
        let total = lo.fr.vars[acc];
        lo.emit(Ins::StoreBuf(buf, total, 2));
        lo.end(T::Ret(O::I(0)));
        let sv = self.fr.vars[acc];
        let mut args = vec![O::V(a), O::V(z), O::V(sv)];
        args.extend(inputs.iter().map(|n| O::V(self.fr.vars[n])));
        let id = self.chunks.len();
        self.chunks.push(lo);
        self.offload(61, Some(id), args, sv, a, z);
    }

    fn counted(&mut self, var: &str, a: V, z: V, b: &[S], exit: usize, steps: &[(V, V, i64)]) {
        let mut size = b.len();
        let mut simple = true;
        walk(b, &mut |e| {
            size += 1;
            simple &= !matches!(e, E::Call(..));
        });
        simple &= !b.iter().any(|s| matches!(s.k, K::For(..) | K::While(..)));
        if simple && size <= 40 {
            // Small loops first run four iterations per bounds check; the plain loop finishes up.
            let lim = self.v();
            self.emit(Ins::Bin(Op::Sub, lim, O::V(z), O::I(6)));
            // Each copy of the body gets its own residue, advanced by 4 steps at a time,
            // so consecutive iterations don't wait on each other.
            let mut lanes: Vec<(usize, [V; 4], V, i64)> = vec![];
            for (r, step, c) in steps {
                let idx = self.fr.known.iter().position(|k| k.3 == *r).unwrap();
                let mut lane = [*r; 4];
                for k in 1..4 {
                    lane[k] = self.v();
                    self.emit(Ins::Mov(lane[k], O::V(lane[k - 1])));
                    self.emit(Ins::ModStep(lane[k], *step, *c));
                }
                let four = self.v();
                self.emit(Ins::Mov(four, O::V(*step)));
                for _ in 0..3 {
                    self.emit(Ins::ModStep(four, *step, *c));
                }
                lanes.push((idx, lane, four, *c));
            }
            let (top, test, rest) = (self.block(), self.block(), self.block());
            self.end(T::Jmp(test));
            self.place(top);
            for k in 0..4 {
                let next = if k == 3 { test } else { self.block() };
                for (idx, lane, _, _) in &lanes {
                    self.fr.known[*idx].3 = lane[k];
                }
                let mut advance = vec![];
                if k == 3 {
                    for (_, lane, four, c) in &lanes {
                        advance.extend(lane.iter().map(|r| (*r, *four, *c)));
                    }
                }
                self.iteration(var, a, b, exit, &advance, next);
                if k < 3 {
                    self.place(next);
                }
            }
            self.place(test);
            self.end(T::Br(0x8e, O::V(a), O::V(lim), top, rest));
            self.place(rest);
            for (idx, lane, _, _) in &lanes {
                self.fr.known[*idx].3 = lane[0];
            }
        }
        let (top, test) = (self.block(), self.block());
        self.end(T::Jmp(test));
        self.place(top);
        self.iteration(var, a, b, exit, steps, test);
        self.place(test);
        self.end(T::Br(0x8e, O::V(a), O::V(z), top, exit));
    }

    /// One pass through a for-loop body and its increment, continuing at `next`.
    fn iteration(&mut self, var: &str, a: V, b: &[S], exit: usize, steps: &[(V, V, i64)], next: usize) {
        let latch = self.block();
        let d = self.fr.vars[var];
        self.emit(Ins::Mov(d, O::V(a)));
        self.fr.loops.push((exit, latch));
        self.body(b);
        self.end(T::Jmp(latch));
        self.fr.loops.pop();
        self.place(latch);
        for (r, step, c) in steps {
            self.emit(Ins::ModStep(*r, *step, *c));
        }
        self.end(T::Step(a, next, exit));
    }
}

fn uses(i: &Ins, f: &mut dyn FnMut(V)) {
    let mut o = |x: &O| {
        if let O::V(v) = x {
            f(*v)
        }
    };
    match i {
        Ins::Mov(_, a) | Ins::RemC(_, a, _) | Ins::SubSafe(_, a, _) => o(a),
        Ins::Bin(_, _, a, b) => {
            o(a);
            o(b);
        }
        Ins::ModStep(r, s, _) => {
            o(&O::V(*r));
            o(&O::V(*s));
        }
        Ins::Call(_, _, args) | Ins::Rt(_, _, _, args) => args.iter().for_each(o),
        Ins::LoadBuf(_, b, _) => o(&O::V(*b)),
        Ins::StoreBuf(b, v, _) => {
            o(&O::V(*b));
            o(&O::V(*v));
        }
    }
}
fn def(i: &Ins) -> Option<V> {
    match i {
        Ins::Mov(d, _) | Ins::SubSafe(d, _, _) | Ins::Bin(_, d, _, _) | Ins::RemC(d, _, _) | Ins::ModStep(d, _, _) | Ins::Call(d, _, _) | Ins::LoadBuf(d, _, _) | Ins::Rt(d, ..) => Some(*d),
        Ins::StoreBuf(..) => None,
    }
}
fn term_uses(t: &T, f: &mut dyn FnMut(V)) {
    let mut o = |x: &O| {
        if let O::V(v) = x {
            f(*v)
        }
    };
    match t {
        T::Br(_, a, b, _, _) | T::Divides(a, b, _, _) => {
            o(a);
            o(b);
        }
        T::Step(v, _, _) => o(&O::V(*v)),
        T::Ret(a) => o(a),
        _ => {}
    }
}
fn succ(t: &T) -> Vec<usize> {
    match t {
        T::Jmp(a) => vec![*a],
        T::Br(_, _, _, a, b) | T::Divides(_, _, a, b) | T::Step(_, a, b) => vec![*a, *b],
        _ => vec![],
    }
}

#[derive(Clone, Copy, PartialEq)]
enum L {
    R(u8),
    S(u32),
}

const CALLER_SAVED: [u8; 6] = [6, 7, 8, 9, 10, 11]; // rsi rdi r8-r11
const CALLEE_SAVED: [u8; 5] = [3, 12, 13, 14, 5]; // rbx r12 r13 r14 rbp
const ARGS: [u8; 6] = [7, 6, 2, 1, 8, 9];
const RAX: u8 = 0;
const RCX: u8 = 1;

fn uses_mut(i: &mut Ins, f: &mut dyn FnMut(&mut V)) {
    fn o(x: &mut O, f: &mut dyn FnMut(&mut V)) {
        if let O::V(v) = x {
            f(v)
        }
    }
    match i {
        Ins::Mov(_, a) | Ins::RemC(_, a, _) | Ins::SubSafe(_, a, _) => o(a, f),
        Ins::Bin(_, _, a, b) => {
            o(a, f);
            o(b, f);
        }
        Ins::ModStep(r, s, _) => {
            f(r);
            f(s);
        }
        Ins::Call(_, _, args) | Ins::Rt(_, _, _, args) => args.iter_mut().for_each(|a| o(a, f)),
        Ins::LoadBuf(_, b, _) => f(b),
        Ins::StoreBuf(b, v, _) => {
            f(b);
            f(v);
        }
    }
}
fn def_mut(i: &mut Ins) -> Option<&mut V> {
    match i {
        Ins::Mov(d, _) | Ins::SubSafe(d, _, _) | Ins::Bin(_, d, _, _) | Ins::RemC(d, _, _) | Ins::ModStep(d, _, _) | Ins::Call(d, _, _) | Ins::LoadBuf(d, _, _) | Ins::Rt(d, ..) => Some(d),
        Ins::StoreBuf(..) => None,
    }
}
fn term_uses_mut(t: &mut T, f: &mut dyn FnMut(&mut V)) {
    let mut o = |x: &mut O| {
        if let O::V(v) = x {
            f(v)
        }
    };
    match t {
        T::Br(_, a, b, _, _) | T::Divides(a, b, _, _) => {
            o(a);
            o(b);
        }
        T::Step(v, _, _) => f(v),
        T::Ret(a) => o(a),
        _ => {}
    }
}

fn root(p: &mut [usize], mut x: usize) -> usize {
    while p[x] != x {
        p[x] = p[p[x]];
        x = p[x];
    }
    x
}

/// Gives every independent live range of a variable its own name, as SSA construction followed
/// by merging each phi with its operands would. A variable reused for unrelated things no longer
/// has to live in one register throughout.
fn split_ranges(lo: &mut Lower) {
    let nv = lo.nv;
    // Definition sites. Ids 0..nv are "defined on entry" (parameters, or nothing at all).
    let mut var_of: Vec<V> = (0..nv).collect();
    let mut first_def = vec![0usize; lo.blocks.len()];
    for &b in &lo.layout {
        first_def[b] = var_of.len();
        for i in &lo.blocks[b].ins {
            if let Some(d) = def(i) {
                var_of.push(d);
            }
        }
        if let T::Step(v, _, _) = lo.blocks[b].end {
            var_of.push(v);
        }
    }
    let nd = var_of.len();
    let words = (nd + 63) / 64;
    let mut defs_of: Vec<Vec<usize>> = vec![vec![]; nv];
    for (d, v) in var_of.iter().enumerate() {
        defs_of[*v].push(d);
    }
    if words * lo.blocks.len() > 4_000_000 {
        return;
    }
    let mut ins: Vec<Vec<u64>> = vec![vec![0; words]; lo.blocks.len()];
    let entry = lo.layout[0];
    for v in 0..nv {
        ins[entry][v / 64] |= 1 << (v % 64);
    }
    let mut work: Vec<usize> = lo.layout.iter().rev().copied().collect();
    let mut queued = vec![false; lo.blocks.len()];
    work.iter().for_each(|b| queued[*b] = true);
    while let Some(b) = work.pop() {
        queued[b] = false;
        let mut out = ins[b].clone();
        let mut id = first_def[b];
        let kill = |out: &mut Vec<u64>, v: V, id: usize| {
            for d in &defs_of[v] {
                out[d / 64] &= !(1 << (d % 64));
            }
            out[id / 64] |= 1 << (id % 64);
        };
        for i in &lo.blocks[b].ins {
            if let Some(v) = def(i) {
                kill(&mut out, v, id);
                id += 1;
            }
        }
        if let T::Step(v, _, _) = lo.blocks[b].end {
            kill(&mut out, v, id);
        }
        for s in succ(&lo.blocks[b].end) {
            let mut changed = false;
            for (have, new) in ins[s].iter_mut().zip(&out) {
                changed |= *new & !*have != 0;
                *have |= *new;
            }
            if changed && !queued[s] {
                queued[s] = true;
                work.push(s);
            }
        }
    }
    // Every definition that reaches a use belongs to the same range as that use.
    let mut group: Vec<usize> = (0..nd).collect();
    let mut at_use: Vec<usize> = vec![];
    for &b in &lo.layout {
        let mut now = ins[b].clone();
        let mut id = first_def[b];
        let see = |group: &mut Vec<usize>, now: &Vec<u64>, v: V, at_use: &mut Vec<usize>| {
            let mut rep = None;
            for &d in &defs_of[v] {
                if now[d / 64] >> (d % 64) & 1 == 1 {
                    match rep {
                        None => rep = Some(d),
                        Some(r) => {
                            let (x, y) = (root(group, r), root(group, d));
                            group[x] = y;
                        }
                    }
                }
            }
            at_use.push(rep.unwrap_or(v));
        };
        for i in &mut lo.blocks[b].ins {
            let step = matches!(i, Ins::ModStep(..));
            let mut vs = vec![];
            uses_mut(i, &mut |v| vs.push(*v));
            let start = at_use.len();
            for v in vs {
                see(&mut group, &now, v, &mut at_use);
            }
            if let Some(v) = def(i) {
                if step {
                    // Reads and writes the same register.
                    let (x, y) = (root(&mut group, at_use[start]), root(&mut group, id));
                    group[x] = y;
                }
                for d in &defs_of[v] {
                    now[d / 64] &= !(1 << (d % 64));
                }
                now[id / 64] |= 1 << (id % 64);
                id += 1;
            }
        }
        let mut vs = vec![];
        term_uses_mut(&mut lo.blocks[b].end, &mut |v| vs.push(*v));
        let start = at_use.len();
        for v in vs {
            see(&mut group, &now, v, &mut at_use);
        }
        if let T::Step(..) = lo.blocks[b].end {
            let (x, y) = (root(&mut group, at_use[start]), root(&mut group, id));
            group[x] = y;
        }
    }
    let mut name: HashMap<usize, V> = HashMap::new();
    let mut next = 0;
    let mut of = |group: &mut Vec<usize>, d: usize| {
        let r = root(group, d);
        *name.entry(r).or_insert_with(|| {
            next += 1;
            next - 1
        })
    };
    let params: Vec<V> = lo.params.iter().map(|p| of(&mut group, *p)).collect();
    let mut u = 0;
    for &b in &lo.layout {
        let mut id = first_def[b];
        for i in &mut lo.blocks[b].ins {
            uses_mut(i, &mut |v| {
                *v = of(&mut group, at_use[u]);
                u += 1;
            });
            if let Some(d) = def_mut(i) {
                *d = of(&mut group, id);
                id += 1;
            }
        }
        term_uses_mut(&mut lo.blocks[b].end, &mut |v| {
            *v = of(&mut group, at_use[u]);
            u += 1;
        });
    }
    lo.params = params;
    lo.nv = next;
}

/// Chaitin-Briggs graph colouring with conservative move coalescing. Returns a location per value
/// and the number of stack slots used.
fn allocate(lo: &Lower) -> (Vec<L>, u32) {
    let (nb, nv) = (lo.blocks.len(), lo.nv);
    let words = (nv + 63) / 64;
    let set = |s: &mut [u64], v: V| s[v / 64] |= 1 << (v % 64);
    let unset = |s: &mut [u64], v: V| s[v / 64] &= !(1 << (v % 64));
    let each = |s: &[u64], f: &mut dyn FnMut(V)| {
        for (k, w) in s.iter().enumerate() {
            let mut w = *w;
            while w != 0 {
                f(k * 64 + w.trailing_zeros() as usize);
                w &= w - 1;
            }
        }
    };
    let mut live_in = vec![vec![0u64; words]; nb];
    let live_out = |b: usize, live_in: &Vec<Vec<u64>>| {
        let mut out = vec![0u64; words];
        for s in succ(&lo.blocks[b].end) {
            for (o, i) in out.iter_mut().zip(&live_in[s]) {
                *o |= *i;
            }
        }
        out
    };
    loop {
        let mut changed = false;
        for &b in lo.layout.iter().rev() {
            let mut live = live_out(b, &live_in);
            term_uses(&lo.blocks[b].end, &mut |v| set(&mut live, v));
            for i in lo.blocks[b].ins.iter().rev() {
                if let Some(d) = def(i) {
                    unset(&mut live, d);
                }
                uses(i, &mut |v| set(&mut live, v));
            }
            if live != live_in[b] {
                live_in[b] = live;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }

    // How much it costs to keep a value in memory: its uses, weighted by loop depth.
    let mut depth = vec![0u32; nb];
    let mut when = vec![usize::MAX; nb];
    for (k, b) in lo.layout.iter().enumerate() {
        when[*b] = k;
    }
    for (k, b) in lo.layout.iter().enumerate() {
        for t in succ(&lo.blocks[*b].end) {
            if when[t] <= k {
                for inside in &lo.layout[when[t]..=k] {
                    depth[*inside] = (depth[*inside] + 1).min(6);
                }
            }
        }
    }
    let mut weight = vec![0u64; nv];
    // Ordered, so the same program always compiles to the same bytes.
    let mut adj: Vec<std::collections::BTreeSet<V>> = vec![Default::default(); nv];
    let mut across = vec![false; nv];
    let mut moves: Vec<(V, V, u64)> = vec![];
    let link = |adj: &mut Vec<std::collections::BTreeSet<V>>, a: V, b: V| {
        if a != b {
            adj[a].insert(b);
            adj[b].insert(a);
        }
    };
    for &b in &lo.layout {
        let w = 8u64.pow(depth[b]);
        let mut live = live_out(b, &live_in);
        if let T::Step(v, _, _) = lo.blocks[b].end {
            weight[v] += w;
            each(&live, &mut |x| link(&mut adj, v, x));
        }
        term_uses(&lo.blocks[b].end, &mut |v| {
            weight[v] += w;
            set(&mut live, v)
        });
        for i in lo.blocks[b].ins.iter().rev() {
            if let Some(d) = def(i) {
                weight[d] += w;
                unset(&mut live, d);
                let same = match i {
                    Ins::Mov(_, O::V(s)) => {
                        moves.push((d, *s, w));
                        Some(*s)
                    }
                    _ => None,
                };
                each(&live, &mut |x| {
                    if Some(x) != same {
                        link(&mut adj, d, x)
                    }
                });
                if matches!(i, Ins::Call(..) | Ins::Rt(..)) {
                    each(&live, &mut |x| across[x] = true);
                }
            }
            uses(i, &mut |v| {
                weight[v] += w;
                set(&mut live, v)
            });
        }
    }
    for (k, a) in lo.params.iter().enumerate() {
        for b in &lo.params[k + 1..] {
            link(&mut adj, *a, *b);
        }
        each(&live_in[lo.layout[0]], &mut |x| link(&mut adj, *a, x));
    }

    let all: Vec<u8> = CALLER_SAVED.iter().chain(&CALLEE_SAVED).copied().collect();
    let k_of = |across: bool| if across { CALLEE_SAVED.len() } else { all.len() };
    // Coalesce copies where that provably cannot turn a colourable graph into one that spills.
    let mut alias: Vec<V> = (0..nv).collect();
    moves.sort_by_key(|m| std::cmp::Reverse(m.2));
    for (d, s, _) in &moves {
        let (a, b) = (root(&mut alias, *d), root(&mut alias, *s));
        if a == b || adj[a].contains(&b) {
            continue;
        }
        let k = k_of(across[a] || across[b]);
        let heavy = adj[a].union(&adj[b]).filter(|n| adj[**n].len() >= k_of(across[**n])).count();
        if heavy >= k {
            continue;
        }
        alias[b] = a;
        across[a] |= across[b];
        weight[a] += weight[b];
        for n in std::mem::take(&mut adj[b]) {
            adj[n].remove(&b);
            adj[n].insert(a);
            adj[a].insert(n);
        }
    }

    let nodes: Vec<V> = (0..nv).filter(|v| root(&mut alias, *v) == *v).collect();
    let mut deg: Vec<usize> = adj.iter().map(|a| a.len()).collect();
    let mut gone = vec![false; nv];
    let mut stack = vec![];
    let mut low: Vec<V> = nodes.iter().copied().filter(|v| deg[*v] < k_of(across[*v])).collect();
    let mut left = nodes.len();
    while left > 0 {
        let v = match low.pop() {
            Some(v) if gone[v] => continue,
            Some(v) => v,
            // Everything left is constrained: the cheapest per neighbour is the spill candidate.
            None => *nodes.iter().filter(|v| !gone[**v]).min_by_key(|v| weight[**v] * 64 / (deg[**v] as u64 + 1)).unwrap(),
        };
        gone[v] = true;
        left -= 1;
        stack.push(v);
        for n in &adj[v] {
            if !gone[*n] {
                deg[*n] -= 1;
                if deg[*n] + 1 == k_of(across[*n]) {
                    low.push(*n);
                }
            }
        }
    }
    let mut partner: Vec<Vec<V>> = vec![vec![]; nv];
    for (d, s, _) in &moves {
        let (a, b) = (root(&mut alias, *d), root(&mut alias, *s));
        if a != b {
            partner[a].push(b);
            partner[b].push(a);
        }
    }
    let mut color: Vec<Option<L>> = vec![None; nv];
    let mut slots = 0u32;
    while let Some(v) = stack.pop() {
        let pool: &[u8] = if across[v] { &CALLEE_SAVED } else { &all };
        let taken: Vec<L> = adj[v].iter().filter_map(|n| color[*n]).collect();
        let free = |l: L| !taken.contains(&l);
        let wanted = partner[v].iter().filter_map(|p| color[*p]).find(|l| matches!(l, L::R(r) if pool.contains(r)) && free(*l));
        color[v] = Some(match wanted.or_else(|| pool.iter().map(|r| L::R(*r)).find(|l| free(*l))) {
            Some(l) => l,
            None => {
                let s = (0..).map(L::S).find(|l| free(*l)).unwrap();
                if let L::S(n) = s {
                    slots = slots.max(n + 1);
                }
                s
            }
        });
    }
    let loc = (0..nv).map(|v| color[root(&mut alias, v)].unwrap_or(L::R(RAX))).collect();
    (loc, slots)
}

/// Common subexpression elimination and loop-invariant code motion. (Turning small ifs into
/// conditional moves was tried and measured slower, including on unpredictable branches.)
/// Runs after `split_ranges`. Moving or speculating an operation that can overflow is safe,
/// because a trap only sends the call to the exact version.
fn optimize(lo: &mut Lower, loop_head: Option<usize>) {
    let count_defs = |lo: &Lower| {
        let mut n = vec![0u32; lo.nv];
        for p in &lo.params {
            n[*p] += 1;
        }
        for &b in &lo.layout {
            for i in &lo.blocks[b].ins {
                if let Some(d) = def(i) {
                    n[d] += 1;
                }
            }
            if let T::Step(v, _, _) = lo.blocks[b].end {
                n[v] += 1;
            }
        }
        n
    };
    let defs = count_defs(lo);
    let mut when = vec![usize::MAX; lo.blocks.len()];
    for (k, b) in lo.layout.iter().enumerate() {
        when[*b] = k;
    }
    let mut preds: Vec<Vec<usize>> = vec![vec![]; lo.blocks.len()];
    for &b in &lo.layout {
        for s in succ(&lo.blocks[b].end) {
            preds[s].push(b);
        }
    }

    // Loop invariants move to the block that jumps into the loop.
    let mut loops = vec![];
    for (k, b) in lo.layout.iter().enumerate() {
        for t in succ(&lo.blocks[*b].end) {
            if when[t] <= k && Some(t) != loop_head {
                loops.push((when[t], k));
            }
        }
    }
    loops.sort_by_key(|l| l.1 - l.0);
    for (from, to) in loops {
        let body = lo.layout[from..=to].to_vec();
        let mut outside = vec![];
        for b in &body {
            outside.extend(preds[*b].iter().filter(|p| !body.contains(p)).copied());
        }
        let [pre] = outside[..] else { continue };
        if !matches!(lo.blocks[pre].end, T::Jmp(_)) {
            continue;
        }
        let mut inside: HashSet<V> = HashSet::new();
        for b in &body {
            inside.extend(lo.blocks[*b].ins.iter().filter_map(def));
            if let T::Step(v, _, _) = lo.blocks[*b].end {
                inside.insert(v);
            }
        }
        loop {
            let mut moved = vec![];
            for b in &body {
                lo.blocks[*b].ins.retain(|i| {
                    let pure = matches!(i, Ins::Bin(Op::Add | Op::Sub | Op::Mul, ..) | Ins::SubSafe(..) | Ins::RemC(..));
                    let Some(d) = def(i) else { return true };
                    let mut fixed = pure && defs[d] == 1;
                    uses(i, &mut |v| fixed &= !inside.contains(&v));
                    if fixed {
                        moved.push(match i {
                            Ins::Bin(op, d, a, b) => Ins::Bin(*op, *d, *a, *b),
                            Ins::SubSafe(d, a, k) => Ins::SubSafe(*d, *a, *k),
                            Ins::RemC(d, a, c) => Ins::RemC(*d, *a, *c),
                            _ => unreachable!(),
                        });
                    }
                    !fixed
                });
            }
            if moved.is_empty() {
                break;
            }
            for i in &moved {
                inside.remove(&def(i).unwrap());
            }
            lo.blocks[pre].ins.extend(moved);
        }
    }

    // Value numbering along chains of blocks that have a single way in.
    type Key = (u8, i128, i128, i64);
    let id = |o: &O| match o {
        O::V(v) if defs[*v] == 1 => Some(*v as i128),
        O::V(_) => None,
        O::I(n) => Some(*n as i128 + (1i128 << 80)),
    };
    let mut seen_at: HashMap<usize, HashMap<Key, V>> = HashMap::new();
    for &b in &lo.layout {
        let mut seen = match preds[b][..] {
            [p] if when[p] < when[b] => seen_at.get(&p).cloned().unwrap_or_default(),
            _ => HashMap::new(),
        };
        for i in &mut lo.blocks[b].ins {
            let key = match i {
                Ins::Bin(op, _, a, b) => id(a).zip(id(b)).map(|(a, b)| (*op as u8, a, b, 0)),
                Ins::SubSafe(_, a, k) => id(a).map(|a| (Op::Sub as u8, a, *k as i128 + (1i128 << 80), 0)),
                Ins::RemC(_, a, c) => id(a).map(|a| (9, a, 0, *c)),
                _ => None,
            };
            let (Some(key), Some(d)) = (key, def(i)) else { continue };
            if defs[d] != 1 {
                continue;
            }
            match seen.get(&key) {
                Some(prev) => *i = Ins::Mov(d, O::V(*prev)),
                None => {
                    seen.insert(key, d);
                }
            }
        }
        seen_at.insert(b, seen);
    }

}

struct Asm<'g, 'a> {
    g: &'g mut Gen<'a>,
    loc: Vec<L>,
    /// Bytes pushed since the frame was set up, so stack slots stay addressable.
    pushed: u32,
    traps: Vec<usize>,
    /// Code offsets of the outlined loops.
    chunks: Vec<usize>,
}

impl Asm<'_, '_> {
    fn b(&mut self, x: &[u8]) {
        self.g.b(x);
    }
    /// Jumps that cross or end on a 32-byte boundary fall out of the uop cache on many Intel CPUs
    /// (the JCC erratum), so pad until the instructions from `from` plus `extra` bytes fit.
    fn fit(&mut self, from: usize, extra: usize) {
        let len = self.g.code.len() - from + extra;
        let used = from % 32;
        if used + len >= 32 {
            let pad = 32 - used;
            // Few long no-ops, not many short ones: each one costs a slot in the pipeline.
            const NOPS: [&[u8]; 9] = [
                &[0x90], &[0x66, 0x90], &[0x0f, 0x1f, 0], &[0x0f, 0x1f, 0x40, 0], &[0x0f, 0x1f, 0x44, 0, 0],
                &[0x66, 0x0f, 0x1f, 0x44, 0, 0], &[0x0f, 0x1f, 0x80, 0, 0, 0, 0], &[0x0f, 0x1f, 0x84, 0, 0, 0, 0, 0],
                &[0x66, 0x0f, 0x1f, 0x84, 0, 0, 0, 0, 0],
            ];
            let mut fill = vec![];
            while fill.len() < pad {
                fill.extend_from_slice(NOPS[(pad - fill.len()).min(9) - 1]);
            }
            self.g.code.splice(from..from, fill);
        }
    }
    fn jcc(&mut self, cc: u8) -> usize {
        self.fit(self.g.code.len(), 6);
        self.g.jcc(cc)
    }
    fn jmp(&mut self) -> usize {
        self.fit(self.g.code.len(), 5);
        self.g.jmp()
    }
    /// `opcode reg, r/m` with a 64-bit operand size.
    fn rm(&mut self, opcode: &[u8], reg: u8, l: L) {
        match l {
            L::R(r) => {
                self.b(&[0x48 | (reg >> 3) << 2 | r >> 3]);
                self.b(opcode);
                self.b(&[0xc0 | (reg & 7) << 3 | (r & 7)]);
            }
            L::S(i) => {
                self.b(&[0x48 | (reg >> 3) << 2]);
                self.b(opcode);
                self.b(&[0x84 | (reg & 7) << 3, 0x24]);
                self.g.d32(8 * i + self.pushed);
            }
        }
    }
    fn load(&mut self, reg: u8, o: O) {
        match o {
            O::V(v) => {
                if self.loc[v] != L::R(reg) {
                    self.rm(&[0x8b], reg, self.loc[v]);
                }
            }
            O::I(n) => match i32::try_from(n) {
                Ok(n) => {
                    self.b(&[0x48 | reg >> 3, 0xc7, 0xc0 | (reg & 7)]);
                    self.g.d32(n as u32);
                }
                Err(_) => {
                    self.b(&[0x48 | reg >> 3, 0xb8 | (reg & 7)]);
                    self.b(&n.to_le_bytes());
                }
            },
        }
    }
    fn store(&mut self, v: V, reg: u8) {
        if self.loc[v] != L::R(reg) {
            self.rm(&[0x89], reg, self.loc[v]);
        }
    }
    fn trap_if(&mut self, cc: u8) {
        let at = self.jcc(cc);
        self.traps.push(at);
    }
    /// add (0), sub (5) or cmp (7) of an operand onto `reg`.
    fn alu(&mut self, digit: u8, reg: u8, o: O) {
        let opcode = match digit {
            0 => 0x03,
            5 => 0x2b,
            _ => 0x3b,
        };
        match o {
            O::V(v) => self.rm(&[opcode], reg, self.loc[v]),
            O::I(n) => match i32::try_from(n) {
                Ok(n) => {
                    self.b(&[0x48 | reg >> 3, 0x81, 0xc0 | digit << 3 | (reg & 7)]);
                    self.g.d32(n as u32);
                }
                Err(_) => {
                    let tmp = if reg == RCX { 2 } else { RCX };
                    self.load(tmp, o);
                    self.rm(&[opcode], reg, L::R(tmp));
                }
            },
        }
    }

    fn ins(&mut self, i: &Ins) {
        match i {
            Ins::Mov(d, a) => match (self.loc[*d], *a) {
                (L::R(r), _) => self.load(r, *a),
                (_, O::V(s)) if matches!(self.loc[s], L::R(_)) => {
                    let L::R(r) = self.loc[s] else { unreachable!() };
                    self.store(*d, r);
                }
                _ => {
                    self.load(RAX, *a);
                    self.store(*d, RAX);
                }
            },
            Ins::SubSafe(d, a, k) => {
                let reg = match self.loc[*d] {
                    L::R(r) => r,
                    L::S(_) => RAX,
                };
                self.load(reg, *a);
                self.alu(5, reg, O::I(*k));
                self.store(*d, reg);
            }
            Ins::Bin(op @ (Op::Add | Op::Sub), d, a, b) => {
                let digit = if *op == Op::Add { 0 } else { 5 };
                let in_place = matches!((self.loc[*d], a), (L::R(r), O::V(x)) if self.loc[*x] == L::R(r));
                let reg = match self.loc[*d] {
                    L::R(r) if in_place => r,
                    L::R(r) if !matches!(b, O::V(x) if self.loc[*x] == L::R(r)) => r,
                    _ => RAX,
                };
                self.load(reg, *a);
                self.alu(digit, reg, *b);
                self.trap_if(0x80);
                self.store(*d, reg);
            }
            Ins::Bin(Op::Mul, d, a, b) => {
                self.load(RAX, *a);
                self.b(&[0x48, 0xd1, 0xf8]); // sar rax, 1
                match *b {
                    O::V(v) => self.rm(&[0x0f, 0xaf], RAX, self.loc[v]),
                    O::I(_) => {
                        self.load(RCX, *b);
                        self.rm(&[0x0f, 0xaf], RAX, L::R(RCX));
                    }
                }
                self.trap_if(0x80);
                self.store(*d, RAX);
            }
            Ins::Bin(Op::Rem, d, a, b) => {
                self.load(RAX, *a);
                self.load(RCX, *b);
                self.b(&[0x48, 0x85, 0xc9]); // test rcx, rcx
                self.trap_if(0x84);
                self.b(&[0x48, 0x89, 0xc2, 0x48, 0x09, 0xca, 0x48, 0xc1, 0xea, 32]);
                let wide = self.jcc(0x85);
                self.b(&[0x31, 0xd2, 0xf7, 0xf1, 0x89, 0xd0]); // xor edx, edx ; div ecx ; mov eax, edx
                let done = self.jmp();
                self.g.land(wide);
                self.b(&[0x48, 0x99, 0x48, 0xf7, 0xf9, 0x48, 0x89, 0xd0]); // cqo ; idiv rcx ; mov rax, rdx
                self.g.land(done);
                self.store(*d, RAX);
            }
            Ins::RemC(d, a, c) => {
                let (m, shift) = native::magic(c << 1);
                self.load(RCX, *a);
                self.load(RAX, O::I(m));
                self.b(&[0x48, 0xf7, 0xe9]); // imul rcx
                if m < 0 {
                    self.b(&[0x48, 0x01, 0xca]);
                }
                if shift > 0 {
                    self.b(&[0x48, 0xc1, 0xfa, shift]);
                }
                self.b(&[0x48, 0x89, 0xc8, 0x48, 0xc1, 0xe8, 63, 0x48, 0x01, 0xc2]);
                self.load(RAX, O::I(c << 1));
                self.b(&[0x48, 0x0f, 0xaf, 0xd0, 0x48, 0x89, 0xc8, 0x48, 0x29, 0xd0]);
                self.store(*d, RAX);
            }
            Ins::ModStep(r, step, c) => {
                let reg = match self.loc[*r] {
                    L::R(x) => x,
                    L::S(_) => RAX,
                };
                self.load(reg, O::V(*r));
                self.alu(0, reg, O::V(*step));
                self.rm(&[0x8b], RCX, L::R(reg)); // mov rcx, reg
                self.alu(5, RCX, O::I(c << 1));
                self.rm(&[0x0f, 0x49], reg, L::R(RCX)); // cmovns reg, rcx
                self.store(*r, reg);
            }
            Ins::Rt(d, op, chunk, args) => {
                let mut n = args.len() as u32;
                if let Some(id) = chunk {
                    self.b(&[0x48, 0x8d, 0x05]); // lea rax, [rip + chunk]
                    let rel = self.chunks[*id] as i64 - (self.g.code.len() as i64 + 4);
                    self.g.d32(rel as u32);
                    self.b(&[0x50]);
                    self.pushed += 8;
                    n += 1;
                }
                for a in args {
                    self.load(RAX, *a);
                    self.b(&[0x48, 0xff, 0xc0, 0x50]); // inc rax (tag) ; push rax
                    self.pushed += 8;
                }
                self.b(&[0x4c, 0x89, 0xff, 0xbe]); // mov rdi, r15 ; mov esi, op
                self.g.d32(*op);
                self.b(&[0x48, 0x89, 0xe2, 0xb9]); // mov rdx, rsp ; mov ecx, n
                self.g.d32(n);
                // Align the stack for the call and come back to where it was.
                self.b(&[0x48, 0x89, 0xe0, 0x48, 0x83, 0xe4, 0xf0, 0x50, 0x50, 0x41, 0xff, 0x17, 0x5c]);
                self.b(&[0x48, 0x81, 0xc4]);
                self.g.d32(8 * n);
                self.pushed -= 8 * n;
                self.store(*d, RAX);
            }
            Ins::LoadBuf(d, buf, k) => {
                self.load(RCX, O::V(*buf));
                self.b(&[0x48, 0x8b, 0x81]); // mov rax, [rcx + disp32]
                self.g.d32(8 * *k as u32);
                self.b(&[0x48, 0xff, 0xc8]); // dec rax
                self.store(*d, RAX);
            }
            Ins::StoreBuf(buf, v, k) => {
                self.load(RAX, O::V(*v));
                self.b(&[0xa8, 0x01]); // test al, 1
                let skip = self.jcc(0x85);
                self.b(&[0x48, 0xff, 0xc0]); // inc rax
                self.load(RCX, O::V(*buf));
                self.b(&[0x48, 0x89, 0x81]); // mov [rcx + disp32], rax
                self.g.d32(8 * *k as u32);
                self.g.land(skip);
            }
            Ins::Call(d, name, args) => {
                for a in args {
                    self.load(RAX, *a);
                    self.b(&[0x50]);
                    self.pushed += 8;
                }
                for i in (0..args.len()).rev() {
                    let r = ARGS[i];
                    if r > 7 {
                        self.b(&[0x41]);
                    }
                    self.b(&[0x58 + (r & 7)]);
                    self.pushed -= 8;
                }
                self.b(&[0xe8]);
                self.g.calls.push((self.g.code.len(), format!("fast/{name}")));
                self.g.d32(0);
                self.store(*d, RAX);
            }
        }
    }
}

/// What a loop needs for it to run as integer code.
#[derive(Default)]
pub(super) struct Region {
    /// Every variable the loop touches, in buffer order.
    vars: Vec<String>,
    /// Variables that may be read before the loop assigns them: these must hold ints on entry.
    inputs: HashSet<String>,
    assigned: HashSet<String>,
}

struct Scan<'a> {
    p: &'a Program,
    ints: &'a HashSet<String>,
    r: Region,
}

impl Scan<'_> {
    fn note(&mut self, v: &str) {
        if !self.r.vars.iter().any(|x| x == v) {
            self.r.vars.push(v.to_string());
        }
    }
    /// None: not integer code. `set` holds the variables definitely assigned so far.
    fn block(&mut self, body: &[S], set: &mut HashSet<String>, loops: usize) -> Option<()> {
        body.iter().try_for_each(|s| self.stmt(s, set, loops))
    }
    fn stmt(&mut self, s: &S, set: &mut HashSet<String>, loops: usize) -> Option<()> {
        match &s.k {
            K::Assign { name, global: false, value, stc: None, cst: None } => {
                self.expr(value, set)?;
                self.note(name);
                self.r.assigned.insert(name.clone());
                set.insert(name.clone());
            }
            K::Expr(e @ E::Call(..)) => self.expr(e, set)?,
            K::Break | K::Continue if loops > 0 => {}
            K::Block(b) => self.block(b, set, loops)?,
            K::If(arms, other) => {
                let mut after: Option<HashSet<String>> = None;
                let empty = vec![];
                let bodies = arms.iter().map(|(c, b)| (Some(c), b)).chain([(None, if other.is_empty() { &empty } else { other })]);
                for (c, b) in bodies {
                    if let Some(c) = c {
                        self.cond(c, set)?;
                    }
                    let mut inner = set.clone();
                    self.block(b, &mut inner, loops)?;
                    after = Some(match after {
                        Some(a) => a.intersection(&inner).cloned().collect(),
                        None => inner,
                    });
                }
                *set = after.unwrap();
            }
            K::While(c, b) => {
                self.cond(c, set)?;
                self.block(b, &mut set.clone(), loops + 1)?;
            }
            K::For(v, from, Some(to), b) => {
                self.expr(from, set)?;
                self.expr(to, set)?;
                self.note(v);
                self.r.assigned.insert(v.clone());
                let mut inner = set.clone();
                inner.insert(v.clone());
                self.block(b, &mut inner, loops + 1)?;
            }
            _ => return None,
        }
        Some(())
    }
    fn cond(&mut self, e: &E, set: &HashSet<String>) -> Option<()> {
        match e {
            E::Bool(_) => Some(()),
            E::Not(x) => self.cond(x, set),
            E::Bin("and" | "or", l, r) => {
                self.cond(l, set)?;
                self.cond(r, set)
            }
            E::Bin("==" | "!=" | "<" | "<=" | ">" | ">=", l, r) => {
                self.expr(l, set)?;
                self.expr(r, set)
            }
            _ => self.expr(e, set),
        }
    }
    fn expr(&mut self, e: &E, set: &HashSet<String>) -> Option<()> {
        match e {
            E::Int(n) if (-(1 << 62)..1 << 62).contains(n) => Some(()),
            E::Var(v, _) => {
                self.note(v);
                if !set.contains(v) {
                    self.r.inputs.insert(v.clone());
                }
                Some(())
            }
            E::Neg(x) => self.expr(x, set),
            E::Bin("+" | "-" | "*" | "%", l, r) => {
                self.expr(l, set)?;
                self.expr(r, set)
            }
            E::Call(n, args, _) if self.ints.contains(n) => {
                if self.p.funcs.iter().find(|f| f.name == *n)?.params.len() != args.len() {
                    return None;
                }
                args.iter().try_for_each(|a| self.expr(a, set))
            }
            _ => None,
        }
    }
}

impl Gen<'_> {
    /// If `s` is a loop made only of integer code, emits a guarded call to an optimized version of it.
    /// The caller emits the ordinary loop right after; the returned jump skips over that.
    pub(super) fn loop_region(&mut self, s: &S) -> Option<usize> {
        if !matches!(s.k, K::While(..) | K::For(_, _, Some(_), _)) {
            return None;
        }
        let mut scan = Scan { p: self.p, ints: &self.ints, r: Region::default() };
        scan.stmt(s, &mut HashSet::new(), 0)?;
        let r = scan.r;
        let slots: Vec<Slot> = r.vars.iter().map(|v| self.var(v)).collect::<Option<_>>()?;
        if r.assigned.iter().any(|v| self.flagged.contains(v)) || r.vars.len() > 64 {
            return None;
        }
        let n = r.vars.len();
        let mut generic = vec![];
        for (name, slot) in r.vars.iter().zip(&slots) {
            if r.inputs.contains(name) {
                self.load(*slot);
                self.b(&[0xa8, 0x01]); // test al, 1
                generic.push(self.jcc(0x84));
            }
        }
        for slot in slots.iter().rev() {
            self.load(*slot);
            self.push();
        }
        let restore: &[u8] = &[0x41, 0x8f, 0x47, 0x20, 0x41, 0x5e, 0x41, 0x5d, 0x41, 0x5c, 0x5b, 0x5d];
        self.b(&[0x48, 0x89, 0xe2]); // mov rdx, rsp
        self.b(&[0x55, 0x53, 0x41, 0x54, 0x41, 0x55, 0x41, 0x56]); // push rbp, rbx, r12, r13, r14
        self.b(&[0x41, 0xff, 0x77, 0x20, 0x52]); // push [r15+32] ; push rdx
        self.b(&[0x48, 0x8d, 0x05]); // lea rax, [rip + bail]
        let bail = self.code.len();
        self.d32(0);
        self.b(&[0x50, 0x49, 0x89, 0x67, 0x20]); // push rax ; mov [r15+32], rsp
        self.b(&[0x48, 0x89, 0xd7, 0xe8]); // mov rdi, rdx ; call
        let call = self.code.len();
        self.d32(0);
        self.b(&[0x48, 0x83, 0xc4, 0x10]); // add rsp, 16
        self.b(restore);
        for (k, (name, slot)) in r.vars.iter().zip(&slots).enumerate() {
            if r.assigned.contains(name) {
                self.b(&[0x48, 0x8b, 0x84, 0x24]); // mov rax, [rsp + disp32]
                self.d32(8 * k as u32);
                self.store(*slot);
            }
        }
        self.drop_stack(n);
        let done = self.jmp();
        self.land(bail);
        self.b(&[0x5a]); // pop rdx
        self.b(restore);
        self.drop_stack(n);
        let to_generic = self.jmp();
        self.land(call);
        self.region_body(s, &r);
        self.land(to_generic);
        for at in generic {
            self.land(at);
        }
        Some(done)
    }

    fn region_body(&mut self, s: &S, r: &Region) {
        let dummy = Func { name: String::new(), params: vec![], body: vec![], line: 0 };
        let ints = self.ints.clone();
        let mut lo = Lower::new(self.p, &dummy, &ints);
        let buf = lo.v();
        lo.params = vec![buf];
        let entry = lo.block();
        lo.place(entry);
        for (k, name) in r.vars.iter().enumerate() {
            let v = lo.v();
            lo.fr.vars.insert(name.clone(), v);
            lo.emit(if r.inputs.contains(name) { Ins::LoadBuf(v, buf, k) } else { Ins::Mov(v, O::I(1)) });
        }
        lo.stmt(s);
        for (k, name) in r.vars.iter().enumerate() {
            if r.assigned.contains(name) {
                let v = lo.fr.vars[name];
                lo.emit(Ins::StoreBuf(buf, v, k));
            }
        }
        lo.end(T::Ret(O::I(0)));
        self.emit_ir(lo);
    }
}

impl Gen<'_> {
    /// Emits the optimized version of an integer function.
    pub(super) fn fast_function(&mut self, f: &Func) {
        let ints = self.ints.clone();
        let mut lo = Lower::new(self.p, f, &ints);
        let unfolded = unfold(f);
        let body = unfolded.as_ref().unwrap_or(&f.body);
        let (mut names, mut globs) = (f.params.clone(), vec![]);
        collect(body, &mut names, &mut globs);
        for n in names {
            if !lo.fr.vars.contains_key(&n) {
                let v = lo.v();
                lo.fr.vars.insert(n, v);
            }
        }
        lo.params = f.params.iter().map(|p| lo.fr.vars[p]).collect();
        let entry = lo.block();
        lo.place(entry);
        let mut recursive = false;
        walk(&f.body, &mut |e| recursive |= matches!(e, E::Call(n, _, _) if *n == f.name));
        if recursive {
            let acc = lo.v();
            let head = lo.block();
            lo.emit(Ins::Mov(acc, O::I(0)));
            lo.fuel = lo.v();
            let fuel = lo.fuel;
            lo.emit(Ins::Mov(fuel, O::I(2 << 21)));
            lo.end(T::Jmp(head));
            lo.place(head);
            lo.acc = Some((acc, head));
        }
        lo.body(body);
        self.emit_ir(lo);
    }

    fn emit_ir(&mut self, mut lo: Lower) {
        let mut chunks = vec![];
        if !lo.chunks.is_empty() {
            let over = self.jmp();
            for c in std::mem::take(&mut lo.chunks) {
                chunks.push(self.code.len());
                self.emit_ir(c);
            }
            self.land(over);
        }
        // Anything still open is unreachable.
        for b in &mut lo.blocks {
            if matches!(b.end, T::Open) {
                b.end = T::Ret(O::I(0));
            }
        }

        // Copies into values nobody reads.
        let mut read = vec![false; lo.nv];
        for b in &lo.blocks {
            b.ins.iter().for_each(|i| uses(i, &mut |v| read[v] = true));
            term_uses(&b.end, &mut |v| read[v] = true);
        }
        let params = lo.params.clone();
        for b in &mut lo.blocks {
            b.ins.retain(|i| !matches!(i, Ins::Mov(d, _) if !read[*d] && !params.contains(d)));
        }
        // The accumulator loop is not treated as a loop by the passes below.
        let head = lo.acc.map(|a| a.1);
        split_ranges(&mut lo);
        optimize(&mut lo, head);
        let (loc, slots) = allocate(&lo);
        let mut saved: Vec<u8> = vec![];
        for l in &loc {
            if let L::R(r) = l {
                if CALLEE_SAVED.contains(r) && !saved.contains(r) {
                    saved.push(*r);
                }
            }
        }
        let mut a = Asm { g: self, loc, pushed: 0, traps: vec![], chunks };
        let reg_op = |a: &mut Asm, base: u8, r: u8| {
            if r > 7 {
                a.b(&[0x41]);
            }
            a.b(&[base + (r & 7)]);
        };
        for r in &saved {
            reg_op(&mut a, 0x50, *r);
        }
        if slots > 0 {
            a.b(&[0x48, 0x81, 0xec]);
            a.g.d32(8 * slots);
        }
        a.b(&[0x49, 0x3b, 0x67, 0x18]); // cmp rsp, [r15+24]
        a.trap_if(0x86);
        // Move the arguments into their allocated homes, all at once.
        let n = lo.params.len();
        for r in &ARGS[..n] {
            reg_op(&mut a, 0x50, *r);
            a.pushed += 8;
        }
        for p in lo.params.iter().rev() {
            a.b(&[0x58]); // pop rax
            a.pushed -= 8;
            a.store(*p, RAX);
        }
        let mut at = vec![usize::MAX; lo.blocks.len()];
        let mut jumps: Vec<(usize, usize)> = vec![];
        for (k, &b) in lo.layout.iter().enumerate() {
            let next = lo.layout.get(k + 1).copied();
            at[b] = a.g.code.len();
            for i in &lo.blocks[b].ins {
                a.ins(i);
            }
            let goto = |a: &mut Asm, jumps: &mut Vec<(usize, usize)>, to: usize| {
                if Some(to) != next {
                    jumps.push((a.jmp(), to));
                }
            };
            match &lo.blocks[b].end {
                T::Open => unreachable!(),
                T::Bail => a.b(&[0x49, 0x8b, 0x67, 0x20, 0xc3]),
                T::Jmp(to) => goto(&mut a, &mut jumps, *to),
                T::Br(cc, x, y, yes, no) => {
                    let left = match x {
                        O::V(v) => match a.loc[*v] {
                            L::R(r) => r,
                            L::S(_) => {
                                a.load(RAX, *x);
                                RAX
                            }
                        },
                        O::I(_) => {
                            a.load(RAX, *x);
                            RAX
                        }
                    };
                    // A compare and its jump fuse into one uop, so they are aligned as a unit.
                    let start = a.g.code.len();
                    a.alu(7, left, *y);
                    a.fit(start, 6);
                    if Some(*yes) == next {
                        jumps.push((a.g.jcc(cc ^ 1), *no));
                    } else {
                        jumps.push((a.g.jcc(*cc), *yes));
                        goto(&mut a, &mut jumps, *no);
                    }
                }
                T::Divides(x, y, yes, no) => {
                    a.load(RAX, *x);
                    a.load(RCX, *y);
                    a.b(&[0x48, 0x89, 0xc2, 0x48, 0x09, 0xca, 0x48, 0xc1, 0xea, 53]); // both in 0..2^53?
                    let wide = a.jcc(0x85);
                    a.b(&[0x48, 0x85, 0xc9]); // test rcx, rcx
                    a.trap_if(0x84);
                    // Below 2^53 doubles hold these exactly, and divsd has far better throughput than div.
                    a.b(&[0x66, 0x0f, 0xef, 0xc0, 0xf2, 0x48, 0x0f, 0x2a, 0xc0]); // xmm0 = rax
                    a.b(&[0x66, 0x0f, 0xef, 0xc9, 0xf2, 0x48, 0x0f, 0x2a, 0xc9]); // xmm1 = rcx
                    // With both below 2^53, the rounded quotient is a whole number exactly when b divides a.
                    a.b(&[0xf2, 0x0f, 0x5e, 0xc1]); // xmm0 /= xmm1
                    a.b(&[0xf2, 0x48, 0x0f, 0x2c, 0xd0]); // rdx = trunc(xmm0)
                    a.b(&[0x66, 0x0f, 0xef, 0xd2, 0xf2, 0x48, 0x0f, 0x2a, 0xd2]); // xmm2 = rdx
                    a.b(&[0x66, 0x0f, 0x2e, 0xd0]); // compare xmm2 with xmm0
                    if Some(*yes) == next {
                        jumps.push((a.jcc(0x85), *no));
                        jumps.push((a.jmp(), *yes));
                    } else {
                        jumps.push((a.jcc(0x84), *yes));
                        jumps.push((a.jmp(), *no));
                    }
                    a.g.land(wide);
                    a.b(&[0x48, 0x85, 0xc9]);
                    a.trap_if(0x84);
                    a.b(&[0x48, 0x99, 0x48, 0xf7, 0xf9, 0x48, 0x85, 0xd2]); // cqo ; idiv rcx ; test rdx, rdx
                    jumps.push((a.jcc(0x84), *yes));
                    goto(&mut a, &mut jumps, *no);
                }
                T::Step(v, to, exit) => {
                    let reg = match a.loc[*v] {
                        L::R(r) => r,
                        L::S(_) => RAX,
                    };
                    a.load(reg, O::V(*v));
                    a.alu(0, reg, O::I(2));
                    jumps.push((a.jcc(0x80), *exit));
                    a.store(*v, reg);
                    goto(&mut a, &mut jumps, *to);
                }
                T::Ret(x) => {
                    a.load(RAX, *x);
                    if slots > 0 {
                        a.b(&[0x48, 0x81, 0xc4]);
                        a.g.d32(8 * slots);
                    }
                    for r in saved.iter().rev() {
                        reg_op(&mut a, 0x58, *r);
                    }
                    a.b(&[0xc3]);
                }
            }
        }
        for (from, to) in jumps {
            let rel = (at[to] as i64 - (from as i64 + 4)) as i32;
            a.g.code[from..from + 4].copy_from_slice(&rel.to_le_bytes());
        }
        for t in std::mem::take(&mut a.traps) {
            a.g.land(t);
        }
        a.b(&[0x49, 0x8b, 0x67, 0x20, 0xc3]); // mov rsp, [r15+32] ; ret, into the entry's bail-out path
    }
}
