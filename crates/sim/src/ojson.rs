//! Order-preserving JSON for the scenario build (`sim build-scenario`).
//!
//! `serde_json::Value` sorts object keys, while scenario files keep the
//! author's order. Here objects keep their key order and scalars keep their
//! text as written (numbers like `3.0`, string escapes), so reading a file and
//! printing it back gives the same bytes when the file uses the layout of
//! `serde_json::to_string_pretty` / `JSON.stringify(v, null, 2)` (2 spaces).

/// A JSON value. `Scalar` is the literal text of a string (with its quotes),
/// number, `true`, `false` or `null`.
#[derive(Clone, Debug, PartialEq)]
pub enum J {
    Scalar(String),
    Arr(Vec<J>),
    Obj(Vec<(String, J)>),
}

impl J {
    pub fn int(v: i64) -> J {
        J::Scalar(v.to_string())
    }

    pub fn str(s: &str) -> J {
        J::Scalar(serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into()))
    }

    pub fn hex(c: i64, r: i64) -> J {
        J::Arr(vec![J::int(c), J::int(r)])
    }

    pub fn get(&self, key: &str) -> Option<&J> {
        match self {
            J::Obj(m) => m.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// Replaces `key` in place, or appends it.
    pub fn set(&mut self, key: &str, value: J) {
        if let J::Obj(m) = self {
            match m.iter_mut().find(|(k, _)| k == key) {
                Some(slot) => slot.1 = value,
                None => m.push((key.to_owned(), value)),
            }
        }
    }

    /// Replaces `key` in place, or inserts it right after `after` (appends
    /// when `after` is missing).
    pub fn set_after(&mut self, after: &str, key: &str, value: J) {
        if let J::Obj(m) = self {
            if let Some(slot) = m.iter_mut().find(|(k, _)| k == key) {
                slot.1 = value;
                return;
            }
            let at = m
                .iter()
                .position(|(k, _)| k == after)
                .map_or(m.len(), |i| i + 1);
            m.insert(at, (key.to_owned(), value));
        }
    }

    /// Puts the keys named in `first` at the front, in that order, in this
    /// object and every object inside it; the others follow in their order.
    pub fn order(&mut self, first: &[String]) {
        match self {
            J::Obj(m) => {
                let rank = |k: &str| first.iter().position(|f| f == k).unwrap_or(first.len());
                m.sort_by_key(|(k, _)| rank(k));
                m.iter_mut().for_each(|(_, v)| v.order(first));
            }
            J::Arr(a) => a.iter_mut().for_each(|v| v.order(first)),
            J::Scalar(_) => {}
        }
    }

    pub fn remove(&mut self, key: &str) -> Option<J> {
        match self {
            J::Obj(m) => {
                let i = m.iter().position(|(k, _)| k == key)?;
                Some(m.remove(i).1)
            }
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&Vec<J>> {
        match self {
            J::Arr(a) => Some(a),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            J::Scalar(s) => s.parse().ok(),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<String> {
        match self {
            J::Scalar(s) if s.starts_with('"') => serde_json::from_str(s).ok(),
            _ => None,
        }
    }

    /// `[col, row]`.
    pub fn as_hex(&self) -> Option<(i64, i64)> {
        match self.as_array()?.as_slice() {
            [c, r] => Some((c.as_i64()?, r.as_i64()?)),
            _ => None,
        }
    }

    /// Pretty text, 2-space indent, with a final newline.
    pub fn pretty(&self) -> String {
        let mut out = String::new();
        write(self, 0, &mut out);
        out.push('\n');
        out
    }
}

fn write(v: &J, indent: usize, out: &mut String) {
    match v {
        J::Scalar(s) => out.push_str(s),
        J::Arr(a) if a.is_empty() => out.push_str("[]"),
        J::Obj(m) if m.is_empty() => out.push_str("{}"),
        J::Arr(a) => {
            out.push_str("[\n");
            for (i, x) in a.iter().enumerate() {
                pad(indent + 2, out);
                write(x, indent + 2, out);
                if i + 1 < a.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            pad(indent, out);
            out.push(']');
        }
        J::Obj(m) => {
            out.push_str("{\n");
            for (i, (k, x)) in m.iter().enumerate() {
                pad(indent + 2, out);
                out.push_str(&serde_json::to_string(k).unwrap_or_default());
                out.push_str(": ");
                write(x, indent + 2, out);
                if i + 1 < m.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            pad(indent, out);
            out.push('}');
        }
    }
}

fn pad(n: usize, out: &mut String) {
    out.extend(std::iter::repeat_n(' ', n));
}

/// Parses JSON text, keeping key order and scalar text.
pub fn parse(text: &str) -> Result<J, String> {
    let mut p = Parser {
        s: text.as_bytes(),
        i: 0,
    };
    p.ws();
    let v = p.value()?;
    p.ws();
    if p.i != p.s.len() {
        return Err(p.err("trailing characters"));
    }
    Ok(v)
}

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn err(&self, what: &str) -> String {
        let line = self.s[..self.i.min(self.s.len())]
            .iter()
            .filter(|&&b| b == b'\n')
            .count()
            + 1;
        format!("JSON line {line}: {what}")
    }

    fn ws(&mut self) {
        while self.i < self.s.len() && matches!(self.s[self.i], b' ' | b'\n' | b'\r' | b'\t') {
            self.i += 1;
        }
    }

    fn eat(&mut self, b: u8) -> Result<(), String> {
        if self.s.get(self.i) == Some(&b) {
            self.i += 1;
            Ok(())
        } else {
            Err(self.err(&format!("expected '{}'", b as char)))
        }
    }

    fn value(&mut self) -> Result<J, String> {
        match self.s.get(self.i) {
            Some(b'{') => self.object(),
            Some(b'[') => self.array(),
            Some(b'"') => Ok(J::Scalar(self.string()?)),
            Some(_) => self.literal(),
            None => Err(self.err("unexpected end")),
        }
    }

    fn object(&mut self) -> Result<J, String> {
        self.eat(b'{')?;
        let mut m = Vec::new();
        self.ws();
        if self.s.get(self.i) == Some(&b'}') {
            self.i += 1;
            return Ok(J::Obj(m));
        }
        loop {
            self.ws();
            let raw = self.string()?;
            let key: String = serde_json::from_str(&raw).map_err(|e| self.err(&e.to_string()))?;
            self.ws();
            self.eat(b':')?;
            self.ws();
            let v = self.value()?;
            m.push((key, v));
            self.ws();
            match self.s.get(self.i) {
                Some(b',') => self.i += 1,
                Some(b'}') => {
                    self.i += 1;
                    return Ok(J::Obj(m));
                }
                _ => return Err(self.err("expected ',' or '}'")),
            }
        }
    }

    fn array(&mut self) -> Result<J, String> {
        self.eat(b'[')?;
        let mut a = Vec::new();
        self.ws();
        if self.s.get(self.i) == Some(&b']') {
            self.i += 1;
            return Ok(J::Arr(a));
        }
        loop {
            self.ws();
            a.push(self.value()?);
            self.ws();
            match self.s.get(self.i) {
                Some(b',') => self.i += 1,
                Some(b']') => {
                    self.i += 1;
                    return Ok(J::Arr(a));
                }
                _ => return Err(self.err("expected ',' or ']'")),
            }
        }
    }

    /// The raw text of a string literal, quotes included.
    fn string(&mut self) -> Result<String, String> {
        let start = self.i;
        self.eat(b'"')?;
        while let Some(&b) = self.s.get(self.i) {
            self.i += 1;
            match b {
                b'\\' => self.i += 1,
                b'"' => return self.text(start),
                _ => {}
            }
        }
        Err(self.err("unterminated string"))
    }

    fn literal(&mut self) -> Result<J, String> {
        let start = self.i;
        while self.i < self.s.len()
            && !matches!(
                self.s[self.i],
                b',' | b']' | b'}' | b' ' | b'\n' | b'\r' | b'\t'
            )
        {
            self.i += 1;
        }
        let raw = self.text(start)?;
        // Validate the literal (number, true, false, null).
        serde_json::from_str::<serde_json::Value>(&raw)
            .ok()
            .filter(|v| !v.is_string() && !v.is_array() && !v.is_object())
            .ok_or_else(|| self.err(&format!("bad literal {raw}")))?;
        Ok(J::Scalar(raw))
    }

    fn text(&self, start: usize) -> Result<String, String> {
        std::str::from_utf8(&self.s[start..self.i])
            .map(str::to_owned)
            .map_err(|_| self.err("invalid UTF-8"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_key_order_and_number_text() {
        let text = "{\n  \"b\": 3.0,\n  \"a\": [\n    1,\n    \"x\\\"y\"\n  ],\n  \"e\": [],\n  \"o\": {}\n}\n";
        let v = parse(text).expect("parse");
        assert_eq!(v.pretty(), text);
        assert_eq!(v.get("a").and_then(|a| a.as_array()).map(Vec::len), Some(2));
        assert_eq!(
            v.get("a")
                .and_then(|a| a.as_array())
                .and_then(|a| a[1].as_str()),
            Some("x\"y".to_owned())
        );
    }

    #[test]
    fn set_after_inserts_behind_the_key() {
        let mut v = parse("{\"a\": 1, \"c\": 3}").expect("parse");
        v.set_after("a", "b", J::int(2));
        v.set_after("a", "c", J::int(4));
        assert_eq!(v.pretty(), "{\n  \"a\": 1,\n  \"b\": 2,\n  \"c\": 4\n}\n");
        assert!(parse("{\"a\": 1,}").is_err());
        assert!(parse("[1, 2] x").is_err());
    }
}
