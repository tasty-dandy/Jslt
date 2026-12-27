//! Découpage d'un texte HTML en balises, textes et commentaires.
//!
//! Suit la norme HTML sur les limites d'une balise et sur le contenu brut de
//! `<script>` ou `<title>`, sans corriger la structure du document. Une entité
//! du texte ressort telle quelle, son `;` final rétabli s'il manquait.

use std::borrow::Cow;

/// Éléments dont le contenu n'est que du texte.
const RAW: [&str; 7] = ["script", "style", "xmp", "iframe", "noembed", "noframes", "plaintext"];

/// Éléments dont le contenu est du texte où les entités gardent leur sens.
const RAW_WITH_ENTITIES: [&str; 2] = ["textarea", "title"];

#[derive(Debug, PartialEq)]
pub enum Token<'t> {
    Text(Cow<'t, str>),
    /// Commentaire ou `<!DOCTYPE>`, délimiteurs compris.
    Comment(String),
    /// Balise ouvrante ; `closed` : elle se termine par `/>`.
    Start {
        name: &'t str,
        attributes: Vec<(String, String)>,
        closed: bool,
    },
    /// Balise fermante, nom en minuscules.
    End(String),
}

pub fn tokenize(html: &str) -> Vec<Token<'_>> {
    let mut tokenizer = Tokenizer { html, at: 0, raw: None, tokens: Vec::new() };
    while tokenizer.at < html.len() {
        tokenizer.step();
    }
    tokenizer.tokens
}

struct Tokenizer<'t> {
    html: &'t str,
    at: usize,
    /// Élément à contenu brut en cours : seule sa balise fermante l'interrompt.
    raw: Option<String>,
    tokens: Vec<Token<'t>>,
}

fn is_blank(byte: u8) -> bool {
    matches!(byte, b'\t' | b'\n' | b'\r' | b'\x0c' | b' ')
}

fn starts_with_letter(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_alphabetic())
}

/// Longueur du début de `text` dont chaque octet satisfait `accept`.
fn span(text: &str, accept: impl Fn(u8) -> bool) -> usize {
    text.bytes().position(|byte| !accept(byte)).unwrap_or(text.len())
}

/// Longueur des blancs et des `/` qui séparent deux attributs, sans le `/` de `/>`.
fn separators(text: &str) -> usize {
    let bytes = text.as_bytes();
    (0..bytes.len())
        .find(|&i| !(is_blank(bytes[i]) || bytes[i] == b'/' && bytes.get(i + 1) != Some(&b'>')))
        .unwrap_or(bytes.len())
}

impl<'t> Tokenizer<'t> {
    fn step(&mut self) {
        let start = self.at;
        let Some(stop) = self.next_markup() else {
            self.text(self.html.len());
            return;
        };
        self.text(stop);
        let rest = &self.html[stop..];
        let end = if rest.starts_with('&') {
            self.reference(rest)
        } else if starts_with_letter(&rest[1..]) {
            self.start_tag(rest)
        } else if rest.starts_with("</") {
            self.end_tag(rest)
        } else if rest.starts_with("<!--") {
            self.comment(rest)
        } else if rest.starts_with("<?") {
            rest.find('>').map_or(rest.len(), |end| end + 1)
        } else if rest.starts_with("<!") {
            self.declaration(rest)
        } else {
            self.tokens.push(Token::Text("<".into()));
            1
        };
        self.at = stop + end;
        debug_assert!(self.at > start);
    }

    /// Émet le texte qui précède `stop`.
    fn text(&mut self, stop: usize) {
        if stop > self.at {
            self.tokens.push(Token::Text(self.html[self.at..stop].into()));
        }
        self.at = stop;
    }

    /// Position du prochain `<` ou `&` significatif.
    fn next_markup(&self) -> Option<usize> {
        let rest = &self.html[self.at..];
        let Some(raw) = &self.raw else {
            return rest.find(['<', '&']).map(|i| self.at + i);
        };
        let entities = RAW_WITH_ENTITIES.contains(&raw.as_str());
        let closes = |after: &str| {
            let name = after.as_bytes().get(1..raw.len() + 1);
            after.starts_with('/')
                && name.is_some_and(|name| name.eq_ignore_ascii_case(raw.as_bytes()))
                && after.as_bytes().get(raw.len() + 1).is_some_and(|&b| is_blank(b) || b == b'/' || b == b'>')
        };
        let found = rest
            .match_indices(['<', '&'])
            .find(|(i, mark)| if *mark == "&" { entities } else { raw != "plaintext" && closes(&rest[i + 1..]) });
        found.map(|(i, _)| self.at + i)
    }

    /// Entité `&nom;` ou `&#123;`.
    fn reference(&mut self, rest: &'t str) -> usize {
        let numeric = rest.starts_with("&#");
        let body = &rest[1..];
        let length = if numeric {
            let hexadecimal = body[1..].starts_with(['x', 'X']);
            let prefix = 1 + hexadecimal as usize;
            let digits = span(&body[prefix..], |b| b.is_ascii_hexdigit());
            let valid =
                digits > 0 && (hexadecimal || body[prefix..prefix + digits].bytes().all(|b| b.is_ascii_digit()));
            if valid { prefix + digits } else { 0 }
        } else if starts_with_letter(body) {
            span(body, |b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.'))
        } else {
            0
        };
        if length == 0 {
            let mark = if numeric { "&#" } else { "&" };
            self.tokens.push(Token::Text(mark.into()));
            return mark.len();
        }
        self.tokens.push(Token::Text(format!("&{};", &body[..length]).into()));
        1 + length + body[length..].starts_with(';') as usize
    }

    fn start_tag(&mut self, rest: &'t str) -> usize {
        let inside = &rest[1..];
        let name = &inside[..span(inside, |b| !is_blank(b) && !matches!(b, b'/' | b'>'))];
        let mut at = 1 + name.len();
        at += separators(&rest[at..]);
        let mut attributes = Vec::new();
        while let Some((attribute, length)) = attribute(&rest[at..]) {
            attributes.push(attribute);
            at += length;
            let gap = separators(&rest[at..]);
            // Deux attributs se séparent par un blanc, une barre ou un guillemet.
            let quoted = rest[..at].ends_with(['"', '\'']);
            at += gap;
            if gap == 0 && !quoted {
                break;
            }
        }
        let closed = rest[at..].starts_with("/>");
        if !closed && !rest[at..].starts_with('>') {
            // Balise jamais terminée : la fin du document est perdue avec elle.
            return rest.len();
        }
        let lower = name.to_lowercase();
        if !closed && (RAW.contains(&lower.as_str()) || RAW_WITH_ENTITIES.contains(&lower.as_str())) {
            self.raw = Some(lower);
        }
        self.tokens.push(Token::Start { name, attributes, closed });
        at + 1 + closed as usize
    }

    fn end_tag(&mut self, rest: &'t str) -> usize {
        let inside = &rest[2..];
        if inside.is_empty() {
            self.tokens.push(Token::Text("</".into()));
            return rest.len();
        }
        if inside.starts_with('>') {
            return 3;
        }
        if !starts_with_letter(inside) {
            return self.bogus_comment(rest);
        }
        let name = &inside[..span(inside, |b| !is_blank(b) && !matches!(b, b'/' | b'>'))];
        let mut at = 2 + name.len();
        // Une balise fermante peut porter des attributs, sans effet.
        loop {
            at += span(&rest[at..], |b| is_blank(b) || b == b'/');
            let Some((_, length)) = attribute(&rest[at..]).filter(|_| {
                rest[..at].ends_with(|c: char| matches!(c, '"' | '\'' | '/') || c.is_ascii() && is_blank(c as u8))
            }) else {
                break;
            };
            at += length;
        }
        if !rest[at..].starts_with('>') {
            return rest.len();
        }
        self.tokens.push(Token::End(name.to_lowercase()));
        self.raw = None;
        at + 1
    }

    fn comment(&mut self, rest: &str) -> usize {
        let inside = &rest[4..];
        // `<!-->` et `<!--->` sont des commentaires vides.
        let empty = [">", "->"].iter().find(|end| inside.starts_with(**end)).map(|end| (0, end.len()));
        let end = empty.or_else(|| {
            inside.match_indices("--").find_map(|(i, _)| {
                let after = &inside[i + 2..];
                ["!>", ">"].iter().find(|end| after.starts_with(**end)).map(|end| (i, end.len() + 2))
            })
        });
        let (length, closing) = end.unwrap_or_else(|| {
            let suffix = ["--!", "--", "-"].iter().find(|end| inside.ends_with(**end)).map_or(0, |end| end.len());
            (inside.len() - suffix, suffix)
        });
        self.tokens.push(Token::Comment(format!("<!--{}-->", &inside[..length])));
        4 + length + closing
    }

    fn declaration(&mut self, rest: &str) -> usize {
        if let Some(section) = rest.strip_prefix("<![CDATA[") {
            return section.find("]]>").map_or(rest.len(), |end| 9 + end + 3);
        }
        if !rest.as_bytes().get(..9).is_some_and(|start| start.eq_ignore_ascii_case(b"<!doctype")) {
            return self.bogus_comment(rest);
        }
        let end = rest.find('>').unwrap_or(rest.len());
        self.tokens.push(Token::Comment(format!("{}>", &rest[..end])));
        (end + 1).min(rest.len())
    }

    /// `<!…>` ou `</…>` sans signification : un commentaire.
    fn bogus_comment(&mut self, rest: &str) -> usize {
        let end = rest.find('>').unwrap_or(rest.len());
        self.tokens.push(Token::Comment(format!("<!--{}-->", &rest[2..end])));
        (end + 1).min(rest.len())
    }
}

/// Attribut en tête de `text`, avec sa longueur.
fn attribute(text: &str) -> Option<((String, String), usize)> {
    let first = text.chars().next().filter(|&c| !matches!(c, '/' | '>') && !(c.is_ascii() && is_blank(c as u8)))?;
    let name_end =
        first.len_utf8() + span(&text[first.len_utf8()..], |b| !is_blank(b) && !matches!(b, b'/' | b'=' | b'>'));
    let name = text[..name_end].to_lowercase();
    let bare = (name.clone(), String::new());
    let equals = name_end + span(&text[name_end..], is_blank);
    if !text[equals..].starts_with('=') {
        return Some((bare, name_end));
    }
    let blanks = span(&text[equals + 1..], is_blank);
    let start = equals + 1 + blanks;
    let value = &text[start..];
    let (raw, end) = match value.chars().next().filter(|c| matches!(c, '"' | '\'')) {
        Some(quote) => match value[1..].find(quote) {
            Some(length) => (&value[1..1 + length], start + length + 2),
            // Guillemet jamais refermé : la valeur est vide.
            None if blanks > 0 => return Some((bare, start - 1)),
            None => return Some((bare, name_end)),
        },
        None => {
            let length = span(value, |b| !is_blank(b) && b != b'>');
            (&value[..length], start + length)
        }
    };
    Some(((name, htmlize::unescape_attribute(raw).into_owned()), end))
}
