//! Date et heure, avec ou sans décalage horaire, et calculs de calendrier.

use std::fmt;

use jiff::Timestamp;
use jiff::civil::DateTime;
use jiff::tz::{AmbiguousOffset, TimeZone};

use super::prelude::*;
use crate::pytext::str_repr;

const SECOND: i64 = 1_000_000;
const DAY: i64 = 86_400 * SECOND;
/// Jours du 0001-01-01 au 1970-01-01.
const EPOCH_DAYS: i64 = 719_162;
/// Premier instant de l'an 10000.
const END: i64 = 3_652_059 * DAY;

/// Instant du calendrier, de l'an 1 à l'an 9999, à la microseconde.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Moment {
    /// Heure affichée, en microsecondes depuis le 0001-01-01.
    local: i64,
    /// Décalage avec UTC, en secondes ; absent si la date n'a pas de fuseau.
    offset: Option<i32>,
}

/// Composants affichés d'un [`Moment`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Fields {
    pub(super) year: i64,
    pub(super) month: i64,
    pub(super) day: i64,
    pub(super) hour: i64,
    pub(super) minute: i64,
    pub(super) second: i64,
    pub(super) micro: i64,
}

/// Fuseau demandé par un template.
pub(super) enum Zone {
    Fixed(i32),
    Named(TimeZone),
}

/// Jours écoulés depuis le 0001-01-01, dans le calendrier grégorien prolongé.
fn days_from(year: i64, month: i64, day: i64) -> i64 {
    // Année commençant en mars : le jour bissextile tombe en dernier.
    let year = if month <= 2 { year - 1 } else { year };
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    year * 365 + year.div_euclid(4) - year.div_euclid(100) + year.div_euclid(400) + day_of_year - 306
}

fn date_of(days: i64) -> (i64, i64, i64) {
    let shifted = days + 306;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let month = if shifted_month < 10 { shifted_month + 3 } else { shifted_month - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day_of_year - (153 * shifted_month + 2) / 5 + 1)
}

fn days_in(year: i64, month: i64) -> i64 {
    let (next_year, next_month) = if month == 12 { (year + 1, 1) } else { (year, month + 1) };
    days_from(next_year, next_month, 1) - days_from(year, month, 1)
}

impl Fields {
    pub(super) fn moment(self, offset: Option<i32>) -> Result<Moment, &'static str> {
        let Fields { year, month, day, hour, minute, second, micro } = self;
        let checks = [
            ((1..=9999).contains(&year), "année attendue entre 1 et 9999"),
            ((1..=12).contains(&month), "mois attendu entre 1 et 12"),
            (
                (1..=12).contains(&month) && (1..=days_in(year, month)).contains(&day),
                "ce jour n'existe pas dans ce mois",
            ),
            ((0..24).contains(&hour), "heure attendue entre 0 et 23"),
            ((0..60).contains(&minute), "minute attendue entre 0 et 59"),
            ((0..60).contains(&second), "seconde attendue entre 0 et 59"),
            (offset.is_none_or(|o| o.abs() < 86_400), "décalage horaire attendu entre -24 h et +24 h"),
        ];
        if let Some((_, why)) = checks.into_iter().find(|(valid, _)| !valid) {
            return Err(why);
        }
        let seconds = (hour * 60 + minute) * 60 + second;
        Ok(Moment { local: days_from(year, month, day) * DAY + seconds * SECOND + micro, offset })
    }
}

impl Moment {
    /// Heure courante, en UTC ou à l'heure de la machine (alors sans fuseau).
    pub(super) fn now(utc: bool) -> Self {
        let now = Timestamp::now();
        let local = now.as_microsecond() + EPOCH_DAYS * DAY;
        if utc {
            return Moment { local, offset: Some(0) };
        }
        let offset = TimeZone::system().to_offset(now).seconds();
        Moment { local: local + i64::from(offset) * SECOND, offset: None }
    }

    pub(super) fn offset(&self) -> Option<i32> {
        self.offset
    }

    fn utc(&self) -> i64 {
        self.local - i64::from(self.offset.unwrap_or(0)) * SECOND
    }

    fn with_local(self, local: i64) -> Result<Self> {
        if (0..END).contains(&local) {
            Ok(Moment { local, ..self })
        } else {
            Err(Error::new("date hors bornes : l'année doit rester entre 1 et 9999"))
        }
    }

    /// Même instant, affiché avec un autre décalage.
    fn at_offset(self, offset: i32) -> Result<Self> {
        Moment { offset: Some(offset), ..self }.with_local(self.utc() + i64::from(offset) * SECOND)
    }

    pub(super) fn fields(&self) -> Fields {
        let (year, month, day) = date_of(self.local.div_euclid(DAY));
        let time = self.local.rem_euclid(DAY);
        let seconds = time / SECOND;
        Fields {
            year,
            month,
            day,
            hour: seconds / 3600,
            minute: seconds / 60 % 60,
            second: seconds % 60,
            micro: time % SECOND,
        }
    }

    /// Jour de la semaine, 0 pour lundi.
    pub(super) fn weekday(&self) -> i64 {
        self.local.div_euclid(DAY) % 7
    }

    pub(super) fn day_of_year(&self) -> i64 {
        self.local.div_euclid(DAY) - days_from(self.fields().year, 1, 1) + 1
    }

    /// Numéro de semaine ISO 8601 : celle qui contient le jeudi.
    pub(super) fn iso_week(&self) -> i64 {
        let thursday = self.local.div_euclid(DAY) - self.weekday() + 3;
        (thursday - days_from(date_of(thursday).0, 1, 1)) / 7 + 1
    }

    /// Lit une date ISO 8601, dans toutes ses variantes usuelles.
    pub(super) fn parse_iso(text: &str) -> Option<Self> {
        // Une majuscule suffit partout ailleurs ; `z` n'est admis qu'en fin.
        let text = text.strip_suffix('z').map_or_else(|| text.to_string(), |body| format!("{body}Z"));
        let separator = date_length(text.as_bytes())?;
        let (year, month, day) = read_date(text.get(..separator)?)?;
        let rest = text.get(separator..)?;
        let mut fields = Fields { year, month, day, hour: 0, minute: 0, second: 0, micro: 0 };
        let mut offset = None;
        // N'importe quel caractère sépare la date de l'heure.
        let time = rest.chars().next().map_or("", |c| &rest[c.len_utf8()..]);
        if !time.is_empty() {
            let zone_at = time.find('-').or_else(|| time.find('+')).or_else(|| time.find('Z'));
            let (clock, zone) = time.split_at(zone_at.unwrap_or(time.len()));
            [fields.hour, fields.minute, fields.second, fields.micro] = read_clock(clock)?;
            offset = match zone {
                "" => None,
                "Z" => Some(0),
                zone => {
                    let [hours, minutes, seconds, micros] = read_clock(&zone[1..])?;
                    let total = (hours * 60 + minutes) * 60 + seconds;
                    if micros != 0 || zone.starts_with('Z') {
                        return None;
                    }
                    Some(if zone.starts_with('-') { -total } else { total } as i32)
                }
            };
        }
        fields.moment(offset).ok()
    }

    pub(super) fn to_iso(self) -> String {
        self.to_string()
    }

    /// Place une date sans fuseau dans `zone`, convertit celle qui en porte un.
    pub(super) fn in_zone(self, zone: &Zone) -> Result<Self> {
        match (zone, self.offset) {
            (Zone::Fixed(offset), None) => Ok(Moment { offset: Some(*offset), ..self }),
            (Zone::Fixed(offset), Some(_)) => self.at_offset(*offset),
            (Zone::Named(zone), None) => {
                let Fields { year, month, day, hour, minute, second, micro } = self.fields();
                let civil = DateTime::new(
                    year as i16,
                    month as i8,
                    day as i8,
                    hour as i8,
                    minute as i8,
                    second as i8,
                    micro as i32 * 1000,
                );
                let civil = civil.map_err(|e| Error::new(e.to_string()))?;
                // Heure inexistante ou répétée à un changement d'heure : le décalage d'avant.
                let offset = match zone.to_ambiguous_timestamp(civil).offset() {
                    AmbiguousOffset::Unambiguous { offset } => offset,
                    AmbiguousOffset::Gap { before, .. } | AmbiguousOffset::Fold { before, .. } => before,
                };
                Ok(Moment { offset: Some(offset.seconds()), ..self })
            }
            (Zone::Named(zone), Some(_)) => {
                let instant = Timestamp::from_microsecond(self.utc() - EPOCH_DAYS * DAY);
                let instant = instant.map_err(|e| Error::new(e.to_string()))?;
                self.at_offset(zone.to_offset(instant).seconds())
            }
        }
    }

    pub(super) fn add_micros(self, amount: i64) -> Result<Self> {
        self.with_local(self.local.saturating_add(amount))
    }

    /// Ajoute des mois ; le 31 janvier plus un mois donne la fin de février.
    pub(super) fn add_months(self, months: i64) -> Result<Self> {
        let fields = self.fields();
        let total = (fields.month - 1).saturating_add(months).clamp(-200_000, 200_000);
        let (year, month) = (fields.year + total.div_euclid(12), total.rem_euclid(12) + 1);
        let day = fields.day.min(days_in(year, month));
        Fields { year, month, day, ..fields }
            .moment(self.offset)
            .map_err(|why| Error::new(format!("date hors bornes après décalage de {months} mois ({why})")))
    }

    pub(super) fn add_weekdays(self, amount: i64) -> Result<Self> {
        let mut moment = self;
        let mut remaining = amount;
        while remaining != 0 {
            moment = moment.add_micros(remaining.signum() * DAY)?;
            if moment.weekday() < 5 {
                remaining -= remaining.signum();
            }
        }
        Ok(moment)
    }

    /// Ajoute une unité nommée.
    pub(super) fn add(self, unit: Unit, amount: i64) -> Result<Self> {
        match unit {
            Unit::Fixed(size) => self.add_micros(amount.saturating_mul(size)),
            Unit::Weekday => self.add_weekdays(amount),
            Unit::Month => self.add_months(amount),
            Unit::Year => self.add_months(amount.saturating_mul(12)),
        }
    }

    /// Microsecondes jusqu'à `end`. Une date avec fuseau et une sans ne se comparent pas.
    fn until(&self, end: &Moment) -> Result<i64> {
        if self.offset.is_none() != end.offset.is_none() {
            return Err(Error::new(format!(
                "écart impossible : une date porte un fuseau horaire et l'autre non ({}, {})",
                str_repr(&self.to_iso()),
                str_repr(&end.to_iso())
            )));
        }
        Ok(end.utc() - self.utc())
    }

    /// Nombre d'unités entières jusqu'à `end`, négatif s'il est antérieur.
    pub(super) fn diff(&self, end: &Moment, unit: Unit) -> Result<i64> {
        let gap = self.until(end)?;
        Ok(match unit {
            Unit::Fixed(size) => gap / size,
            Unit::Weekday => {
                let days = gap / DAY;
                let today = self.local.div_euclid(DAY);
                let rest = (1..=days.abs() % 7).filter(|n| (today + days.signum() * n).rem_euclid(7) < 5);
                days.signum() * (days.abs() / 7 * 5 + rest.count() as i64)
            }
            Unit::Month => self.whole_months(end)?,
            Unit::Year => self.whole_months(end)? / 12,
        })
    }

    fn whole_months(&self, end: &Moment) -> Result<i64> {
        let end = self.offset.map_or(Ok(*end), |offset| end.at_offset(offset))?;
        let (a, b) = (self.fields(), end.fields());
        let within = |f: &Fields| (f.day, f.hour, f.minute, f.second, f.micro);
        let months = (b.year - a.year) * 12 + b.month - a.month;
        Ok(match within(&b).cmp(&within(&a)) {
            std::cmp::Ordering::Less if months > 0 => months - 1,
            std::cmp::Ordering::Greater if months < 0 => months + 1,
            _ => months,
        })
    }

    /// Écart décomposé, chaque unité complétant la précédente.
    pub(super) fn duration(&self, end: &Moment) -> Result<Value> {
        let negative = self.until(end)? < 0;
        let (first, second) = if negative { (end, self) } else { (self, end) };
        let months = first.whole_months(second)?;
        let rest = first.add_months(months)?.until(second)?;
        let seconds = rest.rem_euclid(DAY) / SECOND;
        Ok(Value::object([
            ("negative", Value::from(negative)),
            ("years", Value::from(months / 12)),
            ("months", Value::from(months % 12)),
            ("days", Value::from(rest.div_euclid(DAY))),
            ("hours", Value::from(seconds / 3600)),
            ("minutes", Value::from(seconds / 60 % 60)),
            ("seconds", Value::from(seconds % 60)),
        ]))
    }

    /// Premier instant de la période.
    pub(super) fn start_of(self, period: Period) -> Result<Self> {
        let fields = self.fields();
        let day = self.local.div_euclid(DAY);
        let start = match period {
            Period::Fixed(size) => self.local.div_euclid(size) * size,
            Period::Week => (day - self.weekday()) * DAY,
            Period::Months(12) => days_from(fields.year, 1, 1) * DAY,
            Period::Months(count) => days_from(fields.year, (fields.month - 1) / count * count + 1, 1) * DAY,
        };
        self.with_local(start)
    }

    /// Dernière microseconde de la période.
    pub(super) fn end_of(self, period: Period) -> Result<Self> {
        let start = self.start_of(period)?;
        let next = match period {
            Period::Fixed(size) => start.local + size,
            Period::Week => start.local + 7 * DAY,
            Period::Months(count) => {
                let Fields { year, month, .. } = start.fields();
                let month = month + count;
                days_from(year + (month - 1) / 12, (month - 1) % 12 + 1, 1) * DAY
            }
        };
        self.with_local(next - 1)
    }
}

impl fmt::Display for Moment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let t = self.fields();
        write!(f, "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}", t.year, t.month, t.day, t.hour, t.minute, t.second)?;
        if t.micro != 0 {
            write!(f, ".{:06}", t.micro)?;
        }
        if let Some(offset) = self.offset {
            let sign = if offset < 0 { '-' } else { '+' };
            let size = offset.abs();
            write!(f, "{sign}{:02}:{:02}", size / 3600, size / 60 % 60)?;
            if size % 60 != 0 {
                write!(f, ":{:02}", size % 60)?;
            }
        }
        Ok(())
    }
}

/// Unité d'un décalage ou d'un écart.
#[derive(Debug, Clone, Copy)]
pub(super) enum Unit {
    /// Durée fixe, en microsecondes.
    Fixed(i64),
    Weekday,
    Month,
    Year,
}

impl Unit {
    pub(super) fn parse(text: &Value) -> Result<Self> {
        let name = option_name(text);
        let known = |name: &str| {
            Some(match name {
                "second" => Unit::Fixed(SECOND),
                "minute" => Unit::Fixed(60 * SECOND),
                "hour" => Unit::Fixed(3600 * SECOND),
                "day" => Unit::Fixed(DAY),
                "week" => Unit::Fixed(7 * DAY),
                "weekday" => Unit::Weekday,
                "month" => Unit::Month,
                "year" => Unit::Year,
                _ => return None,
            })
        };
        known(&name).or_else(|| known(name.strip_suffix('s')?)).ok_or_else(|| {
            Error::new(format!(
                "unité de date inconnue : {} (attendu : second, minute, hour, day, week, weekday, month, year)",
                str_repr(&text.to_text())
            ))
        })
    }
}

/// Période du calendrier.
#[derive(Debug, Clone, Copy)]
pub(super) enum Period {
    /// Durée fixe alignée sur minuit, en microsecondes.
    Fixed(i64),
    Week,
    /// Un, trois ou douze mois.
    Months(i64),
}

impl Period {
    pub(super) fn parse(text: &Value) -> Result<Self> {
        Ok(match &*option_name(text) {
            "year" => Period::Months(12),
            "quarter" => Period::Months(3),
            "month" => Period::Months(1),
            "week" => Period::Week,
            "day" => Period::Fixed(DAY),
            "hour" => Period::Fixed(3600 * SECOND),
            "minute" => Period::Fixed(60 * SECOND),
            _ => {
                return Err(Error::new(format!(
                    "unité de période inconnue : {} (attendu : year, quarter, month, week, day, hour, minute)",
                    str_repr(&text.to_text())
                )));
            }
        })
    }
}

impl Zone {
    /// Lit `UTC`, `Z`, un décalage fixe (`+02:00`) ou un nom IANA.
    pub(super) fn parse(text: &str) -> Result<Self> {
        if text.eq_ignore_ascii_case("z") || text.eq_ignore_ascii_case("utc") {
            return Ok(Zone::Fixed(0));
        }
        let zone = if text.starts_with(['+', '-']) {
            fixed_offset(text).map(Zone::Fixed)
        } else {
            TimeZone::get(text).ok().map(Zone::Named)
        };
        zone.ok_or_else(|| {
            Error::new(format!(
                "fuseau horaire inconnu : {} (nom IANA comme 'Europe/Paris', 'UTC', ou décalage fixe '+02:00')",
                str_repr(text)
            ))
        })
    }
}

/// `+2`, `+02`, `+0200` ou `+02:00`, en secondes.
fn fixed_offset(text: &str) -> Option<i32> {
    let body = &text[1..];
    let (hours, minutes) = match body.split_once(':') {
        Some((hours, minutes)) if minutes.len() == 2 => (hours, minutes),
        Some((hours, "")) => (hours, "0"),
        Some(_) => return None,
        None if body.len() > 2 => body.split_at_checked(body.len() - 2)?,
        None => (body, "0"),
    };
    if !(1..=2).contains(&hours.len()) || !body.bytes().all(|b| b.is_ascii_digit() || b == b':') {
        return None;
    }
    let seconds = (hours.parse::<i32>().ok()? * 60 + minutes.parse::<i32>().ok()?) * 60;
    (seconds < 86_400).then_some(if text.starts_with('-') { -seconds } else { seconds })
}

/// Longueur de la partie date : `AAAA-MM-JJ`, `AAAAMMJJ` ou une date en semaines.
fn date_length(text: &[u8]) -> Option<usize> {
    let digit = |at: usize| text.get(at).is_some_and(u8::is_ascii_digit);
    match (text.get(4)?, text.get(5)?) {
        // AAAA-Www-J ; un chiffre à la suite serait une heure collée à `AAAA-Www`.
        (b'-', b'W') if text.get(8) == Some(&b'-') => Some(if digit(10) { 8 } else { 10 }),
        (b'-', b'W') => Some(8),
        (b'-', _) => Some(10),
        (b'W', _) => {
            let end = (7..text.len()).find(|at| !digit(*at)).unwrap_or(text.len());
            Some(if end < 9 {
                end
            } else if end % 2 == 0 {
                7
            } else {
                8
            })
        }
        _ if text.len() == 7 => Some(7),
        _ => Some(8),
    }
}

/// Entier de `size` chiffres ASCII en tête, et le reste du texte.
fn take_digits(text: &str, size: usize) -> Option<(i64, &str)> {
    let (digits, rest) = text.split_at_checked(size)?;
    let valid = digits.bytes().all(|b| b.is_ascii_digit());
    Some((valid.then(|| digits.parse().ok())??, rest))
}

fn read_date(text: &str) -> Option<(i64, i64, i64)> {
    let (year, rest) = take_digits(text, 4)?;
    let separator = if rest.starts_with('-') { "-" } else { "" };
    let rest = rest.strip_prefix(separator)?;
    if let Some(rest) = rest.strip_prefix('W') {
        let (week, rest) = take_digits(rest, 2)?;
        let day = if rest.is_empty() { 1 } else { take_digits(rest.strip_prefix(separator)?, 1)?.0 };
        // La semaine 1 contient le 4 janvier.
        let fourth = days_from(year, 1, 4);
        let monday = fourth - fourth.rem_euclid(7) + (week - 1) * 7;
        let same_year = date_of(monday + 3).0 == year;
        return ((1..=53).contains(&week) && (1..=7).contains(&day) && same_year).then(|| date_of(monday + day - 1));
    }
    let (month, rest) = take_digits(rest, 2)?;
    let (day, rest) = take_digits(rest.strip_prefix(separator)?, 2)?;
    rest.is_empty().then_some((year, month, day))
}

/// `HH[:MM[:SS[.fff]]]`, avec ou sans deux-points : heures, minutes, secondes, microsecondes.
fn read_clock(text: &str) -> Option<[i64; 4]> {
    let mut parts = [0; 4];
    let (hour, mut rest) = take_digits(text, 2)?;
    parts[0] = hour;
    let separator = if rest.starts_with(':') { ":" } else { "" };
    for part in &mut parts[1..3] {
        if rest.is_empty() {
            return Some(parts);
        }
        (*part, rest) = take_digits(rest.strip_prefix(separator)?, 2)?;
    }
    if rest.is_empty() {
        return Some(parts);
    }
    let fraction = rest.strip_prefix(['.', ','])?;
    if fraction.is_empty() || !fraction.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    parts[3] = format!("{fraction:0<6}")[..6].parse().ok()?;
    Some(parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn iso(text: &str) -> Option<String> {
        Moment::parse_iso(text).map(Moment::to_iso)
    }

    #[test]
    fn reads_iso_variants() {
        for (text, expected) in [
            ("2024-02-29", Some("2024-02-29T00:00:00")),
            ("2023-02-29", None),
            ("20240229T0102", Some("2024-02-29T01:02:00")),
            ("2024-W01-1", Some("2024-01-01T00:00:00")),
            ("2024W011T10", Some("2024-01-01T10:00:00")),
            ("2024-01-02 03:04:05.5Z", Some("2024-01-02T03:04:05.500000+00:00")),
            ("2024-01-02T03:04:05,1234567-0330", Some("2024-01-02T03:04:05.123456-03:30")),
            ("2024-01-02T03:04z", Some("2024-01-02T03:04:00+00:00")),
            ("2024-01-02T25:00", None),
            ("2024-1-2", None),
            ("éééé-01-02", None),
            ("", None),
        ] {
            assert_eq!(iso(text).as_deref(), expected, "{text}");
        }
    }

    #[test]
    fn calendar_round_trips() {
        for days in (0..3_652_059).step_by(97).chain([0, 3_652_058]) {
            let (year, month, day) = date_of(days);
            assert_eq!(days_from(year, month, day), days);
        }
        assert_eq!(date_of(0), (1, 1, 1));
        assert_eq!(days_from(1970, 1, 1), EPOCH_DAYS);
    }

    #[test]
    fn follows_daylight_saving() {
        let paris = Zone::parse("Europe/Paris").unwrap();
        let place = |text: &str| Moment::parse_iso(text).unwrap().in_zone(&paris).unwrap().to_iso();
        assert_eq!(place("2024-07-01T12:00:00Z"), "2024-07-01T14:00:00+02:00");
        assert_eq!(place("2024-01-01T12:00:00"), "2024-01-01T12:00:00+01:00");
        assert_eq!(place("2024-10-27T02:30:00"), "2024-10-27T02:30:00+02:00");
        assert_eq!(place("2024-03-31T02:30:00"), "2024-03-31T02:30:00+01:00");
        assert_eq!(place("2024-10-27T01:30:00Z"), "2024-10-27T02:30:00+01:00");
    }
}
