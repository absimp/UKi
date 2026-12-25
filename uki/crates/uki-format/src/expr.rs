//! Rule expressions: a small formula language for pack rules, so a rule can say
//! `opt(Skirt) >= 3 && !worn(Zubon) ? table[opt(Hair)] * 0.5 : int(slider(BodyHeight) / 100)` instead of needing a
//! new rule kind in the engine. Pure arithmetic: no loops, no assignments, no names known to the engine.
//!
//! Grammar (usual precedence, lowest first): `c ? a : b`, `||`, `&&`, `== != < <= > >=`, `+ -`, `* / %`,
//! unary `- !`, then `name`, `name(args)`, `name[i]`, `name[i][j]`, numbers, `( )`.
//! - Truth: 0 is false, anything else true; comparisons and `!` give 1 or 0. `&&`, `||` and `?:` only evaluate
//!   the side they need.
//! - Built in: `int(x)` (cut toward zero, like ActionScript's int()), `floor`, `ceil`, `round`, `abs`, `min(a, b)`,
//!   `max(a, b)`.
//! - Everything else is asked of the [`Scope`] the rule runs in: `name(args)` with names as arguments
//!   (`opt(Hair)`, `frame('chara/head/Hat')`: quote a name that is not a plain word), `name[i]` for a table of
//!   the rule, and a bare `name` for a named value (`Scope::call("var", [name])`).
//! - A value the scope does not have (a missing piece, an index past a table's end) makes the whole expression
//!   `None`: the rule does nothing.

#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    Num(f64),
    /// a bare word or a quoted string
    Name(String),
    Call(String, Vec<Expr>),
    /// table name, indices
    Index(String, Vec<Expr>),
    Neg(Box<Expr>),
    Not(Box<Expr>),
    Bin(&'static str, Box<Expr>, Box<Expr>),
    Cond(Box<Expr>, Box<Expr>, Box<Expr>),
}

/// What an expression can read besides numbers.
pub trait Scope {
    /// `name(args)`: e.g. `opt(Hair)` -> `call("opt", ["Hair"])`; a bare `name` -> `call("var", [name])`.
    fn call(&self, name: &str, args: &[&str]) -> Option<f64>;
    /// `name[i]` / `name[i][j]`
    fn table(&self, name: &str, index: &[usize]) -> Option<f64>;
}

const MATH: [&str; 8] = ["int", "floor", "ceil", "round", "abs", "min", "max", "sign"];

impl Expr {
    pub fn parse(text: &str) -> Result<Expr, String> {
        let toks = lex(text)?;
        let mut p = Parser { toks: &toks, at: 0 };
        let e = p.ternary()?;
        match p.peek() {
            None => Ok(e),
            Some(t) => Err(format!("unexpected {t:?} in `{text}`")),
        }
    }

    pub fn eval(&self, s: &dyn Scope) -> Option<f64> {
        let truth = |b: bool| if b { 1.0 } else { 0.0 };
        Some(match self {
            Expr::Num(v) => *v,
            Expr::Name(n) => s.call("var", &[n.as_str()])?,
            Expr::Neg(a) => -a.eval(s)?,
            Expr::Not(a) => truth(a.eval(s)? == 0.0),
            Expr::Cond(c, a, b) => {
                if c.eval(s)? != 0.0 {
                    a.eval(s)?
                } else {
                    b.eval(s)?
                }
            }
            Expr::Bin("&&", a, b) => truth(a.eval(s)? != 0.0 && b.eval(s)? != 0.0),
            Expr::Bin("||", a, b) => truth(a.eval(s)? != 0.0 || b.eval(s)? != 0.0),
            Expr::Bin(op, a, b) => {
                let (x, y) = (a.eval(s)?, b.eval(s)?);
                match *op {
                    "+" => x + y,
                    "-" => x - y,
                    "*" => x * y,
                    "/" => x / y,
                    "%" => x % y,
                    "==" => truth(x == y),
                    "!=" => truth(x != y),
                    "<" => truth(x < y),
                    "<=" => truth(x <= y),
                    ">" => truth(x > y),
                    ">=" => truth(x >= y),
                    _ => return None,
                }
            }
            Expr::Index(name, idx) => {
                // (no allocation for up to four indices: formulas are evaluated thousands of times per build)
                let mut small = [0usize; 4];
                let mut big = Vec::new();
                for (k, i) in idx.iter().enumerate() {
                    let v = i.eval(s)?;
                    if v < 0.0 || !v.is_finite() {
                        return None;
                    }
                    if idx.len() <= 4 {
                        small[k] = v as usize;
                    } else {
                        big.push(v as usize);
                    }
                }
                s.table(name, if idx.len() <= 4 { &small[..idx.len()] } else { &big })?
            }
            Expr::Call(name, args) if MATH.contains(&name.as_str()) => {
                let v: Vec<f64> = args.iter().map(|a| a.eval(s)).collect::<Option<_>>()?;
                match (name.as_str(), v.as_slice()) {
                    ("int", [x]) => x.trunc(),
                    ("floor", [x]) => x.floor(),
                    ("ceil", [x]) => x.ceil(),
                    ("round", [x]) => (x + 0.5).floor(), // ActionScript's Math.round: halves go up
                    ("abs", [x]) => x.abs(),
                    ("sign", [x]) => truth(*x > 0.0) - truth(*x < 0.0),
                    ("min", [x, y]) => x.min(*y),
                    ("max", [x, y]) => x.max(*y),
                    _ => return None,
                }
            }
            // names pass as they are; a value argument (see VALUE_ARGS) passes as its number
            Expr::Call(name, args) if args.len() <= 4 => {
                // names are borrowed; only value arguments become text (no allocation otherwise)
                let mut vals: [String; 4] = Default::default();
                for (i, a) in args.iter().enumerate() {
                    match a {
                        Expr::Name(_) if !VALUE_ARGS.contains(&(name.as_str(), i)) => {}
                        e => vals[i] = e.eval(s)?.to_string(),
                    }
                }
                let mut refs: [&str; 4] = [""; 4];
                for (i, a) in args.iter().enumerate() {
                    refs[i] = match a {
                        Expr::Name(n) if !VALUE_ARGS.contains(&(name.as_str(), i)) => n.as_str(),
                        _ => vals[i].as_str(),
                    };
                }
                s.call(name, &refs[..args.len()])?
            }
            Expr::Call(name, args) => {
                let owned: Vec<String> = args
                    .iter()
                    .enumerate()
                    .map(|(i, a)| match a {
                        Expr::Name(n) if !VALUE_ARGS.contains(&(name.as_str(), i)) => Some(n.clone()),
                        e => e.eval(s).map(|v| v.to_string()),
                    })
                    .collect::<Option<_>>()?;
                let names: Vec<&str> = owned.iter().map(String::as_str).collect();
                s.call(name, &names)?
            }
        })
    }

    /// Every `name(args)` and `name[..]` the expression asks its scope for: (function or "[]", first argument or
    /// table name). For checking a rule when the pack is built.
    pub fn asks(&self, out: &mut Vec<(String, String)>) {
        match self {
            Expr::Num(_) => {}
            Expr::Name(n) => out.push(("var".into(), n.clone())),
            Expr::Neg(a) | Expr::Not(a) => a.asks(out),
            Expr::Bin(_, a, b) => {
                a.asks(out);
                b.asks(out);
            }
            Expr::Cond(c, a, b) => {
                c.asks(out);
                a.asks(out);
                b.asks(out);
            }
            Expr::Index(name, idx) => {
                out.push(("[]".into(), name.clone()));
                idx.iter().for_each(|i| i.asks(out));
            }
            Expr::Call(name, args) if MATH.contains(&name.as_str()) => args.iter().for_each(|a| a.asks(out)),
            Expr::Call(name, args) => out.push((
                name.clone(),
                match args.first() {
                    Some(Expr::Name(n)) => n.clone(),
                    _ => String::new(),
                },
            )),
        }
    }
}

/// What a formula of a general rule (`OptionSet::expr`, `when_expr`) may ask the engine, with how many names each
/// takes. The engine answers these in `uki-engine/src/formula.rs`.
pub const RULE_FUNCTIONS: [(&str, usize); 26] = [
    ("var", 1), ("opt", 1), ("worn", 1), ("set", 2), ("slider", 1), ("meter", 1), ("exists", 1), ("index", 1), ("shown", 1), ("frame", 1), ("frames", 1),
    ("x", 1), ("y", 1), ("sx", 1), ("sy", 1), ("rot", 1), ("timeline", 3), ("meter0", 1), ("opt0", 1), ("base", 2), ("has", 2),
    ("hitbox", 3), ("bounds", 2), ("touch", 11), ("tag", 1), ("tag", 2),
];

/// Functions whose argument at this place is a value (any formula; a bare name reads a variable), not a name:
/// `timeline(path, field, frame)`, the edge of `hitbox` / `bounds`, the screen placement of `touch`.
pub const VALUE_ARGS: [(&str, usize); 10] =
    [("timeline", 2), ("hitbox", 2), ("bounds", 1), ("touch", 4), ("touch", 5), ("touch", 6), ("touch", 7), ("touch", 8), ("touch", 9), ("touch", 10)];

/// Check a rule formula when the pack is built: it parses, and asks only for what the engine can answer.
pub fn check_rule(text: &str) -> Result<(), String> {
    fn walk(e: &Expr) -> Result<(), String> {
        match e {
            Expr::Num(_) | Expr::Name(_) => Ok(()),
            Expr::Neg(a) | Expr::Not(a) => walk(a),
            Expr::Bin(_, a, b) => walk(a).and(walk(b)),
            Expr::Cond(c, a, b) => walk(c).and(walk(a)).and(walk(b)),
            Expr::Index(name, idx) => {
                match (name.as_str(), idx.len()) {
                    ("table", 1) | ("table2", 2) => {}
                    _ => return Err(format!("`{name}` with {} indices: a rule has table[i] and table2[i][j]", idx.len())),
                }
                idx.iter().try_for_each(walk)
            }
            Expr::Call(name, args) if MATH.contains(&name.as_str()) => {
                let want = if matches!(name.as_str(), "min" | "max") { 2 } else { 1 };
                if args.len() != want {
                    return Err(format!("{name}() takes {want} value(s)"));
                }
                args.iter().try_for_each(walk)
            }
            Expr::Call(name, args) => {
                let counts: Vec<usize> = RULE_FUNCTIONS.iter().filter(|(f, _)| f == name).map(|(_, n)| *n).collect();
                let n = counts.first().ok_or_else(|| format!("unknown function {name}()"))?;
                if !counts.contains(&args.len()) || args.iter().enumerate().any(|(i, a)| !VALUE_ARGS.contains(&(name.as_str(), i)) && !matches!(a, Expr::Name(_))) {
                    return Err(format!("{name}() takes {n} name(s), e.g. {name}(Hair) or {name}('chara/head')"));
                }
                args.iter().enumerate().filter(|(i, _)| VALUE_ARGS.contains(&(name.as_str(), *i))).try_for_each(|(_, a)| walk(a))
            }
        }
    }
    walk(&Expr::parse(text)?).map_err(|e| format!("{e} in `{text}`"))
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(f64),
    Word(String),
    Str(String),
    Sym(&'static str),
}

const SYMS: [&str; 22] = ["&&", "||", "==", "!=", "<=", ">=", "<", ">", "+", "-", "*", "/", "%", "!", "?", ":", "(", ")", "[", "]", ",", "="];

fn lex(text: &str) -> Result<Vec<Tok>, String> {
    let c: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        if ch.is_whitespace() {
            i += 1;
        } else if ch.is_ascii_digit() || (ch == '.' && c.get(i + 1).is_some_and(|d| d.is_ascii_digit())) {
            let from = i;
            while i < c.len() && (c[i].is_ascii_digit() || c[i] == '.') {
                i += 1;
            }
            let s: String = c[from..i].iter().collect();
            out.push(Tok::Num(s.parse().map_err(|_| format!("bad number {s} in `{text}`"))?));
        } else if ch.is_alphabetic() || ch == '_' {
            let from = i;
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_') {
                i += 1;
            }
            out.push(Tok::Word(c[from..i].iter().collect()));
        } else if ch == '\'' || ch == '"' {
            let Some(len) = c[i + 1..].iter().position(|x| *x == ch) else { return Err(format!("unclosed quote in `{text}`")) };
            out.push(Tok::Str(c[i + 1..i + 1 + len].iter().collect()));
            i += len + 2;
        } else {
            let rest: String = c[i..].iter().take(2).collect();
            let Some(sym) = SYMS.iter().find(|s| rest.starts_with(**s)) else { return Err(format!("unexpected `{ch}` in `{text}`")) };
            if *sym == "=" {
                return Err(format!("`=` in `{text}`: compare with `==`"));
            }
            out.push(Tok::Sym(sym));
            i += sym.len();
        }
    }
    Ok(out)
}

struct Parser<'a> {
    toks: &'a [Tok],
    at: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.at)
    }

    fn sym(&mut self, options: &[&'static str]) -> Option<&'static str> {
        if let Some(Tok::Sym(s)) = self.peek() {
            if let Some(o) = options.iter().find(|o| *o == s) {
                self.at += 1;
                return Some(o);
            }
        }
        None
    }

    fn expect(&mut self, s: &'static str) -> Result<(), String> {
        self.sym(&[s]).map(|_| ()).ok_or_else(|| format!("expected `{s}`, found {:?}", self.peek()))
    }

    fn ternary(&mut self) -> Result<Expr, String> {
        let c = self.binary(0)?;
        if self.sym(&["?"]).is_none() {
            return Ok(c);
        }
        let a = self.ternary()?;
        self.expect(":")?;
        let b = self.ternary()?;
        Ok(Expr::Cond(Box::new(c), Box::new(a), Box::new(b)))
    }

    fn binary(&mut self, level: usize) -> Result<Expr, String> {
        const LEVELS: [&[&str]; 5] = [&["||"], &["&&"], &["==", "!=", "<=", ">=", "<", ">"], &["+", "-"], &["*", "/", "%"]];
        if level == LEVELS.len() {
            return self.unary();
        }
        let mut left = self.binary(level + 1)?;
        while let Some(op) = self.sym(LEVELS[level]) {
            let right = self.binary(level + 1)?;
            left = Expr::Bin(op, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn unary(&mut self) -> Result<Expr, String> {
        match self.sym(&["-", "!"]) {
            Some("-") => Ok(Expr::Neg(Box::new(self.unary()?))),
            Some(_) => Ok(Expr::Not(Box::new(self.unary()?))),
            None => self.primary(),
        }
    }

    fn primary(&mut self) -> Result<Expr, String> {
        let t = self.peek().cloned().ok_or("the expression ends too early")?;
        self.at += 1;
        match t {
            Tok::Num(v) => Ok(Expr::Num(v)),
            Tok::Str(s) => Ok(Expr::Name(s)),
            Tok::Sym("(") => {
                let e = self.ternary()?;
                self.expect(")")?;
                Ok(e)
            }
            Tok::Word(w) => {
                if self.sym(&["("]).is_some() {
                    let mut args = Vec::new();
                    if self.sym(&[")"]).is_none() {
                        loop {
                            args.push(self.ternary()?);
                            if self.sym(&[","]).is_none() {
                                break;
                            }
                        }
                        self.expect(")")?;
                    }
                    return Ok(Expr::Call(w, args));
                }
                let mut idx = Vec::new();
                while self.sym(&["["]).is_some() {
                    idx.push(self.ternary()?);
                    self.expect("]")?;
                }
                Ok(if idx.is_empty() { Expr::Name(w) } else { Expr::Index(w, idx) })
            }
            other => Err(format!("unexpected {other:?}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct S;
    impl Scope for S {
        fn call(&self, name: &str, args: &[&str]) -> Option<f64> {
            match (name, args) {
                ("opt", ["Hair"]) => Some(3.0),
                ("opt", ["Skirt"]) => Some(0.0),
                ("slider", ["BodyHeight"]) => Some(750.0),
                ("frame", ["chara/head/Hat"]) => Some(2.0),
                ("var", ["row"]) => Some(1.0),
                _ => None,
            }
        }
        fn table(&self, name: &str, i: &[usize]) -> Option<f64> {
            match (name, i) {
                ("table", [i]) => [10.0, 20.0, 30.0, 40.0].get(*i).copied(),
                ("table2", [i, j]) => [[1.0, 2.0], [3.0, 4.0]].get(*i)?.get(*j).copied(),
                _ => None,
            }
        }
    }

    fn run(t: &str) -> Option<f64> {
        Expr::parse(t).unwrap().eval(&S)
    }

    #[test]
    fn arithmetic_and_precedence() {
        assert_eq!(run("1 + 2 * 3"), Some(7.0));
        assert_eq!(run("(1 + 2) * 3"), Some(9.0));
        assert_eq!(run("-2 * -3 - 1"), Some(5.0));
        assert_eq!(run("7 % 4 + 10 / 4"), Some(5.5));
        assert_eq!(run("int(-1.9) + int(1.9)"), Some(0.0));
        assert_eq!(run("round(2.5) + round(-2.5)"), Some(1.0)); // 3 + -2, as in ActionScript
        assert_eq!(run("max(1, min(5, 3))"), Some(3.0));
    }

    #[test]
    fn conditions() {
        assert_eq!(run("opt(Hair) >= 3 && !opt(Skirt) ? 5 : 6"), Some(5.0));
        assert_eq!(run("opt(Hair) == 2 || opt(Skirt) != 0"), Some(0.0));
        assert_eq!(run("1 ? 2 : 0 ? 3 : 4"), Some(2.0));
        assert_eq!(run("0 ? 2 : 0 ? 3 : 4"), Some(4.0));
        assert_eq!(run("1 < 2 == 1"), Some(1.0));
    }

    #[test]
    fn scope_values() {
        assert_eq!(run("table[opt(Hair)] * 0.5"), Some(20.0));
        assert_eq!(run("table2[row][opt(Skirt)]"), Some(3.0));
        assert_eq!(run("int(6 - slider(BodyHeight) / 200)"), Some(2.0));
        assert_eq!(run("frame('chara/head/Hat') + frame(\"chara/head/Hat\")"), Some(4.0));
    }

    #[test]
    fn missing_values_stop_the_rule() {
        assert_eq!(run("table[9]"), None);
        assert_eq!(run("table[0 - 1]"), None);
        assert_eq!(run("opt(Nothing) + 1"), None);
        assert_eq!(run("1 ? 2 : opt(Nothing)"), Some(2.0)); // the unused side is not read
        assert_eq!(run("0 && opt(Nothing)"), Some(0.0)); // nor the right side of a settled && or ||
        assert_eq!(run("1 && opt(Nothing)"), None);
    }

    #[test]
    fn parse_errors() {
        for bad in ["1 +", "(1", "a = 1", "1 2", "f(1,", "'x", "1 ? 2", "#"] {
            assert!(Expr::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn rule_check() {
        for ok in ["table[opt(Hair)] * 0.5", "worn(Zubon) && set(Bangs, depth) == 1 ? frame('a/b') : row", "max(1, int(x('a')))", "timeline('a/b', x, opt(Hair) + 2)", "tag('long-sleeves') || tag(Shirt, 'short')"] {
            assert_eq!(check_rule(ok), Ok(()), "{ok}");
        }
        // only timeline's frame may be a value, and that value must itself check
        for bad in ["opt(1)", "opt(Hair, Skirt)", "nothing(Hair)", "tag()", "tag(a, b, c)", "table[1][2]", "other[1]", "min(1)", "1 +", "timeline(opt(Hair), x, 1)", "timeline('a/b', x, nothing(Hair))", "timeline('a/b', x)"] {
            assert!(check_rule(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn asks_lists_what_is_read() {
        let mut out = Vec::new();
        Expr::parse("table[opt(Hair)] + row + int(frame('a/b'))").unwrap().asks(&mut out);
        assert_eq!(out, [("[]", "table"), ("opt", "Hair"), ("var", "row"), ("frame", "a/b")].map(|(a, b)| (a.to_string(), b.to_string())));
    }
}
