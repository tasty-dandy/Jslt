//! Conventions d'écriture par culture.

use super::prelude::*;

/// Nombres, monnaie, noms et masques d'une culture.
#[derive(Debug)]
pub(super) struct Culture {
    name: &'static str,
    pub(super) decimal: &'static str,
    pub(super) group: &'static str,
    /// Montant, `n` tenant la place du nombre.
    pub(super) currency: &'static str,
    pub(super) percent: &'static str,
    /// Du lundi au dimanche.
    pub(super) days: [&'static str; 7],
    pub(super) days_abbr: [&'static str; 7],
    pub(super) months: [&'static str; 12],
    pub(super) months_abbr: [&'static str; 12],
    pub(super) am: &'static str,
    pub(super) pm: &'static str,
    pub(super) date_separator: &'static str,
    pub(super) short_date: &'static str,
    pub(super) long_date: &'static str,
    pub(super) short_time: &'static str,
    pub(super) long_time: &'static str,
}

const INVARIANT: Culture = Culture {
    name: "",
    decimal: ".",
    group: ",",
    currency: "¤n",
    percent: "n %",
    days: ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"],
    days_abbr: ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"],
    months: [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ],
    months_abbr: ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"],
    am: "AM",
    pm: "PM",
    date_separator: "/",
    short_date: "MM/dd/yyyy",
    long_date: "dddd, dd MMMM yyyy",
    short_time: "HH:mm",
    long_time: "HH:mm:ss",
};

static CULTURES: [Culture; 7] = [
    INVARIANT,
    Culture {
        name: "de-de",
        decimal: ",",
        group: ".",
        currency: "n\u{a0}€",
        percent: "n\u{a0}%",
        days: ["Montag", "Dienstag", "Mittwoch", "Donnerstag", "Freitag", "Samstag", "Sonntag"],
        days_abbr: ["Mo.", "Di.", "Mi.", "Do.", "Fr.", "Sa.", "So."],
        months: [
            "Januar",
            "Februar",
            "März",
            "April",
            "Mai",
            "Juni",
            "Juli",
            "August",
            "September",
            "Oktober",
            "November",
            "Dezember",
        ],
        months_abbr: ["Jan.", "Feb.", "März", "Apr.", "Mai", "Juni", "Juli", "Aug.", "Sept.", "Okt.", "Nov.", "Dez."],
        am: "",
        pm: "",
        date_separator: ".",
        short_date: "dd.MM.yyyy",
        long_date: "dddd, d. MMMM yyyy",
        ..INVARIANT
    },
    Culture {
        name: "en-gb",
        currency: "£n",
        percent: "n%",
        am: "am",
        pm: "pm",
        short_date: "dd/MM/yyyy",
        long_date: "dddd d MMMM yyyy",
        ..INVARIANT
    },
    Culture {
        name: "en-us",
        currency: "$n",
        percent: "n%",
        short_date: "M/d/yyyy",
        long_date: "dddd, MMMM d, yyyy",
        short_time: "h:mm tt",
        long_time: "h:mm:ss tt",
        ..INVARIANT
    },
    Culture {
        name: "es-es",
        decimal: ",",
        group: ".",
        currency: "n\u{a0}€",
        percent: "n\u{a0}%",
        days: ["lunes", "martes", "miércoles", "jueves", "viernes", "sábado", "domingo"],
        days_abbr: ["lun", "mar", "mié", "jue", "vie", "sáb", "dom"],
        months: [
            "enero",
            "febrero",
            "marzo",
            "abril",
            "mayo",
            "junio",
            "julio",
            "agosto",
            "septiembre",
            "octubre",
            "noviembre",
            "diciembre",
        ],
        months_abbr: ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sept", "oct", "nov", "dic"],
        am: "a. m.",
        pm: "p. m.",
        short_date: "dd/MM/yyyy",
        long_date: "dddd, d 'de' MMMM 'de' yyyy",
        short_time: "H:mm",
        long_time: "H:mm:ss",
        ..INVARIANT
    },
    Culture {
        name: "fr-fr",
        decimal: ",",
        group: "\u{202f}",
        currency: "n\u{a0}€",
        percent: "n\u{a0}%",
        days: ["lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche"],
        days_abbr: ["lun.", "mar.", "mer.", "jeu.", "ven.", "sam.", "dim."],
        months: [
            "janvier",
            "février",
            "mars",
            "avril",
            "mai",
            "juin",
            "juillet",
            "août",
            "septembre",
            "octobre",
            "novembre",
            "décembre",
        ],
        months_abbr: [
            "janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc.",
        ],
        am: "",
        pm: "",
        short_date: "dd/MM/yyyy",
        long_date: "dddd d MMMM yyyy",
        ..INVARIANT
    },
    Culture {
        name: "it-it",
        decimal: ",",
        group: ".",
        currency: "n\u{a0}€",
        percent: "n%",
        days: ["lunedì", "martedì", "mercoledì", "giovedì", "venerdì", "sabato", "domenica"],
        days_abbr: ["lun", "mar", "mer", "gio", "ven", "sab", "dom"],
        months: [
            "gennaio",
            "febbraio",
            "marzo",
            "aprile",
            "maggio",
            "giugno",
            "luglio",
            "agosto",
            "settembre",
            "ottobre",
            "novembre",
            "dicembre",
        ],
        months_abbr: ["gen", "feb", "mar", "apr", "mag", "giu", "lug", "ago", "set", "ott", "nov", "dic"],
        am: "",
        pm: "",
        short_date: "dd/MM/yyyy",
        long_date: "dddd d MMMM yyyy",
        ..INVARIANT
    },
];

/// Culture nommée par un template ; absente, l'invariante.
pub(super) fn culture(name: &Value) -> Result<&'static Culture> {
    let key = option_name(name);
    let key = if key == "invariant" { "" } else { &key };
    CULTURES.iter().find(|culture| culture.name == key).ok_or_else(|| {
        let supported: Vec<&str> = CULTURES[1..].iter().map(|culture| culture.name).collect();
        Error::new(format!(
            "culture non prise en charge par format : {} (invariante, {})",
            name.repr(),
            supported.join(", ")
        ))
    })
}
