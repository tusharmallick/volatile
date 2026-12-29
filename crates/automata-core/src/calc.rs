//! Safe recursive-descent math calculator and date-math evaluator for Start search.

use crate::calendar::SimpleDate;

/// Result of evaluating a Start search math or date-math query.
#[derive(Debug, Clone, PartialEq)]
pub enum CalcResult {
    Number(f64),
    Date(SimpleDate),
    Days(i64),
}

impl CalcResult {
    pub fn format_compact(&self) -> String {
        match self {
            Self::Number(v) => {
                if !v.is_finite() {
                    return "Error".to_string();
                }
                if (*v - v.round()).abs() < 1e-10 && v.abs() < 1e15 {
                    format!("{}", v.round() as i64)
                } else {
                    let s = format!("{v:.6}");
                    s.trim_end_matches('0').trim_end_matches('.').to_string()
                }
            }
            Self::Date(d) => d.format_iso(),
            Self::Days(n) => {
                if *n == 1 {
                    "1 day".to_string()
                } else {
                    format!("{n} days")
                }
            }
        }
    }
}

/// Evaluates either a math expression or a date-math expression.
pub fn evaluate_query(input: &str, today: SimpleDate) -> Option<CalcResult> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(dm) = evaluate_date_math(trimmed, today) {
        return Some(dm);
    }
    evaluate(trimmed).map(CalcResult::Number)
}

/// Evaluates a pure arithmetic expression (`+ - * / % ^`, parentheses, `sqrt`,
/// `abs`, `sin`, `cos`, `tan`, `ln`, `log`, `pi`, `e`, `15% of 200`).
pub fn evaluate(expr: &str) -> Option<f64> {
    let s = expr.trim().trim_start_matches('=').trim();
    if s.is_empty() {
        return None;
    }
    // Shorthand: "15% of 200"
    let lower = s.to_ascii_lowercase();
    if let Some((pct_s, rest)) = lower.split_once("% of ") {
        let pct = evaluate(pct_s)?;
        let base = evaluate(rest)?;
        return Some(base * (pct / 100.0));
    }
    let mut parser = Parser::new(s);
    let value = parser.parse_add_sub()?;
    parser.skip_ws();
    if !parser.is_eof() || !value.is_finite() {
        return None;
    }
    Some(value)
}

/// Evaluates expressions like `"today + 14 days"`, `"2026-12-29 + 2 weeks"`,
/// or `"2027-01-15 - 2026-12-29"`.
pub fn evaluate_date_math(expr: &str, today: SimpleDate) -> Option<CalcResult> {
    let lower = expr.trim().to_ascii_lowercase();
    let (op, pos) = if let Some(p) = lower.find(" + ") {
        ('+', p)
    } else {
        let p = lower.find(" - ")?;
        ('-', p)
    };
    let lhs = lower[..pos].trim();
    let rhs = lower[pos + 3..].trim();
    let d1 = parse_date_word(lhs, today)?;
    if let Some(d2) = parse_date_word(rhs, today) {
        if op == '-' {
            return Some(CalcResult::Days(d1.days_since(d2)));
        }
        return None;
    }
    let parts: Vec<&str> = rhs.split_whitespace().collect();
    if parts.is_empty() || parts.len() > 2 {
        return None;
    }
    let amount = parts[0].parse::<i32>().ok()?;
    let unit = parts.get(1).copied().unwrap_or("days");
    let days = match unit {
        "d" | "day" | "days" => amount,
        "w" | "wk" | "week" | "weeks" => amount.checked_mul(7)?,
        "mo" | "month" | "months" => {
            return Some(CalcResult::Date(d1.add_months(if op == '+' {
                amount
            } else {
                -amount
            })));
        }
        "y" | "yr" | "year" | "years" => {
            return Some(CalcResult::Date(d1.add_months(if op == '+' {
                amount * 12
            } else {
                -amount * 12
            })));
        }
        _ => return None,
    };
    Some(CalcResult::Date(d1.add_days(if op == '+' {
        days
    } else {
        -days
    })))
}

fn parse_date_word(s: &str, today: SimpleDate) -> Option<SimpleDate> {
    match s {
        "today" => Some(today),
        "tomorrow" => Some(today.add_days(1)),
        "yesterday" => Some(today.add_days(-1)),
        other => SimpleDate::parse_iso(other),
    }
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

    fn is_eof(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn skip_ws(&mut self) {
        while let Some(b) = self.peek() {
            if b.is_ascii_whitespace() {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn parse_add_sub(&mut self) -> Option<f64> {
        let mut left = self.parse_mul_div()?;
        loop {
            self.skip_ws();
            match self.peek() {
                Some(b'+') => {
                    self.pos += 1;
                    let right = self.parse_mul_div()?;
                    left += right;
                }
                Some(b'-') => {
                    self.pos += 1;
                    let right = self.parse_mul_div()?;
                    left -= right;
                }
                _ => break,
            }
        }
        Some(left)
    }

    fn parse_mul_div(&mut self) -> Option<f64> {
        let mut left = self.parse_power()?;
        loop {
            self.skip_ws();
            match self.peek() {
                Some(b'*') => {
                    self.pos += 1;
                    let right = self.parse_power()?;
                    left *= right;
                }
                Some(b'/') => {
                    self.pos += 1;
                    let right = self.parse_power()?;
                    if right == 0.0 {
                        return None;
                    }
                    left /= right;
                }
                Some(b'%') => {
                    self.pos += 1;
                    let right = self.parse_power()?;
                    if right == 0.0 {
                        return None;
                    }
                    left %= right;
                }
                _ => break,
            }
        }
        Some(left)
    }

    fn parse_power(&mut self) -> Option<f64> {
        let base = self.parse_unary()?;
        self.skip_ws();
        if self.peek() == Some(b'^') {
            self.pos += 1;
            let exp = self.parse_power()?;
            Some(base.powf(exp))
        } else {
            Some(base)
        }
    }

    fn parse_unary(&mut self) -> Option<f64> {
        self.skip_ws();
        match self.peek() {
            Some(b'+') => {
                self.pos += 1;
                self.parse_unary()
            }
            Some(b'-') => {
                self.pos += 1;
                self.parse_unary().map(|v| -v)
            }
            _ => self.parse_postfix(),
        }
    }

    fn parse_postfix(&mut self) -> Option<f64> {
        let mut v = self.parse_primary()?;
        self.skip_ws();
        if self.peek() == Some(b'%') {
            // Treat trailing '%' as percentage only when not followed by a primary operand (so modulo works).
            let next = self.bytes.get(self.pos + 1).copied();
            if next.is_none() || matches!(next, Some(b')' | b'+' | b'-' | b'*' | b'/' | b' ')) {
                let look = self.bytes[self.pos + 1..]
                    .iter()
                    .copied()
                    .find(|b| !b.is_ascii_whitespace());
                if look.is_none() || matches!(look, Some(b')' | b'+' | b'-' | b'*' | b'/')) {
                    self.pos += 1;
                    v /= 100.0;
                }
            }
        }
        Some(v)
    }

    fn parse_primary(&mut self) -> Option<f64> {
        self.skip_ws();
        let b = self.peek()?;
        if b == b'(' {
            self.pos += 1;
            let v = self.parse_add_sub()?;
            self.skip_ws();
            if self.peek() != Some(b')') {
                return None;
            }
            self.pos += 1;
            return Some(v);
        }
        if b.is_ascii_digit() || b == b'.' {
            let start = self.pos;
            let mut seen_dot = false;
            while let Some(c) = self.peek() {
                if c.is_ascii_digit() {
                    self.pos += 1;
                } else if c == b'.' && !seen_dot {
                    seen_dot = true;
                    self.pos += 1;
                } else {
                    break;
                }
            }
            let num_str = std::str::from_utf8(&self.bytes[start..self.pos]).ok()?;
            return num_str.parse::<f64>().ok();
        }
        if b.is_ascii_alphabetic() {
            let start = self.pos;
            while let Some(c) = self.peek() {
                if c.is_ascii_alphabetic() {
                    self.pos += 1;
                } else {
                    break;
                }
            }
            let ident = std::str::from_utf8(&self.bytes[start..self.pos])
                .ok()?
                .to_ascii_lowercase();
            match ident.as_str() {
                "pi" => return Some(std::f64::consts::PI),
                "e" => return Some(std::f64::consts::E),
                _ => {}
            }
            self.skip_ws();
            if self.peek() != Some(b'(') {
                return None;
            }
            self.pos += 1;
            let arg = self.parse_add_sub()?;
            self.skip_ws();
            if self.peek() != Some(b')') {
                return None;
            }
            self.pos += 1;
            return match ident.as_str() {
                "sqrt" if arg >= 0.0 => Some(arg.sqrt()),
                "abs" => Some(arg.abs()),
                "sin" => Some(arg.sin()),
                "cos" => Some(arg.cos()),
                "tan" => Some(arg.tan()),
                "ln" if arg > 0.0 => Some(arg.ln()),
                "log" | "log10" if arg > 0.0 => Some(arg.log10()),
                "round" => Some(arg.round()),
                "floor" => Some(arg.floor()),
                "ceil" => Some(arg.ceil()),
                _ => None,
            };
        }
        None
    }
}
