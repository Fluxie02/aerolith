//! The launcher's calculator: `+ - * / % ^`, parentheses and decimals.

const MAX_LEN: usize = 100;

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
    depth: u32,
}

impl Parser<'_> {
    fn peek(&mut self) -> Option<u8> {
        while self.s.get(self.i) == Some(&b' ') {
            self.i += 1;
        }
        self.s.get(self.i).copied()
    }
    fn eat(&mut self, c: u8) -> bool {
        let found = self.peek() == Some(c);
        if found {
            self.i += 1;
        }
        found
    }
    fn expr(&mut self) -> Option<f64> {
        let mut v = self.term()?;
        loop {
            if self.eat(b'+') {
                v += self.term()?;
            } else if self.eat(b'-') {
                v -= self.term()?;
            } else {
                return Some(v);
            }
        }
    }
    fn term(&mut self) -> Option<f64> {
        let mut v = self.unary()?;
        loop {
            if self.eat(b'*') || self.eat(b'x') {
                v *= self.unary()?;
            } else if self.eat(b'/') {
                v /= self.unary()?;
            } else if self.eat(b'%') {
                v %= self.unary()?;
            } else {
                return Some(v);
            }
        }
    }
    fn unary(&mut self) -> Option<f64> {
        self.depth += 1;
        if self.depth > 40 {
            return None;
        }
        let v = if self.eat(b'-') {
            -self.unary()?
        } else if self.eat(b'+') {
            self.unary()?
        } else {
            let base = self.atom()?;
            if self.eat(b'^') {
                base.powf(self.unary()?)
            } else {
                base
            }
        };
        self.depth -= 1;
        Some(v)
    }
    fn atom(&mut self) -> Option<f64> {
        if self.eat(b'(') {
            let v = self.expr()?;
            return self.eat(b')').then_some(v);
        }
        self.peek()?;
        let start = self.i;
        while self
            .s
            .get(self.i)
            .is_some_and(|c| c.is_ascii_digit() || *c == b'.' || *c == b',')
        {
            self.i += 1;
        }
        std::str::from_utf8(&self.s[start..self.i])
            .ok()?
            .replace(',', ".")
            .parse()
            .ok()
    }
}

/// The result as text, `None` when the query is not arithmetic.
pub fn calculate(query: &str) -> Option<String> {
    let q = query
        .trim()
        .trim_start_matches('=')
        .trim_end_matches('=')
        .trim();
    let has_digit = q.bytes().any(|c| c.is_ascii_digit());
    let has_op = q.bytes().skip(1).any(|c| b"+-*/%^x(".contains(&c));
    if !has_digit || !has_op || q.len() > MAX_LEN {
        return None;
    }
    let mut p = Parser {
        s: q.as_bytes(),
        i: 0,
        depth: 0,
    };
    let v = p.expr()?;
    if p.peek().is_some() || !v.is_finite() {
        return None;
    }
    Some(format_number(v))
}

fn format_number(v: f64) -> String {
    if v == v.trunc() && v.abs() < 1e15 {
        return format!("{}", v as i64);
    }
    if v.abs() >= 1e15 || v.abs() < 1e-9 {
        return format!("{v:e}");
    }
    let s = format!("{v:.10}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arithmetic() {
        for (q, r) in [
            ("2+2", "4"),
            ("2 + 3 * 4", "14"),
            ("(2+3)*4", "20"),
            ("10/4", "2.5"),
            ("2^3^2", "512"),
            ("-3+1", "-2"),
            ("0.1+0.2", "0.3"),
            ("3x4", "12"),
            ("7%3=", "1"),
        ] {
            assert_eq!(calculate(q).as_deref(), Some(r), "{q}");
        }
    }

    #[test]
    fn not_arithmetic() {
        for q in ["42", "firefox", "1/0", "2+", "((1)", "a+1", "-5", ""] {
            assert_eq!(calculate(q), None, "{q}");
        }
        let deep = "(".repeat(90) + "1+1";
        assert_eq!(calculate(&deep), None);
        assert_eq!(calculate(&"-".repeat(99)), None);
    }
}
