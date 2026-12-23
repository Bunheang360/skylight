//! The small formula language of expression animations, such as
//! `Vector2(p.x - b.Size.X / 2, -p.up)`.

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Number(f32),
    /// A name with its parts, such as `b.Size.X`.
    Name(Vec<String>),
    Call(String, Vec<Expr>),
    Negate(Box<Expr>),
    Binary(u8, Box<Expr>, Box<Expr>),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Out {
    One(f32),
    Two([f32; 2]),
    Three([f32; 3]),
}

impl Out {
    pub fn one(self) -> f32 {
        match self {
            Out::One(v) => v,
            Out::Two(v) => v[0],
            Out::Three(v) => v[0],
        }
    }
}

struct Reader<'a> {
    text: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn peek(&mut self) -> Option<u8> {
        while self.text.get(self.at).is_some_and(u8::is_ascii_whitespace) {
            self.at += 1;
        }
        self.text.get(self.at).copied()
    }

    fn eat(&mut self, c: u8) -> bool {
        let found = self.peek() == Some(c);
        self.at += found as usize;
        found
    }

    fn sum(&mut self) -> Option<Expr> {
        let mut left = self.product()?;
        while let Some(op @ (b'+' | b'-')) = self.peek() {
            self.at += 1;
            left = Expr::Binary(op, Box::new(left), Box::new(self.product()?));
        }
        Some(left)
    }

    fn product(&mut self) -> Option<Expr> {
        let mut left = self.unary()?;
        while let Some(op @ (b'*' | b'/')) = self.peek() {
            self.at += 1;
            left = Expr::Binary(op, Box::new(left), Box::new(self.unary()?));
        }
        Some(left)
    }

    fn unary(&mut self) -> Option<Expr> {
        if self.eat(b'-') {
            return Some(Expr::Negate(Box::new(self.unary()?)));
        }
        if self.eat(b'(') {
            let inner = self.sum()?;
            return self.eat(b')').then_some(inner);
        }
        let first = self.peek()?;
        let start = self.at;
        if first.is_ascii_digit() {
            while self.text.get(self.at).is_some_and(|c| c.is_ascii_digit() || *c == b'.') {
                self.at += 1;
            }
            return std::str::from_utf8(&self.text[start..self.at]).ok()?.parse().ok().map(Expr::Number);
        }
        let mut names = vec![self.word()?];
        if self.eat(b'(') {
            let mut args = vec![self.sum()?];
            while self.eat(b',') {
                args.push(self.sum()?);
            }
            return self.eat(b')').then(|| Expr::Call(names.remove(0), args));
        }
        while self.eat(b'.') {
            names.push(self.word()?);
        }
        Some(Expr::Name(names))
    }

    fn word(&mut self) -> Option<String> {
        self.peek()?;
        let start = self.at;
        while self.text.get(self.at).is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_') {
            self.at += 1;
        }
        (self.at > start).then(|| String::from_utf8_lossy(&self.text[start..self.at]).into_owned())
    }
}

pub fn parse(text: &str) -> Option<Expr> {
    let mut r = Reader { text: text.as_bytes(), at: 0 };
    let all = r.sum()?;
    r.peek().is_none().then_some(all)
}

impl Expr {
    /// `look` gives the value of a name. None if it has none.
    pub fn eval(&self, look: &impl Fn(&[String]) -> Option<Out>) -> Option<Out> {
        Some(match self {
            Expr::Number(v) => Out::One(*v),
            Expr::Name(parts) => look(parts)?,
            Expr::Negate(of) => Out::One(-of.eval(look)?.one()),
            Expr::Binary(op, a, b) => {
                let (a, b) = (a.eval(look)?.one(), b.eval(look)?.one());
                Out::One(match op {
                    b'+' => a + b,
                    b'-' => a - b,
                    b'*' => a * b,
                    _ => a / b,
                })
            }
            Expr::Call(name, args) => {
                let v: Option<Vec<f32>> = args.iter().map(|a| Some(a.eval(look)?.one())).collect();
                match (name.as_str(), v?.as_slice()) {
                    ("Vector2", &[x, y]) => Out::Two([x, y]),
                    ("Vector3", &[x, y, z]) => Out::Three([x, y, z]),
                    ("Max", &[a, b]) => Out::One(a.max(b)),
                    ("Min", &[a, b]) => Out::One(a.min(b)),
                    ("Clamp", &[v, low, high]) => Out::One(v.max(low).min(high)),
                    _ => return None,
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(text: &str) -> Option<Out> {
        parse(text)?.eval(&|n| match n.join(".").as_str() {
            "p.x" => Some(Out::One(10.0)),
            "b.Size.X" => Some(Out::One(4.0)),
            _ => None,
        })
    }

    #[test]
    fn formulas_of_the_island_work_out() {
        assert_eq!(value("Vector2(p.x - b.Size.X / 2, -p.x)"), Some(Out::Two([8.0, -10.0])));
        assert_eq!(value("Clamp((b.Size.X - 20) / 8, 0, 1)"), Some(Out::One(0.0)));
        assert_eq!(value("- b.Size.X / 2 - 9"), Some(Out::One(-11.0)));
        assert_eq!(value("Min(Max(1, 2), 3 * (1 + 1))"), Some(Out::One(2.0)));
        assert_eq!(value("q.x"), None);
        assert!(parse("1 +").is_none() && parse("a b").is_none());
    }
}
