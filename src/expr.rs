//! Typed-in functions: text such as `sin(x*y) + z*cos(t)` becomes a short
//! program that is quick to evaluate.
//!
//! The text is parsed once, when it changes. The result is a flat list of
//! steps for a small stack machine, because one redraw runs it about a
//! hundred thousand times.
//!
//! From loosest to tightest: `+ -`, then `* /` and multiplication without a
//! sign (`2x`, `x sin(y)`), then a leading minus, then `^` (right to left).
//! So `-x^2` is −(x²) and `1/2x` is (1/2)·x.

use crate::waves;

/// A parsed function of x, y, z and t.
#[derive(Debug, Clone)]
pub struct Expr {
    ops: Vec<Op>,
}

/// What is wrong with the text, in words for the person typing it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError(pub String);

type Unary = fn(f64) -> f64;
type Binary = fn(f64, f64) -> f64;

#[derive(Debug, Clone, Copy)]
enum Op {
    Const(f64),
    /// x, y, z or t, as 0 to 3.
    Var(usize),
    /// √(x² + y² + z²).
    Radius,
    Neg,
    Add,
    Sub,
    Mul,
    Div,
    Pow,
    /// A whole-number power, which is much faster than `Pow`.
    PowInt(i32),
    /// Called by its place in [`UNARY`] or [`BINARY`].
    Unary(usize),
    Binary(usize),
    /// Without its constant factor: l and m.
    Harmonic(i32, i32),
    /// The same: n, l, m and the Bohr radius.
    Hydrogen(i32, i32, i32, f64),
}

const UNARY: [(&str, Unary); 22] = [
    ("sin", f64::sin),
    ("cos", f64::cos),
    ("tan", f64::tan),
    ("asin", f64::asin),
    ("acos", f64::acos),
    ("atan", f64::atan),
    ("sinh", f64::sinh),
    ("cosh", f64::cosh),
    ("tanh", f64::tanh),
    ("exp", f64::exp),
    ("ln", f64::ln),
    ("log", f64::log10),
    ("log2", f64::log2),
    ("sqrt", f64::sqrt),
    ("cbrt", f64::cbrt),
    ("abs", f64::abs),
    ("sign", |a| if a == 0.0 { 0.0 } else { a.signum() }),
    ("step", |a| if a.is_nan() { a } else { f64::from(a >= 0.0) }),
    ("floor", f64::floor),
    ("ceil", f64::ceil),
    ("round", f64::round),
    ("gauss", |a| (-a * a).exp()),
];

const BINARY: [(&str, Binary); 5] = [
    ("atan2", f64::atan2),
    ("mod", f64::rem_euclid),
    ("min", f64::min),
    ("max", f64::max),
    ("pow", f64::powf),
];

/// Of the point as a whole, with constants in brackets.
const WAVES: [(&str, &str); 2] = [("ylm", "(l, m)"), ("hydrogen", "(n, l, m, a)")];

/// The most values a program may keep waiting, and how deeply brackets may
/// nest. Both are far beyond anything typed by hand.
const STACK: usize = 32;
const MAX_NESTING: usize = 64;

impl Expr {
    pub fn parse(text: &str) -> Result<Expr, ParseError> {
        let mut p = Parser {
            tokens: tokens(text)?,
            next: 0,
            ops: Vec::new(),
            nesting: 0,
        };
        if p.tokens.is_empty() {
            return err("Type a function of x, y, z and t");
        }
        p.sum()?;
        if let Some(t) = p.peek() {
            return err(match t {
                Token::Sign(')') => "There is a ) without a matching (".into(),
                Token::Sign(',') => {
                    "A comma only belongs inside min, max, atan2, mod or pow".into()
                }
                t => format!("Didn't expect {}", t.show()),
            });
        }
        if stack_needed(&p.ops) > STACK {
            return err("This function is nested too deeply");
        }
        Ok(Expr { ops: p.ops })
    }

    pub fn eval(&self, p: [f64; 3], t: f64) -> f64 {
        let vars = [p[0], p[1], p[2], t];
        // `parse` checked that the program fits and leaves one value.
        let mut s = [0.0_f64; STACK];
        let mut n = 0;
        for op in &self.ops {
            match *op {
                Op::Const(c) => {
                    s[n] = c;
                    n += 1;
                }
                Op::Var(i) => {
                    s[n] = vars[i];
                    n += 1;
                }
                Op::Radius => {
                    s[n] = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
                    n += 1;
                }
                Op::Harmonic(l, m) => {
                    s[n] = waves::harmonic(l, m, p);
                    n += 1;
                }
                Op::Hydrogen(a, l, m, size) => {
                    s[n] = waves::hydrogen(a, l, m, size, p);
                    n += 1;
                }
                Op::Neg => s[n - 1] = -s[n - 1],
                Op::PowInt(k) => s[n - 1] = s[n - 1].powi(k),
                Op::Unary(f) => s[n - 1] = UNARY[f].1(s[n - 1]),
                Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Pow | Op::Binary(_) => {
                    n -= 1;
                    let (a, b) = (s[n - 1], s[n]);
                    s[n - 1] = match *op {
                        Op::Add => a + b,
                        Op::Sub => a - b,
                        Op::Mul => a * b,
                        Op::Div => a / b,
                        Op::Binary(f) => BINARY[f].1(a, b),
                        _ => a.powf(b),
                    };
                }
            }
        }
        s[0]
    }

    /// Whether the picture changes with time.
    pub fn uses_time(&self) -> bool {
        self.ops.iter().any(|op| matches!(op, Op::Var(3)))
    }
}

/// How many values an operation takes off the stack; each puts one back.
fn takes(op: &Op) -> usize {
    match op {
        Op::Const(_) | Op::Var(_) | Op::Radius | Op::Harmonic(..) | Op::Hydrogen(..) => 0,
        Op::Neg | Op::PowInt(_) | Op::Unary(_) => 1,
        Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Pow | Op::Binary(_) => 2,
    }
}

fn stack_needed(ops: &[Op]) -> usize {
    let (mut now, mut most) = (0, 0);
    for op in ops {
        now = now + 1 - takes(op);
        most = most.max(now);
    }
    most
}

fn err<T>(message: impl Into<String>) -> Result<T, ParseError> {
    Err(ParseError(message.into()))
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Number(f64),
    Name(String),
    Sign(char),
}

impl Token {
    fn show(&self) -> String {
        match self {
            Token::Number(n) => n.to_string(),
            Token::Name(n) => n.clone(),
            Token::Sign(c) => c.to_string(),
        }
    }
}

fn is_function(name: &str) -> bool {
    UNARY.iter().any(|f| f.0 == name)
        || BINARY.iter().any(|f| f.0 == name)
        || WAVES.iter().any(|f| f.0 == name)
}

/// What a name on its own stands for.
fn value(name: &str) -> Option<Op> {
    Some(match name {
        "x" => Op::Var(0),
        "y" => Op::Var(1),
        "z" => Op::Var(2),
        "t" => Op::Var(3),
        "r" => Op::Radius,
        "pi" => Op::Const(std::f64::consts::PI),
        "tau" => Op::Const(std::f64::consts::TAU),
        "e" => Op::Const(std::f64::consts::E),
        _ => return None,
    })
}

fn tokens(text: &str) -> Result<Vec<Token>, ParseError> {
    let c: Vec<char> = text.chars().collect();
    let digit = |i: usize| c.get(i).is_some_and(char::is_ascii_digit);
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        let start = i;
        match c[i] {
            ch if ch.is_whitespace() => i += 1,
            ch if ch.is_ascii_digit() || ch == '.' => {
                while digit(i) || c.get(i) == Some(&'.') {
                    i += 1;
                }
                // 2e3 and 2e-3 are numbers, but 2e and 2exp(x) are products.
                if matches!(c.get(i), Some('e' | 'E')) {
                    let sign = matches!(c.get(i + 1), Some('+' | '-')) as usize;
                    if digit(i + 1 + sign) {
                        i += 1 + sign;
                        while digit(i) {
                            i += 1;
                        }
                    }
                }
                let s: String = c[start..i].iter().collect();
                match s.parse() {
                    Ok(n) => out.push(Token::Number(n)),
                    Err(_) => return err(format!("{s} is not a number")),
                }
            }
            ch if ch.is_ascii_alphabetic() => {
                while c.get(i).is_some_and(char::is_ascii_alphanumeric) {
                    i += 1;
                }
                let s: String = c[start..i].iter().collect::<String>().to_lowercase();
                if is_function(&s) || value(&s).is_some() {
                    out.push(Token::Name(s));
                } else if s.chars().all(|l| "xyztr".contains(l)) {
                    // xy is x times y.
                    out.extend(s.chars().map(|l| Token::Name(l.into())));
                } else {
                    return err(format!("Don't know {s}. For a product, write * or a space"));
                }
            }
            'π' => {
                out.push(Token::Name("pi".into()));
                i += 1;
            }
            '²' | '³' => {
                out.push(Token::Sign('^'));
                out.push(Token::Number(if c[i] == '²' { 2.0 } else { 3.0 }));
                i += 1;
            }
            '*' if c.get(i + 1) == Some(&'*') => {
                out.push(Token::Sign('^'));
                i += 2;
            }
            ch => {
                out.push(Token::Sign(match ch {
                    '+' | '-' | '*' | '/' | '^' | '(' | ')' | ',' => ch,
                    '−' | '–' => '-',
                    '·' | '×' => '*',
                    '÷' => '/',
                    '[' | '{' => '(',
                    ']' | '}' => ')',
                    '=' => return err("Type only the right-hand side, without ="),
                    '|' => return err("Write abs(x) instead of |x|"),
                    _ => return err(format!("Can't use {ch} here")),
                }));
                i += 1;
            }
        }
    }
    Ok(out)
}

/// Recursive descent. Each method appends the steps for what it reads.
struct Parser {
    tokens: Vec<Token>,
    next: usize,
    ops: Vec<Op>,
    nesting: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.next)
    }

    fn eat(&mut self, sign: char) -> bool {
        let found = self.peek() == Some(&Token::Sign(sign));
        self.next += found as usize;
        found
    }

    /// Appends a step, or works it out now if everything it needs is constant.
    fn emit(&mut self, op: Op) {
        let n = takes(&op);
        let at = self.ops.len() - n;
        let op = match (op, self.ops.last()) {
            (Op::Pow, Some(&Op::Const(k))) if k.fract() == 0.0 && k.abs() <= 64.0 => {
                self.ops.pop();
                Op::PowInt(k as i32)
            }
            _ => op,
        };
        let constant = n > 0 && self.ops[at..].iter().all(|o| matches!(o, Op::Const(_)));
        self.ops.push(op);
        if constant {
            let ops = self.ops.split_off(at);
            self.ops.push(Op::Const(Expr { ops }.eval([0.0; 3], 0.0)));
        }
    }

    fn sum(&mut self) -> Result<(), ParseError> {
        self.product()?;
        loop {
            let op = if self.eat('+') {
                Op::Add
            } else if self.eat('-') {
                Op::Sub
            } else {
                return Ok(());
            };
            self.product()?;
            self.emit(op);
        }
    }

    fn product(&mut self) -> Result<(), ParseError> {
        self.signed()?;
        loop {
            let op = if self.eat('/') {
                Op::Div
            } else if self.eat('*')
                || matches!(
                    self.peek(),
                    Some(Token::Number(_) | Token::Name(_) | Token::Sign('('))
                )
            {
                Op::Mul
            } else {
                return Ok(());
            };
            self.signed()?;
            self.emit(op);
        }
    }

    /// An optional leading sign, then a power. Every kind of nesting comes
    /// through here, so this is where its depth is limited.
    fn signed(&mut self) -> Result<(), ParseError> {
        self.nesting += 1;
        if self.nesting > MAX_NESTING {
            return err("This function is nested too deeply");
        }
        if self.eat('-') {
            self.signed()?;
            self.emit(Op::Neg);
        } else if self.eat('+') {
            self.signed()?;
        } else {
            self.atom()?;
            if self.eat('^') {
                self.signed()?;
                self.emit(Op::Pow);
            }
        }
        self.nesting -= 1;
        Ok(())
    }

    fn atom(&mut self) -> Result<(), ParseError> {
        let Some(token) = self.peek().cloned() else {
            return err("Something is missing at the end");
        };
        self.next += 1;
        match token {
            Token::Number(n) => self.emit(Op::Const(n)),
            Token::Name(name) => {
                if let Some(op) = value(&name) {
                    self.emit(op);
                } else {
                    self.call(&name)?;
                }
            }
            Token::Sign('(') => {
                self.sum()?;
                self.close()?;
            }
            Token::Sign(c) => return err(format!("Something is missing before {c}")),
        }
        Ok(())
    }

    fn call(&mut self, name: &str) -> Result<(), ParseError> {
        if let Some((_, usage)) = WAVES.iter().find(|f| f.0 == name) {
            return self.wave(name, usage);
        }
        let (op, two) = match UNARY.iter().position(|f| f.0 == name) {
            Some(i) => (Op::Unary(i), false),
            None => {
                let i = BINARY.iter().position(|f| f.0 == name);
                (Op::Binary(i.expect("a known function")), true)
            }
        };
        let usage = if two { "(a, b)" } else { "(…)" };
        if !self.eat('(') {
            return err(format!("Write {name}{usage}, with brackets"));
        }
        self.sum()?;
        if two {
            if !self.eat(',') {
                return err(format!("{name} takes two values: {name}{usage}"));
            }
            self.sum()?;
        }
        if self.peek() == Some(&Token::Sign(',')) {
            let count = if two { "two values" } else { "one value" };
            return err(format!("{name} takes {count}: {name}{usage}"));
        }
        self.close()?;
        self.emit(op);
        Ok(())
    }

    /// `ylm` or `hydrogen`. What is in the brackets has to be constant.
    fn wave(&mut self, name: &str, usage: &str) -> Result<(), ParseError> {
        if !self.eat('(') {
            return err(format!("Write {name}{usage}, with brackets"));
        }
        let start = self.ops.len();
        let mut given = Vec::new();
        loop {
            self.sum()?;
            match self.ops[start..] {
                [Op::Const(c)] => given.push(c),
                _ => return err(format!("In {name}{usage}, write only numbers")),
            }
            self.ops.truncate(start);
            if !self.eat(',') {
                break;
            }
        }
        self.close()?;
        let size = if name == "hydrogen" && given.len() == 4 {
            given.pop()
        } else {
            None
        };
        if given.iter().any(|c| c.fract() != 0.0 || c.abs() > 100.0) {
            return err(format!("In {name}{usage}, n, l and m are whole numbers"));
        }
        let whole: Vec<i32> = given.iter().map(|&c| c as i32).collect();
        let most = waves::MOST;
        let (op, l, m) = match (name, &whole[..]) {
            ("ylm", &[l, m]) => {
                if !(0..=most).contains(&l) {
                    return err(format!("In {name}{usage}, l goes from 0 to {most}"));
                }
                (Op::Harmonic(l, m), l, m)
            }
            ("hydrogen", &[n, l, m]) => {
                let a = size.unwrap_or(1.0);
                if !(1..=most).contains(&n) {
                    return err(format!("In {name}{usage}, n goes from 1 to {most}"));
                }
                if !(0..n).contains(&l) {
                    return err(format!("With n = {n}, l goes from 0 to {}", n - 1));
                }
                if !(0.001..=1000.0).contains(&a) {
                    return err("The Bohr radius a goes from 0.001 to 1000");
                }
                (Op::Hydrogen(n, l, m, a), l, m)
            }
            _ => return err(format!("Write {name}{usage}")),
        };
        if m.abs() > l {
            return err(format!("With l = {l}, m goes from -{l} to {l}"));
        }
        let norm = match op {
            Op::Hydrogen(n, l, m, a) => waves::hydrogen_norm(n, l, m, a),
            _ => waves::harmonic_norm(l, m),
        };
        self.emit(op);
        self.emit(Op::Const(norm));
        self.emit(Op::Mul);
        Ok(())
    }

    fn close(&mut self) -> Result<(), ParseError> {
        if self.eat(')') {
            return Ok(());
        }
        match self.peek() {
            None => err("A closing ) is missing"),
            Some(t) => err(format!("Expected ) before {}", t.show())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const P: [f64; 3] = [1.3, -0.7, 2.1];
    const T: f64 = 0.4;

    #[track_caller]
    fn same(text: &str, want: f64) {
        let got = Expr::parse(text).expect(text).eval(P, T);
        assert!((got - want).abs() < 1e-12, "{text}: {got}, not {want}");
    }

    #[test]
    fn precedence_is_the_usual_one() {
        let [x, y, z] = P;
        same("1 + 2 * 3", 7.0);
        same("8 - 3 - 2", 3.0);
        same("8 / 4 / 2", 1.0);
        same("2 ^ 3 ^ 2", 512.0);
        same("-x^2", -x * x);
        same("(-x)^2", x * x);
        same("2^-2", 0.25);
        same("x - -y", x + y);
        same("x*-y", -x * y);
        same("(x + y) * z", (x + y) * z);
        same("y^3", y.powi(3));
        same("x^2.5", x.powf(2.5));
        same("x^y", x.powf(y));
    }

    #[test]
    fn products_need_no_sign() {
        let [x, y, z] = P;
        same("2x", 2.0 * x);
        same("xy^2", x * y * y);
        same("2(x+1)(y-1)", 2.0 * (x + 1.0) * (y - 1.0));
        same("x sin(y) z", x * y.sin() * z);
        same("1/2x", 0.5 * x);
        same("2e", 2.0 * std::f64::consts::E);
        same("2e-3 + 1.5E2", 150.002);
        same("2exp(x)", 2.0 * x.exp());
        same("2 pi t", std::f64::consts::TAU * T);
    }

    #[test]
    fn names_and_pasted_signs() {
        let [x, y, z] = P;
        same("r", (x * x + y * y + z * z).sqrt());
        same("SIN(X)", x.sin());
        same("atan2(y, x)", y.atan2(x));
        same("mod(y, 1)", y.rem_euclid(1.0));
        same("max(min(x, y), z)", z);
        same("log(100) + ln(e)", 3.0);
        same("x² − y³·π", x * x - y.powi(3) * std::f64::consts::PI);
        same("x**2", x * x);
        same("step(x) + step(y) + sign(y)", 0.0);
    }

    #[test]
    fn constants_are_worked_out_once() {
        assert_eq!(Expr::parse("sin(1)^2 + 2*3").unwrap().ops.len(), 1);
        assert!(Expr::parse("x*cos(t)").unwrap().uses_time());
        assert!(!Expr::parse("tan(x)").unwrap().uses_time());
    }

    #[test]
    fn mistakes_are_explained() {
        for (text, part) in [
            ("", "Type a function"),
            ("  ", "Type a function"),
            ("x +", "missing at the end"),
            ("* x", "missing before *"),
            ("(x", "closing )"),
            ("x)", "without a matching ("),
            ("()", "missing before )"),
            ("sin x", "sin(…)"),
            ("sin(x, y)", "one value"),
            ("min(x)", "min(a, b)"),
            ("max(x, y, z)", "two values"),
            ("x, y", "comma"),
            ("foo(x)", "Don't know foo"),
            ("1.2.3", "not a number"),
            ("z = x", "without ="),
            ("|x|", "abs"),
            ("x $ y", "Can't use $"),
        ] {
            let e = Expr::parse(text).expect_err(text).0;
            assert!(e.contains(part), "{text}: {e}");
        }
    }

    #[test]
    fn extreme_text_neither_crashes_nor_overflows() {
        for deep in ["(", "-", "x^", "sin(", "x+(", "2^-"] {
            assert!(Expr::parse(&(deep.repeat(100_000) + "x")).is_err());
        }
        let nested = |n: usize| "x+(".repeat(n) + "x" + ")".repeat(n).as_str();
        for n in 0..100 {
            if let Ok(f) = Expr::parse(&nested(n)) {
                assert!((f.eval(P, T) - P[0] * (n + 1) as f64).abs() < 1e-9);
            }
        }
        // Length alone is fine.
        same(&("x".to_owned() + "+x".repeat(5000).as_str()), {
            (0..5001).fold(0.0, |s, _| s + P[0])
        });
        // Undefined values come out as not finite, which the block leaves blank.
        assert!(!Expr::parse("sqrt(y)").unwrap().eval(P, T).is_finite());
        assert!(!Expr::parse("1/(x-x)").unwrap().eval(P, T).is_finite());
    }

    #[test]
    fn harmonics_and_hydrogen() {
        let p = [0.3, -0.4, 1.2];
        let v = |text: &str| Expr::parse(text).unwrap().eval(p, 0.0);
        let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-12, "{a} {b}");
        near(v("ylm(1, 0)"), v("sqrt(3/(4pi)) z/r"));
        near(v("ylm(2, -2)"), v("sqrt(15/pi)/2 x y/r^2"));
        near(v("hydrogen(1, 0, 0)"), v("exp(-r)/sqrt(pi)"));
        near(v("hydrogen(1, 0, 0, 1/2)"), v("exp(-2r) sqrt(8/pi)"));
        near(v("2 YLM(1, 1)^2 + x"), 2.0 * v("ylm(1, 1)").powi(2) + 0.3);
        let e = |text: &str| Expr::parse(text).unwrap_err().0;
        assert_eq!(e("ylm(2, 3)"), "With l = 2, m goes from -2 to 2");
        assert_eq!(e("hydrogen(2, 2, 0)"), "With n = 2, l goes from 0 to 1");
        assert_eq!(e("ylm(x, 0)"), "In ylm(l, m), write only numbers");
        for bad in [
            "ylm",
            "ylm()",
            "ylm(1",
            "ylm(1)",
            "ylm(1, 0, 0)",
            "ylm(1.5, 0)",
            "ylm(99, 0)",
            "ylm(-1, 0)",
            "hydrogen(1, 0)",
            "hydrogen(0, 0, 0)",
            "hydrogen(1, 0, 0, 0)",
            "hydrogen(1, 0, 0, 1, 1)",
            "ylm(1/0, 0)",
            "ylm(0/0, 0)",
        ] {
            assert!(Expr::parse(bad).is_err(), "{bad}");
        }
    }
}
