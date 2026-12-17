use crate::lexer::{Tok, T};
use std::collections::HashSet;

#[derive(Debug, Clone)]
pub enum E {
    Int(i64),
    Dec(String),
    Str(String),
    Bool(bool),
    None,
    Var(String, usize),
    Call(String, Vec<E>, usize),
    Variant(String, String, Vec<E>, usize),
    List(Vec<E>),
    Map(Vec<(String, E)>),
    Index(Box<E>, Box<E>),
    Field(Box<E>, String),
    Bin(&'static str, Box<E>, Box<E>),
    Not(Box<E>),
    Neg(Box<E>),
}

#[derive(Debug)]
pub struct Arm {
    pub pat: String,
    pub binds: Vec<String>,
    pub body: Vec<S>,
    pub line: usize,
}

#[derive(Debug)]
pub enum K {
    Expr(E),
    Assign { name: String, global: bool, value: E, stc: Option<bool>, cst: Option<bool> },
    Set(E, E),
    If(Vec<(E, Vec<S>)>, Vec<S>),
    While(E, Vec<S>),
    For(String, E, Option<E>, Vec<S>),
    Match(E, Vec<Arm>),
    Block(Vec<S>),
    Break,
    Continue,
    Return(Option<E>),
}

#[derive(Debug)]
pub struct S {
    pub k: K,
    pub line: usize,
}

pub struct Func {
    pub name: String,
    pub params: Vec<String>,
    pub body: Vec<S>,
    pub line: usize,
}

pub struct Record {
    pub name: String,
    pub fields: Vec<(String, E)>,
}

pub struct Enum {
    pub name: String,
    pub variants: Vec<(String, Vec<String>)>,
}

#[derive(Default)]
pub struct Program {
    pub uses: Vec<String>,
    pub funcs: Vec<Func>,
    pub structs: Vec<Record>,
    pub enums: Vec<Enum>,
    pub main: Vec<S>,
}

type R<X> = Result<X, (usize, String)>;

pub struct Parser {
    t: Vec<Tok>,
    i: usize,
    arms: HashSet<String>,
    enums: HashSet<String>,
}

pub fn parse(t: Vec<Tok>) -> R<Program> {
    // Collect enum and variant names first: match arms are recognised by name.
    let mut arms: HashSet<String> = ["ok", "fail", "some", "none"].map(String::from).into();
    let mut enums = HashSet::new();
    let mut i = 0;
    while i < t.len() {
        if t[i].t == T::Call("enum".into()) {
            if let T::Word(n) = &t[i + 1].t {
                enums.insert(n.clone());
            }
            i += 2;
            loop {
                while matches!(t[i].t, T::Newline | T::Op(";")) {
                    i += 1;
                }
                match &t[i].t {
                    T::Call(n) if n == "end" => break,
                    T::Call(n) | T::Word(n) => {
                        arms.insert(n.clone());
                    }
                    _ => break,
                }
                while !matches!(t[i].t, T::Newline | T::Op(";") | T::Eof) {
                    i += 1;
                }
                if t[i].t != T::Op(";") {
                    break;
                }
            }
        } else {
            i += 1;
        }
    }
    Parser { t, i: 0, arms, enums }.program()
}

const FLAGS: [&str; 4] = ["dyn", "stc", "var", "cst"];

impl Parser {
    fn peek(&self) -> &T {
        &self.t[self.i].t
    }
    fn line(&self) -> usize {
        self.t[self.i].line
    }
    fn next(&mut self) -> T {
        let t = self.t[self.i].t.clone();
        if t != T::Eof {
            self.i += 1;
        }
        t
    }
    fn eat(&mut self, op: &'static str) -> bool {
        if *self.peek() == T::Op(op) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn newlines(&mut self) {
        while *self.peek() == T::Newline {
            self.i += 1;
        }
    }
    fn err<X>(&self, m: impl Into<String>) -> R<X> {
        Err((self.line(), m.into()))
    }
    fn is_call(&self, name: &str) -> bool {
        matches!(self.peek(), T::Call(n) | T::Nest(n) if n == name)
    }
    fn is_word(&self, name: &str) -> bool {
        matches!(self.peek(), T::Word(n) if n == name)
    }
    fn word(&mut self, what: &str) -> R<String> {
        match self.peek().clone() {
            T::Word(w) => {
                self.i += 1;
                Ok(w)
            }
            _ => self.err(format!("expected {what}")),
        }
    }
    fn at_arm(&self, in_match: bool) -> bool {
        in_match && matches!(self.peek(), T::Call(n) | T::Word(n) if self.arms.contains(n))
    }

    fn program(&mut self) -> R<Program> {
        let mut p = Program::default();
        loop {
            while matches!(self.peek(), T::Newline | T::Op(";")) {
                self.i += 1;
            }
            let line = self.line();
            match self.peek().clone() {
                T::Eof => return Ok(p),
                T::Call(n) if n == "end" => self.i += 1,
                T::Call(n) if n == "use" => {
                    self.i += 1;
                    if let T::Str(s) = self.next() {
                        p.uses.push(s);
                    }
                }
                T::Call(n) if n == "define" => {
                    self.i += 1;
                    let (name, params) = match self.next() {
                        T::Word(w) => (w, vec![]),
                        _ => return self.err("expected a function name after define:"),
                    };
                    let mut params: Vec<String> = params;
                    while self.eat(",") {
                        self.newlines();
                        params.push(self.word("a parameter name")?);
                    }
                    self.header_end()?;
                    let (body, _) = self.body(false)?;
                    p.funcs.push(Func { name, params, body, line });
                }
                T::Call(n) if n == "struct" => {
                    self.i += 1;
                    let name = self.word("a struct name")?;
                    self.header_end()?;
                    let (body, _) = self.body(false)?;
                    let mut fields = vec![];
                    for s in body {
                        match s.k {
                            K::Assign { name, value, .. } => fields.push((name, value)),
                            _ => return Err((s.line, "a struct can only contain fields like name= value".into())),
                        }
                    }
                    p.structs.push(Record { name, fields });
                }
                T::Call(n) if n == "enum" => {
                    self.i += 1;
                    let name = self.word("an enum name")?;
                    self.header_end()?;
                    let mut variants = vec![];
                    loop {
                        self.newlines();
                        match self.next() {
                            T::Call(c) if c == "end" => break,
                            T::Word(v) => variants.push((v, vec![])),
                            T::Call(v) => {
                                let mut f = vec![self.word("a field name")?];
                                while self.eat(",") {
                                    f.push(self.word("a field name")?);
                                }
                                variants.push((v, f));
                            }
                            _ => return self.err("expected a variant name"),
                        }
                        if !self.eat(";") {
                            self.newlines();
                            if self.is_call("end") {
                                self.i += 1;
                            }
                            break;
                        }
                    }
                    p.enums.push(Enum { name, variants });
                }
                _ => {
                    let (s, block) = self.stmt()?;
                    p.main.push(s);
                    if block.is_none() && !matches!(self.peek(), T::Newline | T::Op(";") | T::Eof | T::Call(_) | T::Nest(_)) {
                        return self.err("unexpected text after this statement");
                    }
                }
            }
        }
    }

    fn header_end(&mut self) -> R<()> {
        if !self.eat(";") && *self.peek() != T::Newline {
            return self.err("expected ; or a new line after this header");
        }
        Ok(())
    }

    /// Parses a block body. The flag says whether it was closed by `end:`.
    fn body(&mut self, in_match: bool) -> R<(Vec<S>, bool)> {
        self.newlines();
        if self.is_call("run") {
            self.i += 1;
            self.newlines();
        }
        let mut out = vec![];
        loop {
            if self.is_call("end") {
                self.i += 1;
                return Ok((out, true));
            }
            if *self.peek() == T::Eof || self.is_call("elif") || self.is_word("else") || self.at_arm(in_match) {
                return Ok((out, false));
            }
            let (s, closed) = self.stmt()?;
            out.push(s);
            match closed {
                // A nested block closed by end: leaves the outer block open.
                Some(true) => {
                    self.eat(";");
                    self.newlines();
                }
                // A nested block that closed itself closes the outer block with it.
                Some(false) => return Ok((out, false)),
                None => {
                    if self.eat(";") {
                        self.newlines();
                    } else if *self.peek() == T::Newline {
                        self.newlines();
                        if self.is_call("end") {
                            self.i += 1;
                            return Ok((out, true));
                        }
                        return Ok((out, false));
                    } else if *self.peek() != T::Eof && !self.is_call("end") {
                        return self.err("expected ; or a new line between statements");
                    }
                }
            }
        }
    }

    /// Returns the statement and, for block statements, whether `end:` closed it.
    fn stmt(&mut self) -> R<(S, Option<bool>)> {
        let line = self.line();
        let done = |k| Ok((S { k, line }, None));
        match self.peek().clone() {
            T::Call(n) | T::Nest(n) if n == "if" => {
                self.i += 1;
                let mut arms = vec![];
                let mut other = vec![];
                let c = self.expr()?;
                self.header_end()?;
                let (b, mut closed) = self.body(false)?;
                arms.push((c, b));
                while !closed {
                    if self.is_call("elif") {
                        self.i += 1;
                        let c = self.expr()?;
                        self.header_end()?;
                        let (b, e) = self.body(false)?;
                        arms.push((c, b));
                        closed = e;
                    } else if self.is_word("else") {
                        self.i += 1;
                        self.eat(";");
                        (other, closed) = self.body(false)?;
                        break;
                    } else {
                        break;
                    }
                }
                Ok((S { k: K::If(arms, other), line }, Some(closed)))
            }
            T::Call(n) | T::Nest(n) if n == "while" => {
                self.i += 1;
                let c = self.expr()?;
                self.header_end()?;
                let (b, closed) = self.body(false)?;
                Ok((S { k: K::While(c, b), line }, Some(closed)))
            }
            T::Call(n) | T::Nest(n) if n == "for" => {
                self.i += 1;
                let v = self.word("a loop variable after for:")?;
                if !self.eat(",") {
                    return self.err("expected , after the loop variable, like  for: i, 1 to 10;");
                }
                let from = self.expr()?;
                let to = if self.is_word("to") {
                    self.i += 1;
                    Some(self.expr()?)
                } else {
                    None
                };
                self.header_end()?;
                let (b, closed) = self.body(false)?;
                Ok((S { k: K::For(v, from, to, b), line }, Some(closed)))
            }
            T::Call(n) if n == "run" => {
                self.i += 1;
                self.newlines();
                let (b, closed) = self.body(false)?;
                Ok((S { k: K::Block(b), line }, Some(closed)))
            }
            T::Nest(n) if n == "run" => {
                self.i += 1;
                let (b, closed) = self.body(false)?;
                Ok((S { k: K::Block(b), line }, Some(closed)))
            }
            T::Call(n) | T::Nest(n) if n == "match" => {
                self.i += 1;
                let v = self.expr()?;
                self.header_end()?;
                self.newlines();
                let mut arms = vec![];
                let mut closed = false;
                while !closed && self.at_arm(true) {
                    let al = self.line();
                    let (pat, binds) = match self.next() {
                        T::Word(w) => (w, vec![]),
                        T::Call(w) => {
                            let mut b = vec![self.word("a name to bind")?];
                            while self.eat(",") {
                                b.push(self.word("a name to bind")?);
                            }
                            (w, b)
                        }
                        _ => unreachable!(),
                    };
                    self.header_end()?;
                    let (body, e) = self.body(true)?;
                    closed = e;
                    arms.push(Arm { pat, binds, body, line: al });
                }
                if arms.is_empty() {
                    return self.err("match: needs at least one arm, like  ok: value;");
                }
                Ok((S { k: K::Match(v, arms), line }, Some(closed)))
            }
            T::Word(w) if w == "break" => {
                self.i += 1;
                done(K::Break)
            }
            T::Word(w) if w == "continue" => {
                self.i += 1;
                done(K::Continue)
            }
            T::Call(n) | T::Nest(n) if n == "return" => {
                let nest = matches!(self.next(), T::Nest(_));
                let mut a = self.args(nest)?;
                match a.len() {
                    0 => done(K::Return(None)),
                    1 => done(K::Return(a.pop())),
                    _ => self.err("return: takes one value"),
                }
            }
            T::Word(w) if w == "global" => {
                self.i += 1;
                match self.next() {
                    T::Assign(name) => done(self.assign(name, true)?),
                    _ => self.err("expected a variable after global, like  global x= 5"),
                }
            }
            T::Assign(name) => {
                self.i += 1;
                done(self.assign(name, false)?)
            }
            _ => {
                // p.name= value
                let save = self.i;
                if let T::Word(first) = self.peek().clone() {
                    self.i += 1;
                    let mut target = E::Var(first, line);
                    while self.eat(".") {
                        match self.next() {
                            T::Word(f) => target = E::Field(Box::new(target), f),
                            T::Assign(f) => {
                                let v = self.expr()?;
                                return done(K::Set(E::Field(Box::new(target), f), v));
                            }
                            _ => break,
                        }
                    }
                    self.i = save;
                }
                let e = self.expr()?;
                if self.eat("=") {
                    if !matches!(e, E::Index(..) | E::Field(..)) {
                        return self.err("= must be attached to the variable name, like  x= 5");
                    }
                    let v = self.expr()?;
                    return done(K::Set(e, v));
                }
                done(K::Expr(e))
            }
        }
    }

    fn assign(&mut self, name: String, global: bool) -> R<K> {
        if FLAGS.contains(&name.as_str()) {
            return self.err(format!("'{name}' is reserved"));
        }
        let value = self.expr()?;
        let (mut stc, mut cst) = (None, None);
        while self.eat(",") {
            match self.word("dyn, stc, var or cst")?.as_str() {
                "dyn" => stc = Some(false),
                "stc" => stc = Some(true),
                "var" => cst = Some(false),
                "cst" => cst = Some(true),
                x => return self.err(format!("'{x}' is not a flag, use dyn, stc, var or cst")),
            }
        }
        Ok(K::Assign { name, global, value, stc, cst })
    }

    fn args(&mut self, nest: bool) -> R<Vec<E>> {
        let mut a = vec![];
        if matches!(self.peek(), T::Newline | T::Eof | T::Op(";" | "|" | "]" | "}")) {
            self.eat("|");
            return Ok(a);
        }
        loop {
            let line = self.line();
            let e = self.expr()?;
            if !nest && has_call(&e) {
                return Err((line, "a call inside the parameters needs :; instead of : (like  print:; add: 1, 2)".into()));
            }
            a.push(e);
            let flag_next = matches!(&self.t.get(self.i + 1).map(|t| &t.t), Some(T::Word(w)) if FLAGS.contains(&w.as_str()));
            if *self.peek() == T::Op(",") && !flag_next {
                self.i += 1;
                self.newlines();
            } else {
                break;
            }
        }
        self.eat("|");
        Ok(a)
    }

    fn expr(&mut self) -> R<E> {
        self.bin(0)
    }

    fn bin(&mut self, min: u8) -> R<E> {
        let mut l = self.unary()?;
        loop {
            let (op, p): (&'static str, u8) = match self.peek() {
                T::Word(w) if w == "or" => ("or", 1),
                T::Word(w) if w == "xor" => ("xor", 1),
                T::Word(w) if w == "and" => ("and", 2),
                T::Op(o @ ("==" | "!=" | "<" | "<=" | ">" | ">=")) => (o, 4),
                T::Op("&") => ("&", 5),
                T::Op(o @ ("+" | "-")) => (o, 6),
                T::Op(o @ ("*" | "/" | "%")) => (o, 7),
                _ => return Ok(l),
            };
            if p < min {
                return Ok(l);
            }
            self.i += 1;
            let r = self.bin(p + 1)?;
            l = E::Bin(op, Box::new(l), Box::new(r));
        }
    }

    fn unary(&mut self) -> R<E> {
        if self.is_word("not") || self.is_call("not") {
            self.i += 1;
            return Ok(E::Not(Box::new(self.bin(3)?)));
        }
        if self.eat("-") {
            return Ok(E::Neg(Box::new(self.unary()?)));
        }
        let mut e = self.primary()?;
        loop {
            if self.eat("[") {
                let i = self.expr()?;
                if !self.eat("]") {
                    return self.err("expected ]");
                }
                e = E::Index(Box::new(e), Box::new(i));
            } else if self.eat(".") {
                let f = self.word("a field name after .")?;
                e = E::Field(Box::new(e), f);
            } else {
                return Ok(e);
            }
        }
    }

    fn primary(&mut self) -> R<E> {
        let line = self.line();
        match self.peek().clone() {
            T::Int(n) => {
                self.i += 1;
                Ok(E::Int(n))
            }
            T::Dec(d) => {
                self.i += 1;
                Ok(E::Dec(d))
            }
            T::Str(s) => {
                self.i += 1;
                Ok(E::Str(s))
            }
            T::Call(n) | T::Nest(n) => {
                let nest = matches!(self.next(), T::Nest(_));
                Ok(E::Call(n, self.args(nest)?, line))
            }
            T::Word(w) => {
                self.i += 1;
                if self.enums.contains(&w) && self.eat(".") {
                    return match self.next() {
                        T::Word(v) => Ok(E::Variant(w, v, vec![], line)),
                        t @ (T::Call(_) | T::Nest(_)) => {
                            let nest = matches!(t, T::Nest(_));
                            let (T::Call(v) | T::Nest(v)) = t else { unreachable!() };
                            Ok(E::Variant(w, v, self.args(nest)?, line))
                        }
                        _ => self.err("expected a variant name after ."),
                    };
                }
                Ok(match w.as_str() {
                    "true" => E::Bool(true),
                    "false" => E::Bool(false),
                    "none" => E::None,
                    _ => E::Var(w, line),
                })
            }
            T::Assign(n) => self.err(format!("'{n}=' assigns a variable and can't be used as a value. To compare, write {n} ==")),
            T::Op("[") => {
                self.i += 1;
                let mut items = vec![];
                while !self.eat("]") {
                    items.push(self.expr()?);
                    if !self.eat(",") && *self.peek() != T::Op("]") {
                        return self.err("expected , or ] in this list");
                    }
                }
                Ok(E::List(items))
            }
            T::Op("{") => {
                self.i += 1;
                let mut items = vec![];
                while !self.eat("}") {
                    // The first word: of each entry is a key, never a call.
                    let k = match self.next() {
                        T::Call(k) | T::Str(k) => k,
                        _ => return self.err("expected a key like  name: value"),
                    };
                    if matches!(self.t[self.i - 1].t, T::Str(_)) {
                        return self.err("write map keys as  name: value");
                    }
                    items.push((k, self.expr()?));
                    if !self.eat(",") && *self.peek() != T::Op("}") {
                        return self.err("expected , or } in this map");
                    }
                }
                Ok(E::Map(items))
            }
            T::Newline | T::Eof => self.err("expected a value before the end of the line"),
            t => self.err(format!("expected a value, found {}", describe(&t))),
        }
    }
}

fn describe(t: &T) -> String {
    match t {
        T::Op(o) => format!("'{o}'"),
        _ => format!("{t:?}"),
    }
}

fn has_call(e: &E) -> bool {
    match e {
        E::Call(..) => true,
        E::Variant(_, _, a, _) | E::List(a) => a.iter().any(has_call),
        E::Map(m) => m.iter().any(|(_, e)| has_call(e)),
        E::Index(a, b) | E::Bin(_, a, b) => has_call(a) || has_call(b),
        E::Field(a, _) | E::Not(a) | E::Neg(a) => has_call(a),
        _ => false,
    }
}
