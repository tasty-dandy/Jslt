//! Arrondis décimaux exacts, faits sur l'écriture du nombre : `1.005` vaut
//! `1.005`, pas le flottant binaire juste en dessous.

use num_bigint::{BigInt, Sign};
use num_traits::{Signed, Zero};

use super::prelude::*;

/// `coefficient × 10^exponent`.
#[derive(Debug, Clone)]
pub(super) struct Decimal {
    coefficient: BigInt,
    exponent: i64,
}

/// Que faire d'un reste d'exactement une demi-unité.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Half {
    /// S'éloigner de zéro.
    Up,
    /// Aller au chiffre pair.
    Even,
}

fn pow10(exponent: i64) -> BigInt {
    BigInt::from(10).pow(u32::try_from(exponent).unwrap_or(0))
}

/// Quotient arrondi à l'entier ; le diviseur est positif.
fn divide_rounded(value: &BigInt, divisor: &BigInt, half: Half) -> BigInt {
    let (negative, magnitude) = (value.is_negative(), value.abs());
    let (mut quotient, rest) = (&magnitude / divisor, &magnitude % divisor);
    let up = match (rest * 2u32).cmp(divisor) {
        std::cmp::Ordering::Less => false,
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Equal => half == Half::Up || quotient.bit(0),
    };
    if up {
        quotient += 1u32;
    }
    if negative { -quotient } else { quotient }
}

impl Decimal {
    /// Décimal lu dans l'écriture du nombre.
    pub(super) fn written(value: &Value) -> Result<Self> {
        let text = value.to_text();
        let (digits, exponent) = text.split_once('e').unwrap_or((&text, "0"));
        let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));
        let coefficient = format!("{whole}{fraction}").parse::<BigInt>().ok();
        let exponent = exponent.trim_start_matches('+').parse::<i64>().ok();
        match (coefficient, exponent) {
            (Some(coefficient), Some(exponent)) => {
                Ok(Decimal { coefficient, exponent: exponent - fraction.len() as i64 })
            }
            _ => Err(Error::new(format!("arrondi impossible : {text}"))),
        }
    }

    /// Valeur binaire exacte d'un flottant fini.
    pub(super) fn exact(value: f64) -> Self {
        let bits = value.to_bits();
        let biased = (bits >> 52 & 0x7ff) as i64;
        let fraction = bits & ((1 << 52) - 1);
        let mantissa = if biased == 0 { fraction } else { fraction | 1 << 52 };
        let power = biased.max(1) - 1075;
        let sign = if value.is_sign_negative() { Sign::Minus } else { Sign::Plus };
        let mantissa = BigInt::from_biguint(sign, mantissa.into());
        if power >= 0 {
            Decimal { coefficient: mantissa << power as u32, exponent: 0 }
        } else {
            // m / 2^k = m × 5^k / 10^k
            Decimal { coefficient: mantissa * BigInt::from(5).pow(-power as u32), exponent: power }
        }
    }

    pub(super) fn is_zero(&self) -> bool {
        self.coefficient.is_zero()
    }

    pub(super) fn is_negative(&self) -> bool {
        self.coefficient.is_negative()
    }

    fn digit_count(&self) -> i64 {
        self.coefficient.magnitude().to_string().len() as i64
    }

    /// Arrondi à `places` décimales ; négatif, aux dizaines, centaines…
    pub(super) fn round(&self, places: i64, half: Half) -> Self {
        let dropped = (-places).saturating_sub(self.exponent);
        if dropped <= 0 {
            return self.clone();
        }
        let coefficient = if dropped > self.digit_count() + 1 {
            BigInt::zero()
        } else {
            divide_rounded(&self.coefficient, &pow10(dropped), half)
        };
        Decimal { coefficient, exponent: -places }
    }

    /// Arrondi à `count` chiffres significatifs.
    pub(super) fn round_significant(&self, count: i64, half: Half) -> Self {
        self.round(count.saturating_sub(self.digit_count()).saturating_sub(self.exponent), half)
    }

    /// Multiple de `step` le plus proche.
    pub(super) fn round_to_multiple(&self, step: &Decimal) -> Self {
        let shift = self.exponent - step.exponent;
        let (value, step_value) = if shift >= 0 {
            (&self.coefficient * pow10(shift), step.coefficient.clone())
        } else {
            (self.coefficient.clone(), &step.coefficient * pow10(-shift))
        };
        let units = divide_rounded(&value, &step_value, Half::Up);
        Decimal { coefficient: units * &step.coefficient, exponent: step.exponent }
    }

    pub(super) fn to_f64(&self) -> f64 {
        format!("{}e{}", self.coefficient, self.exponent).parse().unwrap_or(f64::NAN)
    }

    /// Chiffres avant et après la virgule, sans signe, sur `places` décimales.
    pub(super) fn fixed(&self, places: usize) -> (String, String) {
        let wanted = self.exponent + places as i64;
        let digits = if wanted >= 0 {
            (self.coefficient.abs() * pow10(wanted)).to_string()
        } else {
            self.round(places as i64, Half::Up).coefficient.abs().to_string()
        };
        let digits = pad_left(&digits, places + 1, '0');
        let (whole, fraction) = digits.split_at(digits.len() - places);
        (whole.to_string(), fraction.to_string())
    }

    /// Mantisse à un chiffre avant la virgule, et exposant.
    pub(super) fn scientific(&self, places: usize) -> (String, i64) {
        let sign = if self.is_negative() { "-" } else { "" };
        let rounded = self.round_significant(places as i64 + 1, Half::Even);
        let mut digits = rounded.coefficient.magnitude().to_string();
        let exponent = if rounded.is_zero() { 0 } else { rounded.exponent + digits.len() as i64 - 1 };
        // Un arrondi 9,99 → 10,0 laisse un chiffre de trop, forcément nul.
        digits.truncate(places + 1);
        digits.extend(std::iter::repeat_n('0', (places + 1).saturating_sub(digits.len())));
        let point = if places > 0 { "." } else { "" };
        (format!("{sign}{}{point}{}", &digits[..1], &digits[1..]), exponent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(text: &str) -> Decimal {
        Decimal::written(&Value::parse(text).unwrap()).unwrap()
    }

    #[test]
    fn rounds_the_written_number() {
        assert_eq!(written("1.005").round(2, Half::Up).to_f64(), 1.01);
        assert_eq!(Decimal::exact(1.005).round(2, Half::Even).to_f64(), 1.0);
        assert_eq!(written("-2.5").round(0, Half::Up).to_f64(), -3.0);
        assert_eq!(written("1250").round(-2, Half::Even).to_f64(), 1200.0);
        assert_eq!(written("7").round(-9, Half::Up).to_f64(), 0.0);
        assert_eq!(written("1.13").round_to_multiple(&written("0.05")).to_f64(), 1.15);
        assert_eq!(written("123456").round_significant(3, Half::Up).to_f64(), 123000.0);
    }

    #[test]
    fn splits_digits() {
        assert_eq!(written("1234.5").fixed(2), ("1234".into(), "50".into()));
        assert_eq!(written("0.004").fixed(2), ("0".into(), "00".into()));
        assert_eq!(written("1234567").scientific(6), ("1.234567".into(), 6));
        assert_eq!(written("9.99").scientific(1), ("1.0".into(), 1));
        assert_eq!(written("0").scientific(2), ("0.00".into(), 0));
    }
}
