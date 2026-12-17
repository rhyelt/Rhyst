#[derive(Clone, Debug, PartialEq)]
pub enum T {
    Int(i64),
    Dec(String),
    Str(String),
    Word(String),           // bare word: keyword or variable
    Call(String),           // word:
    Nest(String),           // word:;
    Assign(String),         // word=
    Op(&'static str),
    Newline,
    Eof,
}

#[derive(Clone, Debug)]
pub struct Tok {
    pub t: T,
    pub line: usize,
}

pub fn lex(src: &str) -> Result<Vec<Tok>, (usize, String)> {
    let c: Vec<char> = src.chars().collect();
    let at = |i: usize| c.get(i).copied().unwrap_or('\0');
    let (mut i, mut line, mut depth) = (0, 1, 0i32);
    let mut out: Vec<Tok> = Vec::new();
    while i < c.len() {
        let ch = c[i];
        let t = match ch {
            '\n' => {
                line += 1;
                i += 1;
                if depth == 0 {
                    out.push(Tok { t: T::Newline, line: line - 1 });
                }
                continue;
            }
            ' ' | '\t' | '\r' => {
                i += 1;
                continue;
            }
            '/' if at(i + 1) == '/' => {
                // A comment ends at the next `//` or at the end of the line.
                i += 2;
                while i < c.len() && c[i] != '\n' {
                    if c[i] == '/' && at(i + 1) == '/' {
                        i += 2;
                        break;
                    }
                    i += 1;
                }
                continue;
            }
            '"' => {
                let mut s = String::new();
                i += 1;
                loop {
                    match at(i) {
                        '"' => break,
                        '\0' | '\n' => return Err((line, "this text is missing its closing \"".into())),
                        '\\' => {
                            i += 1;
                            s.push(match at(i) {
                                'n' => '\n',
                                't' => '\t',
                                'r' => '\r',
                                x => x,
                            });
                        }
                        x => s.push(x),
                    }
                    i += 1;
                }
                i += 1;
                T::Str(s)
            }
            '0'..='9' => {
                let st = i;
                while at(i).is_ascii_digit() {
                    i += 1;
                }
                if at(i) == '.' && at(i + 1).is_ascii_digit() {
                    i += 1;
                    while at(i).is_ascii_digit() {
                        i += 1;
                    }
                    T::Dec(c[st..i].iter().collect())
                } else {
                    let s: String = c[st..i].iter().collect();
                    match s.parse::<i64>() {
                        Ok(n) if n < (1 << 62) => T::Int(n),
                        _ => return Err((line, format!("{s} is too big for an int"))),
                    }
                }
            }
            x if x.is_alphabetic() || x == '_' => {
                let st = i;
                while at(i).is_alphanumeric() || at(i) == '_' {
                    i += 1;
                }
                let w: String = c[st..i].iter().collect();
                if at(i) == ':' {
                    i += 1;
                    if w == "use" {
                        // Library names contain dots, so read them raw.
                        let st = i;
                        while !matches!(at(i), '\n' | ';' | '\0') && !(at(i) == '/' && at(i + 1) == '/') {
                            i += 1;
                        }
                        let name: String = c[st..i].iter().collect();
                        out.push(Tok { t: T::Call(w), line });
                        T::Str(name.trim().to_string())
                    } else if at(i) == ';' {
                        i += 1;
                        T::Nest(w)
                    } else {
                        T::Call(w)
                    }
                } else if at(i) == '=' && at(i + 1) != '=' {
                    i += 1;
                    T::Assign(w)
                } else {
                    T::Word(w)
                }
            }
            _ => {
                let two: String = [ch, at(i + 1)].iter().collect();
                let op = ["==", "!=", "<=", ">="].into_iter().find(|o| *o == two);
                let op = match op {
                    Some(o) => o,
                    None => match ["+", "-", "*", "/", "%", "&", "<", ">", ",", ";", "|", "[", "]", "{", "}", ".", "="]
                        .into_iter()
                        .find(|o| o.starts_with(ch))
                    {
                        Some(o) => o,
                        None => return Err((line, format!("unexpected character '{ch}'"))),
                    },
                };
                i += op.len();
                match op {
                    "[" | "{" => depth += 1,
                    "]" | "}" => depth = (depth - 1).max(0),
                    _ => {}
                }
                T::Op(op)
            }
        };
        out.push(Tok { t, line });
    }
    out.push(Tok { t: T::Newline, line });
    out.push(Tok { t: T::Eof, line });
    Ok(out)
}
