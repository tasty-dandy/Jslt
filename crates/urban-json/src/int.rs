//! Entier JSON sans limite de taille.
//!
//! JSON ne borne pas ses entiers et le langage promet un calcul exact dessus
//! (`product`, `shiftleft`, sommes de grands identifiants…). Le cas courant tient
//! dans un `i64` ; seul le débordement alloue un grand entier.

use std::cmp::Ordering;
use std::fmt;
use std::sync::Arc;

use num_bigint::{BigInt, BigUint, Sign};
use num_integer::Integer;
use num_traits::{FromPrimitive, Signed, ToPrimitive, Zero};

#[derive(Clone)]
enum Repr {
    Small(i64),
    /// Toujours hors de l'étendue d'un `i64` : la forme est canonique.
    Big(Arc<BigInt>),
}

/// Entier signé de taille arbitraire.
#[derive(Clone)]
pub struct Int(Repr);

const EXACT_F64: u64 = 1 << 53;

impl Int {
    /// L'entier zéro.
    pub const ZERO: Int = Int(Repr::Small(0));

    /// Construit depuis un grand entier, en revenant au `i64` s'il suffit.
    pub fn from_big(value: BigInt) -> Self {
        match value.to_i64() {
            Some(small) => Int(Repr::Small(small)),
            None => Int(Repr::Big(Arc::new(value))),
        }
    }

    /// Valeur en grand entier.
    pub fn to_big(&self) -> BigInt {
        match &self.0 {
            Repr::Small(value) => BigInt::from(*value),
            Repr::Big(value) => (**value).clone(),
        }
    }

    /// Valeur en `i64`, si elle y tient.
    pub fn to_i64(&self) -> Option<i64> {
        match self.0 {
            Repr::Small(value) => Some(value),
            Repr::Big(_) => None,
        }
    }

    /// Valeur ramenée aux bornes d'un `i64` : pour un indice ou une longueur,
    /// au-delà la réponse est la même.
    pub fn clamp_i64(&self) -> i64 {
        match &self.0 {
            Repr::Small(value) => *value,
            Repr::Big(value) if value.is_negative() => i64::MIN,
            Repr::Big(_) => i64::MAX,
        }
    }

    /// Flottant le plus proche ; `None` si l'entier dépasse l'étendue d'un `f64`.
    pub fn to_f64(&self) -> Option<f64> {
        match &self.0 {
            Repr::Small(value) => Some(*value as f64),
            Repr::Big(value) => value.to_f64().filter(|f| f.is_finite()),
        }
    }

    /// Partie entière (vers zéro) d'un flottant fini.
    pub fn from_f64(value: f64) -> Option<Self> {
        if value.abs() < 9.0e18 {
            return Some(Int(Repr::Small(value as i64)));
        }
        BigInt::from_f64(value).map(Self::from_big)
    }

    /// Lit un entier dans une base de 2 à 36 (chiffres ASCII, signe optionnel).
    pub fn parse_radix(text: &str, radix: u32) -> Option<Self> {
        let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
        if digits.is_empty() || !digits.chars().all(|c| c.is_digit(radix)) {
            return None;
        }
        if let Ok(small) = i64::from_str_radix(text, radix) {
            return Some(Int(Repr::Small(small)));
        }
        BigInt::parse_bytes(text.as_bytes(), radix).map(Self::from_big)
    }

    /// Écrit la valeur absolue dans une base de 2 à 36, en minuscules.
    pub fn abs_radix(&self, radix: u32) -> String {
        self.to_big().magnitude().to_str_radix(radix)
    }

    /// Vrai si l'entier est nul.
    pub fn is_zero(&self) -> bool {
        matches!(self.0, Repr::Small(0))
    }

    /// Vrai si l'entier est strictement négatif.
    pub fn is_negative(&self) -> bool {
        match &self.0 {
            Repr::Small(value) => *value < 0,
            Repr::Big(value) => value.is_negative(),
        }
    }

    /// Valeur absolue.
    pub fn abs(&self) -> Self {
        if self.is_negative() { self.neg() } else { self.clone() }
    }

    /// Opposé.
    pub fn neg(&self) -> Self {
        match self.0 {
            Repr::Small(value) if value != i64::MIN => Int(Repr::Small(-value)),
            _ => Self::from_big(-self.to_big()),
        }
    }

    fn combine(
        &self,
        other: &Self,
        small: impl Fn(i64, i64) -> Option<i64>,
        big: impl Fn(BigInt, BigInt) -> BigInt,
    ) -> Self {
        if let (Repr::Small(a), Repr::Small(b)) = (&self.0, &other.0)
            && let Some(result) = small(*a, *b)
        {
            return Int(Repr::Small(result));
        }
        Self::from_big(big(self.to_big(), other.to_big()))
    }

    /// Somme exacte.
    pub fn add(&self, other: &Self) -> Self {
        self.combine(other, i64::checked_add, |a, b| a + b)
    }

    /// Différence exacte.
    pub fn sub(&self, other: &Self) -> Self {
        self.combine(other, i64::checked_sub, |a, b| a - b)
    }

    /// Produit exact.
    pub fn mul(&self, other: &Self) -> Self {
        self.combine(other, i64::checked_mul, |a, b| a * b)
    }

    /// Reste du signe du diviseur (`-7 % 3` vaut `2`) ; `None` si le diviseur est nul.
    pub fn modulo(&self, other: &Self) -> Option<Self> {
        if other.is_zero() {
            return None;
        }
        Some(self.combine(other, |a, b| if b == -1 { Some(0) } else { Some(a.mod_floor(&b)) }, |a, b| a.mod_floor(&b)))
    }

    /// OU exclusif bit à bit, en complément à deux sans largeur.
    pub fn bitxor(&self, other: &Self) -> Self {
        self.combine(other, |a, b| Some(a ^ b), |a, b| a ^ b)
    }

    /// ET bit à bit.
    pub fn bitand(&self, other: &Self) -> Self {
        self.combine(other, |a, b| Some(a & b), |a, b| a & b)
    }

    /// OU bit à bit.
    pub fn bitor(&self, other: &Self) -> Self {
        self.combine(other, |a, b| Some(a | b), |a, b| a | b)
    }

    /// Plus grand diviseur commun, toujours positif.
    pub fn gcd(&self, other: &Self) -> Self {
        Self::from_big(self.to_big().gcd(&other.to_big()))
    }

    /// Décalage à gauche.
    pub fn shl(&self, bits: u64) -> Self {
        Self::from_big(self.to_big() << bits)
    }

    /// Décalage arithmétique à droite.
    pub fn shr(&self, bits: u64) -> Self {
        Self::from_big(self.to_big() >> bits)
    }

    /// Dix élevé à `exponent`.
    pub fn pow10(exponent: u32) -> Self {
        Self::from_big(BigInt::from(10).pow(exponent))
    }

    /// Quotient réel correctement arrondi ; `None` sur division par zéro ou
    /// dépassement de l'étendue d'un `f64`.
    pub fn true_div(&self, other: &Self) -> Option<f64> {
        if other.is_zero() {
            return None;
        }
        if let (Repr::Small(a), Repr::Small(b)) = (&self.0, &other.0)
            && a.unsigned_abs() <= EXACT_F64
            && b.unsigned_abs() <= EXACT_F64
        {
            return Some(*a as f64 / *b as f64);
        }
        // Quotient sur 66 bits au moins, avec un bit collant : l'arrondi final au
        // pair voit ainsi tout ce qui a été coupé.
        let (a, b) = (self.to_big(), other.to_big());
        let negative = (a.sign() == Sign::Minus) != (b.sign() == Sign::Minus);
        let (a, b): (BigUint, BigUint) = (a.magnitude().clone(), b.magnitude().clone());
        let shift = 66 + b.bits() as i64 - a.bits() as i64;
        let (a, b) = if shift >= 0 { (a << shift as u64, b) } else { (a, b << (-shift) as u64) };
        let (mut quotient, rest) = a.div_rem(&b);
        if !rest.is_zero() {
            quotient |= BigUint::from(1u8);
        }
        let mut result = quotient.to_f64()?;
        let mut exponent = -shift;
        while exponent != 0 {
            let step = exponent.clamp(-1000, 1000);
            result *= 2f64.powi(step as i32);
            exponent -= step;
        }
        result.is_finite().then_some(if negative { -result } else { result })
    }

    /// Comparaison exacte avec un flottant (`None` pour NaN).
    pub fn partial_cmp_f64(&self, other: f64) -> Option<Ordering> {
        if other.is_nan() {
            return None;
        }
        if other.is_infinite() {
            return Some(if other > 0.0 { Ordering::Less } else { Ordering::Greater });
        }
        if let Repr::Small(value) = self.0
            && value.unsigned_abs() <= EXACT_F64
        {
            return (value as f64).partial_cmp(&other);
        }
        let whole = Int::from_f64(other)?;
        Some(self.cmp(&whole).then_with(|| 0f64.total_cmp(&(other.fract() + 0.0))))
    }
}

impl From<i64> for Int {
    fn from(value: i64) -> Self {
        Int(Repr::Small(value))
    }
}

impl PartialEq for Int {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Int {}

impl PartialOrd for Int {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Int {
    fn cmp(&self, other: &Self) -> Ordering {
        match (&self.0, &other.0) {
            (Repr::Small(a), Repr::Small(b)) => a.cmp(b),
            _ => self.to_big().cmp(&other.to_big()),
        }
    }
}

impl fmt::Display for Int {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            Repr::Small(value) => value.fmt(f),
            Repr::Big(value) => value.fmt(f),
        }
    }
}

impl fmt::Debug for Int {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn int(text: &str) -> Int {
        Int::parse_radix(text, 10).unwrap()
    }

    #[test]
    fn overflow_switches_to_big_and_back() {
        let max = Int::from(i64::MAX);
        let over = max.add(&Int::from(1));
        assert_eq!(over.to_string(), "9223372036854775808");
        assert_eq!(over.sub(&Int::from(1)).to_i64(), Some(i64::MAX));
        assert_eq!(Int::from(i64::MIN).neg().to_string(), "9223372036854775808");
    }

    #[test]
    fn modulo_follows_the_divisor_sign() {
        assert_eq!(int("-7").modulo(&int("3")).unwrap(), int("2"));
        assert_eq!(int("7").modulo(&int("-3")).unwrap(), int("-2"));
        assert_eq!(Int::from(i64::MIN).modulo(&int("-1")).unwrap(), Int::ZERO);
        assert!(int("1").modulo(&Int::ZERO).is_none());
    }

    #[test]
    fn comparison_with_floats_is_exact() {
        assert_eq!(int("9007199254740993").partial_cmp_f64(9007199254740992.0), Some(Ordering::Greater));
        assert_eq!(int("1").partial_cmp_f64(1.5), Some(Ordering::Less));
        assert_eq!(int("100000000000000000000").partial_cmp_f64(1e20), Some(Ordering::Equal));
    }

    #[test]
    fn true_division_is_correctly_rounded() {
        assert_eq!(int("100000000000000000000").true_div(&int("3")), Some(1e20 / 3.0));
        assert_eq!(int("1").true_div(&int("100000000000000000000")), Some(1e-20));
        assert_eq!(int("-9007199254740995").true_div(&int("1")), Some(-9007199254740996.0));
    }
}
