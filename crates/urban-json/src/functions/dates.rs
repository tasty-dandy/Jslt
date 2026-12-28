//! Fonctions de date. Une date est un texte ISO 8601, en entrée comme en sortie.

use std::sync::LazyLock;

use super::calendar::{Fields, Moment, Period, Unit, Zone};
use super::date_mask::{full_year, parse_with_mask};
use super::pattern::Pattern;
use super::prelude::*;
use crate::pytext::{str_repr, strip};

/// Date ISO obligatoire ; `null` reste `null`.
fn on_date(args: &Args<'_>, body: impl FnOnce(Moment) -> Result<Value>) -> Result<Value> {
    match args.get(0) {
        Value::Null => Ok(Value::Null),
        token => body(moment(token)?),
    }
}

fn moment(value: &Value) -> Result<Moment> {
    value
        .as_str()
        .and_then(|text| Moment::parse_iso(strip(text)))
        .ok_or_else(|| Error::new(format!("date ISO 8601 attendue, reçu : {}", value.repr())))
}

fn iso(moment: Moment) -> Result<Value> {
    Ok(Value::from(moment.to_iso()))
}

fn parsedate(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let Value::String(text) = args.get(0) else { return Ok(args.get(0).clone()) };
    let (text, mask, zone) = (strip(text), args.get(2).to_text(), args.get(3).to_text());
    let (mask, zone) = (strip(&mask), strip(&zone));
    let mut moment =
        if mask.is_empty() { detect(text, args.get(1))? } else { parse_with_mask(text, mask, args.get(1))? };
    if !zone.is_empty() {
        moment = moment.in_zone(&Zone::parse(zone)?)?;
    }
    iso(moment)
}

static NUMERIC: LazyLock<Pattern> = LazyLock::new(|| {
    Pattern::fixed(r"^([0-9]{1,4})[./-]([0-9]{1,2})[./-]([0-9]{1,4})(?:[ T]([0-9]{1,2}):([0-9]{2})(?::([0-9]{2}))?)?$")
});

/// Date ISO, ou en chiffres : le mois vient d'abord en invariant et en américain.
fn detect(text: &str, culture: &Value) -> Result<Moment> {
    if let Some(moment) = Moment::parse_iso(text) {
        return Ok(moment);
    }
    let found = NUMERIC.captures(text)?.ok_or_else(|| Error::new(format!("date illisible : {}", str_repr(text))))?;
    let part = |index: usize| found.get(index).map_or("", |group| group.as_str());
    let number = |index: usize| part(index).parse::<i64>().unwrap_or(0);
    let (year, month, day) = if part(1).len() == 4 {
        (number(1), number(2), number(3))
    } else {
        let year = full_year(number(3), part(3).len());
        let month_first = matches!(&*option_name(culture), "" | "invariant" | "en" | "en-us");
        if month_first { (year, number(1), number(2)) } else { (year, number(2), number(1)) }
    };
    Fields { year, month, day, hour: number(4), minute: number(5), second: number(6), micro: 0 }
        .moment(None)
        .map_err(|why| Error::new(format!("date invalide : {} ({why})", str_repr(text))))
}

/// Nombre entier d'unités ; `1.5` serait tronqué en silence, il est refusé.
fn whole_amount(amount: &Value) -> Result<i64> {
    let whole = match amount {
        Value::Int(int) => Some(int.clamp_i64()),
        Value::Float(float) if float.fract() == 0.0 => Some(*float as i64),
        _ => None,
    };
    whole.ok_or_else(|| Error::new(format!("nombre entier d'unités attendu, reçu : {}", amount.repr())))
}

fn dateadd(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_date(args, |date| iso(date.add(Unit::parse(args.get(1))?, whole_amount(args.get(2))?)?))
}

fn datesub(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_date(args, |date| iso(date.add(Unit::parse(args.get(1))?, whole_amount(args.get(2))?.saturating_neg())?))
}

fn datepart(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_date(args, |date| {
        let fields = date.fields();
        Ok(Value::from(match &*option_name(args.get(1)) {
            "year" => fields.year,
            "quarter" => (fields.month - 1) / 3 + 1,
            "month" => fields.month,
            "week" => date.iso_week(),
            "day" => fields.day,
            "dayofyear" => date.day_of_year(),
            "dayofweek" => (date.weekday() + 1) % 7,
            "hour" => fields.hour,
            "minute" => fields.minute,
            "second" => fields.second,
            "millisecond" => fields.micro / 1000,
            _ => {
                return Err(Error::new(format!(
                    "partie de date inconnue : {} (attendu : year, quarter, month, week, day, dayofyear, \
                     dayofweek, hour, minute, second, millisecond)",
                    str_repr(&args.get(1).to_text())
                )));
            }
        }))
    })
}

fn datediff(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    if args.get(1).is_null() {
        return Ok(Value::Null);
    }
    on_date(args, |start| Ok(Value::from(start.diff(&moment(args.get(1))?, Unit::parse(args.get(2))?)?)))
}

fn dateduration(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    if args.get(1).is_null() {
        return Ok(Value::Null);
    }
    on_date(args, |start| start.duration(&moment(args.get(1))?))
}

fn datestartof(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_date(args, |date| iso(date.start_of(Period::parse(args.get(1))?)?))
}

fn dateendof(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_date(args, |date| iso(date.end_of(Period::parse(args.get(1))?)?))
}

fn datezone(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    if args.get(0).is_null() {
        return Ok(Value::Null);
    }
    let zone = args.get(1).to_text();
    let zone = strip(&zone);
    if zone.is_empty() {
        return Err(Error::new("datezone attend un fuseau horaire (nom IANA, UTC ou décalage fixe)"));
    }
    let zone = Zone::parse(zone)?;
    iso(moment(args.get(0))?.in_zone(&zone)?)
}

fn today(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    iso(Moment::now(to_bool(args.get(0))).start_of(Period::parse(&Value::from("day"))?)?)
}

pub(super) fn functions() -> Vec<FunctionInfo> {
    vec![
        FunctionInfo::new("dateadd(token, unit, amount)", dateadd).describe("Ajoute une durée à une date ISO 8601 : unité second, minute, hour, day, week, month ou year, et un nombre entier (négatif pour retrancher)", "Adds a duration to an ISO 8601 date: unit second, minute, hour, day, week, month or year, and a whole number (negative to subtract)"),
        FunctionInfo::new("datediff(start, end, unit)", datediff).describe("Compte les unités entières écoulées entre deux dates ISO 8601 : second, minute, hour, day, week, month ou year, négatif si la fin précède le début", "Counts the whole units elapsed between two ISO 8601 dates: second, minute, hour, day, week, month or year, negative when the end precedes the start"),
        FunctionInfo::new("dateduration(start, end)", dateduration).describe("Décompose l'intervalle entre deux dates en années, mois, jours, heures, minutes et secondes", "Splits the interval between two dates into years, months, days, hours, minutes and seconds"),
        FunctionInfo::new("dateendof(token, period)", dateendof).describe("Dernier instant de la période contenant la date (borne inclusive, à la microseconde près)", "Last instant of the period holding the date (inclusive bound, to the microsecond)"),
        FunctionInfo::new("datepart(token, part)", datepart).describe("Extrait une composante entière d'une date ISO 8601 : year, month, day, dayofweek (dimanche = 0), hour, minute ou second", "Extracts a whole component from an ISO 8601 date: year, month, day, dayofweek (Sunday = 0), hour, minute or second"),
        FunctionInfo::new("datestartof(token, period)", datestartof).describe("Premier instant de la période contenant la date : year, quarter, month, week (lundi), day, hour ou minute", "First instant of the period holding the date: year, quarter, month, week (Monday), day, hour or minute"),
        FunctionInfo::new("datesub(token, unit, amount)", datesub).describe("Retranche une durée à une date ISO 8601 : unité second, minute, hour, day, week, month ou year, et un nombre entier", "Subtracts a duration from an ISO 8601 date: unit second, minute, hour, day, week, month or year, and a whole number"),
        FunctionInfo::new("datezone(token, zone)", datezone).describe("Attribue un fuseau à une date sans décalage, ou convertit une date qui en porte déjà un", "Attaches a timezone to a date without offset, or converts a date that already carries one"),
        FunctionInfo::new("parsedate(token, culture, mask, timezone)", parsedate).describe("Lit une date texte et la rend en ISO 8601 : détection selon la culture, ou masque explicite (dd/MM/yyyy…), avec un fuseau optionnel", "Reads a date from text and returns it in ISO 8601: detection by culture, or an explicit mask (dd/MM/yyyy…), with an optional timezone"),
        FunctionInfo::new("today(utc = false)", today).describe("Date du jour à minuit en ISO 8601 : locale, ou UTC si utc vaut true", "Today's date at midnight in ISO 8601: local, or UTC when utc is true").returns("str"),
    ]
}
