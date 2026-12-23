//! The small language of expression animations, such as
//! `Vector2(p.x - g.Size.X / 2, 0)`.

/// Up to four components and how many of them count.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Value {
    pub v: [f32; 4],
    pub n: usize,
}

impl Value {
    pub fn scalar(x: f32) -> Self {
        Self { v: [x, 0.0, 0.0, 0.0], n: 1 }
    }
}

#[derive(Debug)]
pub enum Node {
    Number(f32),
    /// A parameter, with the property path below it.
    Name(String, String),
    Neg(Box<Node>),
    Bin(char, Box<Node>, Box<Node>),
    Call(String, Vec<Node>),
}

pub fn parse(text: &str) -> Node {
    let chars: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
    sum(&chars, &mut 0)
}

fn eat(c: &[char], at: &mut usize, want: char) -> bool {
    let found = c.get(*at) == Some(&want);
    *at += found as usize;
    found
}

fn sum(c: &[char], at: &mut usize) -> Node {
    let mut left = product(c, at);
    while let Some(&op @ ('+' | '-')) = c.get(*at) {
        *at += 1;
        left = Node::Bin(op, left.into(), product(c, at).into());
    }
    left
}

fn product(c: &[char], at: &mut usize) -> Node {
    let mut left = atom(c, at);
    while let Some(&op @ ('*' | '/')) = c.get(*at) {
        *at += 1;
        left = Node::Bin(op, left.into(), atom(c, at).into());
    }
    left
}

fn atom(c: &[char], at: &mut usize) -> Node {
    if eat(c, at, '-') {
        return Node::Neg(atom(c, at).into());
    }
    if eat(c, at, '(') {
        let inner = sum(c, at);
        eat(c, at, ')');
        return inner;
    }
    let start = *at;
    while c.get(*at).is_some_and(|c| c.is_alphanumeric() || *c == '.' || *c == '_') {
        *at += 1;
    }
    let word: String = c[start..*at].iter().collect();
    if let Ok(number) = word.parse() {
        return Node::Number(number);
    }
    if eat(c, at, '(') {
        let mut args = vec![sum(c, at)];
        while eat(c, at, ',') {
            args.push(sum(c, at));
        }
        eat(c, at, ')');
        return Node::Call(word, args);
    }
    let (name, path) = match word.strip_prefix("this.Target.") {
        Some(path) => ("this", path),
        None => word.split_once('.').unwrap_or((&word, "")),
    };
    Node::Name(name.into(), path.into())
}

impl Node {
    /// `look` gives the value of a name and the path below it.
    pub fn eval(&self, look: &dyn Fn(&str, &str) -> Value) -> Value {
        match self {
            Node::Number(x) => Value::scalar(*x),
            Node::Name(name, path) => look(name, path),
            Node::Neg(a) => {
                let mut a = a.eval(look);
                a.v = a.v.map(|x| -x);
                a
            }
            Node::Bin(op, a, b) => {
                let (a, b) = (a.eval(look), b.eval(look));
                let pick = |x: Value, i: usize| if x.n == 1 { x.v[0] } else { x.v[i] };
                let v = std::array::from_fn(|i| {
                    let (x, y) = (pick(a, i), pick(b, i));
                    match op {
                        '+' => x + y,
                        '-' => x - y,
                        '*' => x * y,
                        _ if y == 0.0 => 0.0,
                        _ => x / y,
                    }
                });
                Value { v, n: a.n.max(b.n) }
            }
            Node::Call(name, args) => {
                let a: Vec<f32> = args.iter().map(|a| a.eval(look).v[0]).collect();
                let get = |i: usize| a.get(i).copied().unwrap_or(0.0);
                match name.as_str() {
                    "Min" => Value::scalar(get(0).min(get(1))),
                    "Max" => Value::scalar(get(0).max(get(1))),
                    "Clamp" => Value::scalar(get(0).max(get(1)).min(get(2))),
                    _ => Value { v: [get(0), get(1), get(2), get(3)], n: a.len().min(4) },
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_expressions_the_views_use() {
        let look = |name: &str, path: &str| match (name, path) {
            ("p", "x") => Value::scalar(100.0),
            ("g", "Size.X") => Value::scalar(40.0),
            ("this", "Size.Y") => Value::scalar(4.0),
            ("h", "") => Value::scalar(20.0),
            _ => Value::scalar(-1.0),
        };
        let v = parse("Vector2(p.x - g.Size.X / 2, 0)").eval(&look);
        assert_eq!((v.v[0], v.v[1], v.n), (80.0, 0.0, 2));
        assert_eq!(parse("Clamp((h - this.Target.Size.Y) / 2, 0, 5)").eval(&look).v[0], 5.0);
        assert_eq!(parse("Min(g.Size.X / 2, 3) * -1").eval(&look).v[0], -3.0);
    }
}
