//! A small JSON reader and writer. Object order is kept and duplicate keys are errors.

#[derive(Clone, Debug, PartialEq)]
pub enum J {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<J>),
    Obj(Vec<(String, J)>),
}

impl J {
    pub fn get(&self, key: &str) -> Option<&J> {
        match self {
            J::Obj(o) => o.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn num(&self) -> Option<f64> {
        if let J::Num(n) = self { Some(*n) } else { None }
    }
    pub fn str(&self) -> Option<&str> {
        if let J::Str(s) = self { Some(s) } else { None }
    }
    pub fn arr(&self) -> Option<&[J]> {
        if let J::Arr(a) = self { Some(a) } else { None }
    }
    pub fn kind(&self) -> &'static str {
        match self {
            J::Null => "null",
            J::Bool(_) => "true/false",
            J::Num(_) => "a number",
            J::Str(_) => "text",
            J::Arr(_) => "a list",
            J::Obj(_) => "an object",
        }
    }
    pub fn obj(items: Vec<(&str, J)>) -> J {
        J::Obj(items.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
    }
    pub fn s(v: impl Into<String>) -> J {
        J::Str(v.into())
    }
    pub fn n(v: impl Into<f64>) -> J {
        J::Num(v.into())
    }
    pub fn nums(v: &[f64]) -> J {
        J::Arr(v.iter().map(|x| J::Num(*x)).collect())
    }
    pub fn strs<S: AsRef<str>>(v: &[S]) -> J {
        J::Arr(v.iter().map(|x| J::s(x.as_ref())).collect())
    }

    /// For reports: numbers are rounded to 3 decimals.
    pub fn write(&self) -> String {
        let mut out = String::new();
        self.emit(&mut out, true);
        out
    }

    /// Numbers in full.
    pub fn write_exact(&self) -> String {
        let mut out = String::new();
        self.emit(&mut out, false);
        out
    }

    fn emit(&self, out: &mut String, short: bool) {
        match self {
            J::Null => out.push_str("null"),
            J::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            J::Num(n) => {
                if !n.is_finite() {
                    out.push_str("null");
                    return;
                }
                let r = if short { (n * 1000.0).round() / 1000.0 } else { *n };
                out.push_str(&(if r == 0.0 { 0.0 } else { r }).to_string());
            }
            J::Str(s) => {
                out.push('"');
                for c in s.chars() {
                    match c {
                        '"' => out.push_str("\\\""),
                        '\\' => out.push_str("\\\\"),
                        '\n' => out.push_str("\\n"),
                        c if (c as u32) < 32 => out.push_str(&format!("\\u{:04x}", c as u32)),
                        c => out.push(c),
                    }
                }
                out.push('"');
            }
            J::Arr(a) => {
                out.push('[');
                for (i, v) in a.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    v.emit(out, short);
                }
                out.push(']');
            }
            J::Obj(o) => {
                out.push('{');
                for (i, (k, v)) in o.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    J::s(k.as_str()).emit(out, short);
                    out.push(':');
                    v.emit(out, short);
                }
                out.push('}');
            }
        }
    }
}

struct Reader<'a> {
    s: &'a [u8],
    i: usize,
    depth: usize,
}

pub fn parse(text: &str) -> Result<J, String> {
    let mut r = Reader { s: text.as_bytes(), i: 0, depth: 0 };
    let v = r.value()?;
    r.space();
    if r.i < r.s.len() {
        return r.fail("extra text after the end of the JSON");
    }
    Ok(v)
}

impl Reader<'_> {
    fn fail<T>(&self, msg: &str) -> Result<T, String> {
        let before = &self.s[..self.i.min(self.s.len())];
        let line = before.iter().filter(|c| **c == b'\n').count() + 1;
        let col = before.iter().rev().take_while(|c| **c != b'\n').count() + 1;
        Err(format!("line {line}, column {col}: {msg}"))
    }

    fn space(&mut self) {
        while self.i < self.s.len() && self.s[self.i].is_ascii_whitespace() {
            self.i += 1;
        }
    }

    fn peek(&self) -> u8 {
        *self.s.get(self.i).unwrap_or(&0)
    }

    fn value(&mut self) -> Result<J, String> {
        self.space();
        if self.depth > 100 {
            return self.fail("nested too deeply");
        }
        match self.peek() {
            b'{' => {
                self.i += 1;
                self.depth += 1;
                let mut items: Vec<(String, J)> = vec![];
                self.space();
                if self.peek() == b'}' {
                    self.i += 1;
                    self.depth -= 1;
                    return Ok(J::Obj(items));
                }
                loop {
                    self.space();
                    if self.peek() != b'"' {
                        return self.fail("expected a field name in double quotes");
                    }
                    let k = self.string()?;
                    if items.iter().any(|(e, _)| *e == k) {
                        return self.fail(&format!("field \"{k}\" appears twice in the same object"));
                    }
                    self.space();
                    if self.peek() != b':' {
                        return self.fail(&format!("expected ':' after \"{k}\""));
                    }
                    self.i += 1;
                    let v = self.value()?;
                    items.push((k, v));
                    if self.end_or_comma(b'}')? {
                        return Ok(J::Obj(items));
                    }
                }
            }
            b'[' => {
                self.i += 1;
                self.depth += 1;
                let mut items = vec![];
                self.space();
                if self.peek() == b']' {
                    self.i += 1;
                    self.depth -= 1;
                    return Ok(J::Arr(items));
                }
                loop {
                    items.push(self.value()?);
                    if self.end_or_comma(b']')? {
                        return Ok(J::Arr(items));
                    }
                }
            }
            b'"' => Ok(J::Str(self.string()?)),
            b'-' | b'0'..=b'9' => {
                let start = self.i;
                while matches!(self.peek(), b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9') {
                    self.i += 1;
                }
                let t = std::str::from_utf8(&self.s[start..self.i]).unwrap_or("");
                match t.parse::<f64>() {
                    Ok(n) if n.is_finite() => Ok(J::Num(n)),
                    _ => self.fail(&format!("\"{t}\" is not a number")),
                }
            }
            0 => self.fail("the JSON ends too early"),
            _ => {
                for (w, v) in [("true", J::Bool(true)), ("false", J::Bool(false)), ("null", J::Null)] {
                    if self.s[self.i..].starts_with(w.as_bytes()) {
                        self.i += w.len();
                        return Ok(v);
                    }
                }
                self.fail("expected a value (sums like 10+5 and comments are not JSON)")
            }
        }
    }

    fn end_or_comma(&mut self, end: u8) -> Result<bool, String> {
        self.space();
        let c = self.peek();
        if c == end {
            self.i += 1;
            self.depth -= 1;
            return Ok(true);
        }
        if c != b',' {
            return self.fail(&format!("expected ',' or '{}'", end as char));
        }
        self.i += 1;
        self.space();
        if self.peek() == end {
            return self.fail("remove the comma before the closing bracket");
        }
        Ok(false)
    }

    fn string(&mut self) -> Result<String, String> {
        self.i += 1;
        let mut out: Vec<u8> = vec![];
        loop {
            match self.peek() {
                0 if self.i >= self.s.len() => return self.fail("text is missing its closing quote"),
                b'"' => {
                    self.i += 1;
                    return Ok(String::from_utf8_lossy(&out).into_owned());
                }
                b'\\' => {
                    self.i += 1;
                    let c = match self.peek() {
                        b'n' => '\n',
                        b't' => '\t',
                        b'r' => '\r',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        c @ (b'"' | b'\\' | b'/') => c as char,
                        b'u' => {
                            let hex = self.s.get(self.i + 1..self.i + 5).and_then(|h| std::str::from_utf8(h).ok());
                            match hex.and_then(|h| u32::from_str_radix(h, 16).ok()) {
                                Some(v) => {
                                    self.i += 4;
                                    char::from_u32(v).unwrap_or('\u{fffd}')
                                }
                                None => return self.fail("bad \\u escape"),
                            }
                        }
                        _ => return self.fail("unknown escape in text"),
                    };
                    self.i += 1;
                    out.extend(c.to_string().bytes());
                }
                c => {
                    out.push(c);
                    self.i += 1;
                }
            }
        }
    }
}
