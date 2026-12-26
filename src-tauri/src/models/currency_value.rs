//! Bounded exact rational arithmetic for FX and financial comparisons. checked_mul on a
//! Decimal can round excess fractional digits, so it cannot prove equality.
use rust_decimal::Decimal;
const BOUNDS: &str = "Exact arithmetic exceeds the supported integer bounds";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Value {
    n: i128,
    d: i128,
}
impl Ord for Value {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.compare(*other)
            .expect("exact ordering cannot overflow")
    }
}
impl PartialOrd for Value {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
fn gcd(mut a: i128, mut b: i128) -> i128 {
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a
}
impl Value {
    fn new(n: i128, d: i128) -> Result<Self, String> {
        if d <= 0 {
            return Err("Exact denominator must be positive".into());
        }
        let g = gcd(n.checked_abs().ok_or(BOUNDS)?, d);
        Ok(Self { n: n / g, d: d / g })
    }
    pub fn parse(value: &str) -> Result<Self, String> {
        if value.contains(',') {
            let unsigned = value.strip_prefix(['-', '+']).unwrap_or(value);
            let (integer, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
            let groups = integer.split(',').collect::<Vec<_>>();
            if fraction.contains(',')
                || groups[0].is_empty()
                || groups[0].len() > 3
                || groups.iter().skip(1).any(|g| g.len() != 3)
            {
                return Err("Source value has ambiguous digit grouping".into());
            }
        }
        let value = value.replace(',', "");
        if value.is_empty()
            || !value
                .bytes()
                .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'-' | b'+'))
        {
            return Err("Source value is not an exact decimal literal".into());
        }
        let value = Decimal::from_str_exact(&value)
            .map_err(|_| "Source value exceeds exact Decimal precision")?;
        Self::new(
            value.mantissa(),
            10_i128.checked_pow(value.scale()).ok_or(BOUNDS)?,
        )
    }
    pub fn integer(n: i128) -> Self {
        Self { n, d: 1 }
    }
    /// Read a native exact result for display/receipt classification. Source
    /// observations still use parse(), which requires an exact Decimal literal.
    pub fn parse_result(text: &str) -> Result<Self, String> {
        if let Ok(value) = Self::parse(text) {
            return Ok(value);
        }
        if let Some((numerator, denominator)) = text.split_once('/') {
            let numerator = numerator
                .parse::<i128>()
                .map_err(|_| "Invalid exact fraction numerator")?;
            let denominator = denominator
                .parse::<i128>()
                .map_err(|_| "Invalid exact fraction denominator")?;
            return Self::new(numerator, denominator);
        }
        let (sign, unsigned) = text
            .strip_prefix('-')
            .map(|v| ("-", v))
            .unwrap_or(("", text));
        let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
        if whole.is_empty()
            || fraction.len() > 28
            || !whole
                .bytes()
                .chain(fraction.bytes())
                .all(|b| b.is_ascii_digit())
        {
            return Err("Value is not a bounded exact numeric result".into());
        }
        let numerator = format!("{sign}{whole}{fraction}")
            .parse::<i128>()
            .map_err(|_| BOUNDS)?;
        Self::new(
            numerator,
            10_i128.checked_pow(fraction.len() as u32).ok_or(BOUNDS)?,
        )
    }
    pub fn positive(self) -> bool {
        self.n > 0
    }
    pub fn zero(self) -> bool {
        self.n == 0
    }
    pub fn abs(self) -> Result<Self, String> {
        Self::new(self.n.checked_abs().ok_or(BOUNDS)?, self.d)
    }
    pub fn compare(self, other: Self) -> Result<std::cmp::Ordering, String> {
        use std::cmp::Ordering;
        if self.n.signum() != other.n.signum() {
            return Ok(self.n.cmp(&other.n));
        }
        // Compare continued fractions instead of cross-multiplying. Ordering
        // representable values does not require a representable difference.
        let (mut a, mut b, mut c, mut d) = (
            self.n.unsigned_abs(),
            self.d as u128,
            other.n.unsigned_abs(),
            other.d as u128,
        );
        let mut reverse = self.n < 0;
        loop {
            let order = (a / b).cmp(&(c / d));
            if order != Ordering::Equal {
                return Ok(if reverse { order.reverse() } else { order });
            }
            let (left, right) = (a % b, c % d);
            if left == 0 || right == 0 {
                let order = left.cmp(&right);
                return Ok(if reverse { order.reverse() } else { order });
            }
            (a, b, c, d) = (b, left, d, right);
            reverse = !reverse;
        }
    }
    pub fn add(self, other: Self) -> Result<Self, String> {
        let g = gcd(self.d, other.d);
        let a = other.d / g;
        let b = self.d / g;
        Self::new(
            self.n
                .checked_mul(a)
                .and_then(|v| other.n.checked_mul(b).and_then(|r| v.checked_add(r)))
                .ok_or(BOUNDS)?,
            self.d.checked_mul(a).ok_or(BOUNDS)?,
        )
    }
    pub fn subtract(self, other: Self) -> Result<Self, String> {
        self.add(Self {
            n: other.n.checked_neg().ok_or(BOUNDS)?,
            d: other.d,
        })
    }
    pub fn multiply(self, other: Self) -> Result<Self, String> {
        let a = gcd(self.n.checked_abs().ok_or(BOUNDS)?, other.d);
        let b = gcd(other.n.checked_abs().ok_or(BOUNDS)?, self.d);
        Self::new(
            (self.n / a).checked_mul(other.n / b).ok_or(BOUNDS)?,
            (self.d / b).checked_mul(other.d / a).ok_or(BOUNDS)?,
        )
    }
    pub fn divide(self, other: Self) -> Result<Self, String> {
        if !other.positive() {
            return Err("Exact divisor must be positive".into());
        }
        self.multiply(Self {
            n: other.d,
            d: other.n,
        })
    }
    pub fn text(self) -> String {
        let value = self.n.unsigned_abs();
        let denominator = self.d as u128;
        let mut remainder = value % denominator;
        if remainder == 0 {
            return (self.n / self.d).to_string();
        }
        let fraction = || format!("{}/{}", self.n, self.d);
        let mut text = format!(
            "{}{}.",
            if self.n < 0 { "-" } else { "" },
            value / denominator
        );
        for _ in 0..28 {
            let Some(shifted) = remainder.checked_mul(10) else {
                return fraction();
            };
            text.push(char::from(b'0' + (shifted / denominator) as u8));
            remainder = shifted % denominator;
            if remainder == 0 {
                return text;
            }
        }
        // Never label a rounded quotient or a truncated nonzero delta as exact.
        fraction()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ordering_matches_cross_products_and_handles_unrepresentable_differences() {
        for a in -12..=12 {
            for b in 1..=12 {
                for c in -12..=12 {
                    for d in 1..=12 {
                        assert_eq!(
                            Value::new(a, b).unwrap().cmp(&Value::new(c, d).unwrap()),
                            (a * d).cmp(&(c * b)),
                            "{a}/{b} compared with {c}/{d}"
                        );
                    }
                }
            }
        }
        let maximum = Value::integer(i128::MAX);
        let tiny = Value::new(1, i128::MAX).unwrap();
        assert!(maximum.subtract(tiny).is_err());
        assert!(maximum > tiny);
        assert!(Value::integer(-i128::MAX) < Value::new(-1, i128::MAX).unwrap());
        assert_eq!(
            Value::new(2, 6).unwrap().cmp(&Value::new(1, 3).unwrap()),
            std::cmp::Ordering::Equal
        );
    }
    #[test]
    fn repeating_quotients_and_subdecimal_differences_remain_exact() {
        assert_eq!(
            Value::integer(1).divide(Value::integer(3)).unwrap().text(),
            "1/3"
        );
        assert_eq!(
            Value::parse("0.002")
                .unwrap()
                .divide(Value::parse("0.8").unwrap())
                .unwrap()
                .text(),
            "0.0025"
        );
        let a = Value::parse("1.0000000000000000000000000001").unwrap();
        assert_ne!(a, Value::integer(1));
        let delta = a
            .subtract(Value::integer(1))
            .unwrap()
            .divide(Value::integer(3))
            .unwrap();
        assert_eq!(delta.text(), "1/30000000000000000000000000000");
        assert!(Value::parse("1.00000000000000000000000000001").is_err());
        assert!(Value::parse("1,2").is_err());
        assert!(Value::parse("1.2,000").is_err());
        assert_eq!(Value::parse("-1,200.050").unwrap().text(), "-1200.05");
        assert!(
            Value::integer(i128::MAX)
                .multiply(Value::integer(2))
                .is_err()
        );
    }
}
