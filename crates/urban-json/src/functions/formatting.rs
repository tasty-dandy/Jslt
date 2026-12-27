//! `format` : nombres et dates selon un masque et une culture.

use super::calendar::Moment;
use super::culture::{Culture, culture};
use super::date_mask::{format_with_mask, split_literals, unsupported};
use super::decimal::{Decimal, Half};
use super::prelude::*;
use crate::int::Int;
use crate::operators::multiply;
use crate::pytext::strip;

fn format(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let (token, mask) = (args.get(0), args.get(1).to_text());
    match token {
        Value::Null => return Ok(Value::Null),
        Value::Bool(_) | Value::Array(_) | Value::Object(_) => return Ok(Value::from(token.to_text())),
        _ => {}
    }
    let culture = culture(args.get(2))?;
    let Value::String(text) = token else {
        return format_number(token, &mask, culture).map(Value::from);
    };
    Ok(match Moment::parse_iso(strip(text)) {
        Some(moment) if !mask.is_empty() => Value::from(format_with_mask(&moment, &mask, culture)?),
        _ => token.clone(),
    })
}

fn format_number(value: &Value, mask: &str, culture: &Culture) -> Result<String> {
    if mask.is_empty() {
        return standard(value, 'G', None, mask, culture);
    }
    let letter = mask.chars().next().unwrap_or('G');
    if letter.is_alphabetic() {
        let digits = &mask[letter.len_utf8()..];
        if "NFDCPEXG".contains(letter.to_ascii_uppercase())
            && digits.len() <= 2
            && digits.bytes().all(|b| b.is_ascii_digit())
        {
            return standard(value, letter, digits.parse().ok(), mask, culture);
        }
        if mask.chars().count() <= 3 && !mask.contains(['0', '#']) {
            return Err(unsupported(mask, "format numérique standard inconnu"));
        }
    }
    custom(value, mask, culture)
}

fn is_negative(value: &Value) -> bool {
    match value {
        Value::Int(int) => int.is_negative(),
        Value::Float(float) => *float < 0.0,
        _ => false,
    }
}

/// Chiffres groupés par milliers.
fn grouped(digits: &str, separator: &str) -> String {
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push_str(separator);
        }
        out.push(digit);
    }
    out
}

/// Écriture à nombre fixe de décimales, sans signe, et vrai si l'arrondi est négatif.
fn fixed(value: &Value, places: usize, culture: &Culture, group: bool) -> Result<(String, bool)> {
    let rounded = Decimal::written(value)?.round(places as i64, Half::Up);
    let (mut whole, fraction) = rounded.fixed(places);
    if group {
        whole = grouped(&whole, culture.group);
    }
    if places > 0 {
        whole = whole + culture.decimal + &fraction;
    }
    Ok((whole, rounded.is_negative()))
}

fn standard(value: &Value, letter: char, precision: Option<usize>, mask: &str, culture: &Culture) -> Result<String> {
    let kind = letter.to_ascii_uppercase();
    let sign = |negative: bool| if negative { "-" } else { "" };
    match kind {
        'N' | 'F' => {
            let (text, negative) = fixed(value, precision.unwrap_or(2), culture, kind == 'N')?;
            Ok(format!("{}{text}", sign(negative)))
        }
        'C' | 'P' => {
            let (value, pattern) = if kind == 'C' {
                (value.clone(), culture.currency)
            } else {
                (multiply(value, &Value::from(100i64))?, culture.percent)
            };
            let (amount, _) = fixed(&value, precision.unwrap_or(2), culture, true)?;
            Ok(format!("{}{}", sign(is_negative(&value)), pattern.replace('n', &amount)))
        }
        'D' | 'X' => {
            let whole = match value {
                Value::Int(int) => Some(int.clone()),
                Value::Float(float) if float.fract() == 0.0 => Int::from_f64(*float),
                _ => None,
            };
            let whole = whole.ok_or_else(|| unsupported(mask, &format!("{kind} n'accepte que des entiers")))?;
            let width = precision.unwrap_or(0);
            if kind == 'D' {
                return Ok(format!("{}{}", sign(whole.is_negative()), pad_left(&whole.abs_radix(10), width, '0')));
            }
            // Un négatif s'écrit en complément à deux, sur 64 bits.
            let bits = if whole.is_negative() { whole.bitand(&Int::from_big(u64::MAX.into())) } else { whole };
            let digits = pad_left(&bits.abs_radix(16), width, '0');
            Ok(if letter == 'X' { digits.to_uppercase() } else { digits })
        }
        'E' => {
            let (mantissa, exponent) = Decimal::written(value)?.scientific(precision.unwrap_or(6));
            let sign = if exponent < 0 { '-' } else { '+' };
            let mantissa = mantissa.replace('.', culture.decimal);
            Ok(format!("{mantissa}{letter}{sign}{:03}", exponent.abs()))
        }
        _ => {
            let text = value.to_text();
            Ok(text.strip_suffix(".0").unwrap_or(&text).replace('e', "E").replace('.', culture.decimal))
        }
    }
}

/// Masque libre : `#,##0.00 €`, `000`, `0.#%`…
fn custom(value: &Value, mask: &str, culture: &Culture) -> Result<String> {
    if mask.contains(';') {
        return Err(unsupported(mask, "sections ';'"));
    }
    let parts = split_literals(mask)?;
    let text_of = |parts: &[(bool, String)]| parts.iter().map(|(_, text)| text.as_str()).collect::<String>();
    let is_digit = |(literal, text): &(bool, String)| !literal && "0#.,".contains(text.as_str());
    let (Some(first), Some(last)) = (parts.iter().position(is_digit), parts.iter().rposition(is_digit)) else {
        return Ok(text_of(&parts));
    };
    let (before, digits, after) = (&parts[..first], &parts[first..=last], &parts[last + 1..]);
    if !digits.iter().all(is_digit) {
        return Err(unsupported(mask, "texte au milieu des chiffres"));
    }
    let percent = before.iter().chain(after).any(|(literal, text)| !literal && text == "%");
    let value = if percent { multiply(value, &Value::from(100i64))? } else { value.clone() };

    let digits = text_of(digits);
    let (int_mask, frac_mask) = digits.split_once('.').unwrap_or((&digits, ""));
    if int_mask.ends_with(',') {
        return Err(unsupported(mask, "mise à l'échelle par ','"));
    }
    let group = int_mask.trim_matches(',').contains(',');
    let min_whole = int_mask.matches('0').count();
    let min_fraction = frac_mask.len() - frac_mask.trim_start_matches('0').len();

    let rounded = Decimal::written(&value)?.round(frac_mask.len() as i64, Half::Up);
    let (whole, fraction) = rounded.fixed(frac_mask.len());
    let mut fraction = fraction.trim_end_matches('0').to_string();
    while fraction.len() < min_fraction {
        fraction.push('0');
    }
    let mut body = pad_left(whole.trim_start_matches('0'), min_whole, '0');
    if group {
        body = grouped(&body, culture.group);
    }
    if !fraction.is_empty() {
        body = body + culture.decimal + &fraction;
    }
    let sign = if rounded.is_negative() { "-" } else { "" };
    Ok(format!("{sign}{}{body}{}", text_of(before), text_of(after)))
}

pub(super) fn functions() -> Vec<FunctionInfo> {
    vec![FunctionInfo::new("format(token, mask, culture)", format).describe(
        "Formate un nombre ou une date ISO selon un masque (N2, #,##0.00, dd/MM/yyyy…) et une culture",
        "Formats a number or an ISO date according to a mask (N2, #,##0.00, dd/MM/yyyy…) and a culture",
    )]
}
