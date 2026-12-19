//! Small self-contained expression evaluator for calculator-style queries.

#[allow(clippy::float_cmp)]
fn is_zero(value: f64) -> bool {
    value == 0.0
}

fn is_math_query(expression: &str) -> bool {
    expression
        .chars()
        .any(|c| matches!(c, '+' | '-' | '*' | '/' | '%' | '^'))
        || ["sqrt", "abs", "round", "floor", "ceil"]
            .iter()
            .any(|&name| expression.contains(name))
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            bytes: input.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.bytes.get(self.pos).copied()
    }

    fn finish(mut self) -> Option<f64> {
        let value = self.expr()?;
        if self.peek().is_some() {
            return None;
        }
        Some(value)
    }

    fn expr(&mut self) -> Option<f64> {
        let mut value = self.term()?;
        loop {
            match self.peek() {
                Some(b'+') => {
                    self.pos += 1;
                    value += self.term()?;
                }
                Some(b'-') => {
                    self.pos += 1;
                    value -= self.term()?;
                }
                _ => return Some(value),
            }
        }
    }

    fn term(&mut self) -> Option<f64> {
        let mut value = self.unary()?;
        loop {
            match self.peek() {
                Some(b'*') => {
                    self.pos += 1;
                    value *= self.unary()?;
                }
                Some(b'/') => {
                    self.pos += 1;
                    let rhs = self.unary()?;
                    if is_zero(rhs) {
                        return None;
                    }
                    value /= rhs;
                }
                Some(b'%') => {
                    self.pos += 1;
                    let rhs = self.unary()?;
                    if is_zero(rhs) {
                        return None;
                    }
                    value %= rhs;
                }
                _ => return Some(value),
            }
        }
    }

    fn unary(&mut self) -> Option<f64> {
        match self.peek() {
            Some(b'+') => {
                self.pos += 1;
                self.unary()
            }
            Some(b'-') => {
                self.pos += 1;
                self.unary().map(|value| -value)
            }
            _ => self.power(),
        }
    }

    fn power(&mut self) -> Option<f64> {
        let base = self.primary()?;
        if self.peek() == Some(b'^') {
            self.pos += 1;
            let exponent = self.unary()?;
            return Some(base.powf(exponent));
        }
        Some(base)
    }

    fn primary(&mut self) -> Option<f64> {
        match self.peek()? {
            b'(' => {
                self.pos += 1;
                let value = self.expr()?;
                if self.peek() != Some(b')') {
                    return None;
                }
                self.pos += 1;
                Some(value)
            }
            b'.' | b'0'..=b'9' => self.number(),
            c if c.is_ascii_alphabetic() => self.identifier(),
            _ => None,
        }
    }

    fn number(&mut self) -> Option<f64> {
        self.skip_ws();
        let start = self.pos;
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
            self.pos += 1;
        }
        if self.pos < self.bytes.len() && self.bytes[self.pos] == b'.' {
            self.pos += 1;
            while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
                self.pos += 1;
            }
        }

        let mut end = self.pos;
        if end > start && self.bytes[end - 1] == b'.' {
            end -= 1;
        }
        if end == start {
            return None;
        }
        std::str::from_utf8(&self.bytes[start..end])
            .ok()?
            .parse::<f64>()
            .ok()
    }

    fn identifier(&mut self) -> Option<f64> {
        self.skip_ws();
        let start = self.pos;
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_alphabetic() {
            self.pos += 1;
        }
        let name = std::str::from_utf8(&self.bytes[start..self.pos]).ok()?;
        match name {
            "pi" => Some(std::f64::consts::PI),
            "e" => Some(std::f64::consts::E),
            "sqrt" | "abs" | "round" | "floor" | "ceil" => self.function(name),
            _ => None,
        }
    }

    fn function(&mut self, name: &str) -> Option<f64> {
        if self.peek() != Some(b'(') {
            return None;
        }
        self.pos += 1;
        let arg = self.expr()?;
        if self.peek() != Some(b')') {
            return None;
        }
        self.pos += 1;

        match name {
            "sqrt" => {
                if arg >= 0.0 {
                    Some(arg.sqrt())
                } else {
                    None
                }
            }
            "abs" => Some(arg.abs()),
            "round" => Some(arg.round()),
            "floor" => Some(arg.floor()),
            "ceil" => Some(arg.ceil()),
            _ => None,
        }
    }
}

fn format_result(value: f64) -> Option<String> {
    if !value.is_finite() {
        return None;
    }
    let formatted = format!("{value:.6}");
    let trimmed = formatted.trim_end_matches('0').trim_end_matches('.');
    if trimmed.is_empty() || trimmed == "-0" {
        Some("0".to_string())
    } else {
        Some(trimmed.to_string())
    }
}

/// Evaluate a calculator query.
///
/// Queries starting with `=` are always treated as math. Other queries are
/// evaluated only when they contain an operator or a known function and parse
/// completely as a valid expression.
#[must_use]
pub fn evaluate_calc(query: &str) -> Option<String> {
    let trimmed = query.trim();
    let (expression, forced) = match trimmed.strip_prefix('=') {
        Some(rest) => (rest, true),
        None => (trimmed, false),
    };

    if !forced && !is_math_query(expression) {
        return None;
    }

    let value = Parser::new(expression).finish()?;
    format_result(value)
}

#[cfg(test)]
mod tests {
    use super::evaluate_calc;

    #[test]
    fn arithmetic() {
        assert_eq!(evaluate_calc("2 + 3 * 4").as_deref(), Some("14"));
        assert_eq!(evaluate_calc("10 - 3 - 2").as_deref(), Some("5"));
        assert_eq!(evaluate_calc("8 / 2 / 2").as_deref(), Some("2"));
        assert_eq!(evaluate_calc("10 % 3").as_deref(), Some("1"));
        assert_eq!(evaluate_calc("=3/2").as_deref(), Some("1.5"));
    }

    #[test]
    fn precedence_and_parentheses() {
        assert_eq!(evaluate_calc("(2 + 3) * 4").as_deref(), Some("20"));
        assert_eq!(evaluate_calc("=1 + 2 * 3 - 4 / 2").as_deref(), Some("5"));
        assert_eq!(evaluate_calc("=((1 + 2) * (3 + 4))").as_deref(), Some("21"));
    }

    #[test]
    fn power() {
        assert_eq!(evaluate_calc("2^10").as_deref(), Some("1024"));
        assert_eq!(evaluate_calc("2^3^2").as_deref(), Some("512"));
        assert_eq!(evaluate_calc("-2^2").as_deref(), Some("-4"));
        assert_eq!(evaluate_calc("2^-2").as_deref(), Some("0.25"));
        assert_eq!(evaluate_calc("(-2)^2").as_deref(), Some("4"));
    }

    #[test]
    fn functions() {
        assert_eq!(evaluate_calc("sqrt(16)").as_deref(), Some("4"));
        assert_eq!(evaluate_calc("abs(-7.5)").as_deref(), Some("7.5"));
        assert_eq!(evaluate_calc("round(2.49)").as_deref(), Some("2"));
        assert_eq!(evaluate_calc("round(2.5)").as_deref(), Some("3"));
        assert_eq!(evaluate_calc("floor(-2.1)").as_deref(), Some("-3"));
        assert_eq!(evaluate_calc("ceil(-2.9)").as_deref(), Some("-2"));
        assert_eq!(evaluate_calc("=sqrt(9) + abs(-1)").as_deref(), Some("4"));
    }

    #[test]
    fn constants() {
        assert_eq!(evaluate_calc("=pi").as_deref(), Some("3.141593"));
        assert_eq!(evaluate_calc("=e").as_deref(), Some("2.718282"));
        assert_eq!(evaluate_calc("pi * 2").as_deref(), Some("6.283185"));
    }

    #[test]
    fn clean_decimal_output() {
        assert_eq!(evaluate_calc("=1.0").as_deref(), Some("1"));
        assert_eq!(evaluate_calc("=-0.0").as_deref(), Some("0"));
        assert_eq!(evaluate_calc("=0.1 + 0.2").as_deref(), Some("0.3"));
        assert_eq!(evaluate_calc("=1/3").as_deref(), Some("0.333333"));
    }

    #[test]
    fn invalid_input() {
        assert_eq!(evaluate_calc("hello world"), None);
        assert_eq!(evaluate_calc("42"), None);
        assert_eq!(evaluate_calc("=hello"), None);
        assert_eq!(evaluate_calc(""), None);
        assert_eq!(evaluate_calc("="), None);
        assert_eq!(evaluate_calc("2 +"), None);
        assert_eq!(evaluate_calc("(2 + 3"), None);
        assert_eq!(evaluate_calc("2 + 3)"), None);
        assert_eq!(evaluate_calc("foo(2)"), None);
        assert_eq!(evaluate_calc("sqrt 9"), None);
    }

    #[test]
    fn rejected_math() {
        assert_eq!(evaluate_calc("1 / 0"), None);
        assert_eq!(evaluate_calc("5 % 0"), None);
        assert_eq!(evaluate_calc("1 / (3 - 3)"), None);
        assert_eq!(evaluate_calc("sqrt(-4)"), None);
        assert_eq!(evaluate_calc("(-1)^0.5"), None);
        assert_eq!(evaluate_calc("=9^9^9"), None);
    }
}
