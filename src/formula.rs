//! Small sums inside JSON text, like "17 / 2 + gap". Angles are in degrees.

use crate::scene::nearest;

const FUNCTIONS: [&str; 10] = ["sqrt", "sin", "cos", "tan", "asin", "acos", "atan", "abs", "min", "max"];

pub fn name_ok(n: &str) -> bool {
    let mut c = n.chars();
    c.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && c.all(|c| c.is_ascii_alphanumeric() || c == '_')
        && n != "pi"
        && !FUNCTIONS.contains(&n)
}

pub fn eval(text: &str, vars: &[(String, f64)]) -> Result<f64, String> {
    let mut r = Reader { s: text.as_bytes(), i: 0, vars, deep: 0 };
    let v = r.sum()?;
    if r.peek() != 0 {
        return Err(format!("did not expect \"{}\"", String::from_utf8_lossy(&r.s[r.i..])));
    }
    if v.is_finite() { Ok(v) } else { Err("it does not give a number".into()) }
}

struct Reader<'a> {
    s: &'a [u8],
    i: usize,
    vars: &'a [(String, f64)],
    deep: usize,
}

impl Reader<'_> {
    /// The next character after any spaces, or 0 at the end.
    fn peek(&mut self) -> u8 {
        while self.s.get(self.i).is_some_and(|c| c.is_ascii_whitespace()) {
            self.i += 1;
        }
        self.s.get(self.i).copied().unwrap_or(0)
    }

    fn take(&mut self, c: u8) -> bool {
        let hit = self.peek() == c;
        self.i += hit as usize;
        hit
    }

    fn sum(&mut self) -> Result<f64, String> {
        let mut v = self.product()?;
        loop {
            if self.take(b'+') {
                v += self.product()?;
            } else if self.take(b'-') {
                v -= self.product()?;
            } else {
                return Ok(v);
            }
        }
    }

    fn product(&mut self) -> Result<f64, String> {
        let mut v = self.signed()?;
        loop {
            if self.take(b'*') {
                v *= self.signed()?;
            } else if self.take(b'/') {
                v /= self.signed()?;
            } else {
                return Ok(v);
            }
        }
    }

    fn signed(&mut self) -> Result<f64, String> {
        self.deep += 1;
        if self.deep > 100 {
            return Err("it is nested too deeply".into());
        }
        let v = if self.take(b'-') {
            -self.signed()?
        } else if self.take(b'+') {
            self.signed()?
        } else {
            let base = self.atom()?;
            let star = self.peek() == b'*' && self.s.get(self.i + 1) == Some(&b'*');
            if star {
                self.i += 2;
            }
            if star || self.take(b'^') { base.powf(self.signed()?) } else { base }
        };
        self.deep -= 1;
        Ok(v)
    }

    fn atom(&mut self) -> Result<f64, String> {
        if self.take(b'(') {
            let v = self.sum()?;
            return if self.take(b')') { Ok(v) } else { Err("a \")\" is missing".into()) };
        }
        let from = {
            self.peek();
            self.i
        };
        let first = self.peek();
        if first.is_ascii_digit() || first == b'.' {
            while self.s.get(self.i).is_some_and(|c| c.is_ascii_digit() || *c == b'.') {
                self.i += 1;
            }
            let t = String::from_utf8_lossy(&self.s[from..self.i]);
            return t.parse().map_err(|_| format!("\"{t}\" is not a number"));
        }
        if !(first.is_ascii_alphabetic() || first == b'_') {
            return Err(if first == 0 { "it ends too early".into() } else { format!("did not expect \"{}\"", String::from_utf8_lossy(&self.s[from..])) });
        }
        while self.s.get(self.i).is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_') {
            self.i += 1;
        }
        let name = String::from_utf8_lossy(&self.s[from..self.i]).into_owned();
        if let Some((_, v)) = self.vars.iter().find(|v| v.0 == name) {
            return Ok(*v);
        }
        if name == "pi" {
            return Ok(std::f64::consts::PI);
        }
        if !FUNCTIONS.contains(&name.as_str()) {
            let known = self.vars.iter().map(|v| v.0.as_str()).chain(FUNCTIONS);
            let hint = nearest(&name, known).map_or(String::new(), |n| format!(", did you mean \"{n}\"?"));
            return Err(format!("unknown name \"{name}\"{hint}"));
        }
        if !self.take(b'(') {
            return Err(format!("\"{name}\" needs brackets after it"));
        }
        let mut a = vec![self.sum()?];
        while self.take(b',') {
            a.push(self.sum()?);
        }
        if !self.take(b')') {
            return Err("a \")\" is missing".into());
        }
        let many = name == "min" || name == "max";
        if !many && a.len() != 1 {
            return Err(format!("\"{name}\" takes one value"));
        }
        let x = a[0];
        Ok(match name.as_str() {
            "sqrt" => x.sqrt(),
            "sin" => x.to_radians().sin(),
            "cos" => x.to_radians().cos(),
            "tan" => x.to_radians().tan(),
            "asin" => x.asin().to_degrees(),
            "acos" => x.acos().to_degrees(),
            "atan" => x.atan().to_degrees(),
            "abs" => x.abs(),
            "min" => a.into_iter().fold(f64::INFINITY, f64::min),
            _ => a.into_iter().fold(f64::NEG_INFINITY, f64::max),
        })
    }
}
