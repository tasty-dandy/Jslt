//! Encodages et empreintes.

use base64::Engine;
use base64::alphabet;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig, general_purpose::STANDARD};
use hmac::{Hmac, KeyInit, Mac};
use sha2::{Digest, Sha256, Sha512};

use super::prelude::*;

/// `null` reste `null` ; toute autre valeur est prise en texte.
fn on_text(args: &Args<'_>, body: impl FnOnce(&str) -> Result<Value>) -> Result<Value> {
    match args.get(0) {
        Value::Null => Ok(Value::Null),
        token => body(&token.to_text()),
    }
}

fn hex(bytes: &[u8]) -> Value {
    Value::from(bytes.iter().map(|byte| format!("{byte:02x}")).collect::<String>())
}

fn utf8(bytes: Vec<u8>) -> Result<String> {
    String::from_utf8(bytes).map_err(|e| Error::runtime("UnicodeDecodeError", e.to_string()))
}

fn tobase64(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_text(args, |text| Ok(Value::from(STANDARD.encode(text))))
}

/// Décodage tolérant : les caractères étrangers à l'alphabet (sauts de ligne…)
/// sont ignorés, mais le remplissage `=` doit être complet.
fn frombase64(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    const ENGINE: GeneralPurpose = GeneralPurpose::new(
        &alphabet::STANDARD,
        GeneralPurposeConfig::new()
            .with_decode_allow_trailing_bits(true)
            .with_decode_padding_mode(DecodePaddingMode::RequireNone),
    );
    on_text(args, |text| {
        if !text.is_ascii() {
            return Err(Error::new(format!("base64 illisible : {}", args.get(0).repr())));
        }
        let mut data = Vec::new();
        let mut padding = 0;
        for byte in text.bytes() {
            match byte {
                b'=' if data.len() % 4 >= 2 => {
                    padding += 1;
                    if data.len() % 4 + padding >= 4 {
                        break;
                    }
                }
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'+' | b'/' => {
                    data.push(byte);
                    padding = 0;
                }
                _ => {}
            }
        }
        let invalid = |message: &str| Error::runtime("Error", message);
        match data.len() % 4 {
            0 => {}
            1 => return Err(invalid("Invalid base64-encoded string")),
            rest if rest + padding < 4 => return Err(invalid("Incorrect padding")),
            _ => {}
        }
        let bytes = ENGINE.decode(&data).map_err(|e| invalid(&e.to_string()))?;
        utf8(bytes).map(Value::from)
    })
}

fn crc32(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_text(args, |text| Ok(Value::from(crc32fast::hash(text.as_bytes()))))
}

fn sha256(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_text(args, |text| Ok(hex(&Sha256::digest(text))))
}

fn sha512(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_text(args, |text| Ok(hex(&Sha512::digest(text))))
}

fn md5(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_text(args, |text| Ok(hex(&md5::Md5::digest(text))))
}

fn sha1(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_text(args, |text| Ok(hex(&sha1::Sha1::digest(text))))
}

fn hmacsha256(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_text(args, |text| {
        let key = args.get(1).to_text();
        if key.is_empty() {
            return Err(Error::new("hmacsha256 attend une clé secrète non vide"));
        }
        let mut mac = Hmac::<Sha256>::new_from_slice(key.as_bytes()).map_err(|e| Error::new(e.to_string()))?;
        mac.update(text.as_bytes());
        Ok(hex(&mac.finalize().into_bytes()))
    })
}

fn urlencode(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let mode = args.get(1);
    let safe: &[u8] = match &*option_name(mode) {
        "" if mode.to_text().is_empty() => b"",
        "all" => b"",
        "path" => b"/",
        _ => {
            return Err(Error::new(format!("mode d'encodage d'URL inconnu : {} (attendu : all, path)", mode.repr())));
        }
    };
    on_text(args, |text| {
        let mut out = String::with_capacity(text.len());
        for byte in text.bytes() {
            if byte.is_ascii_alphanumeric() || b"_.-~".contains(&byte) || safe.contains(&byte) {
                out.push(byte as char);
            } else {
                out.push_str(&format!("%{byte:02X}"));
            }
        }
        Ok(Value::from(out))
    })
}

fn urldecode(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_text(args, |text| {
        let bytes = text.as_bytes();
        let mut out = Vec::with_capacity(bytes.len());
        let mut at = 0;
        while at < bytes.len() {
            let digit = |index: usize| bytes.get(index).and_then(|b| (*b as char).to_digit(16));
            match (bytes[at], digit(at + 1), digit(at + 2)) {
                (b'%', Some(high), Some(low)) => {
                    out.push((high * 16 + low) as u8);
                    at += 3;
                }
                (byte, ..) => {
                    out.push(byte);
                    at += 1;
                }
            }
        }
        Ok(Value::from(String::from_utf8_lossy(&out).into_owned()))
    })
}

fn htmlescape(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_text(args, |text| {
        let mut out = String::with_capacity(text.len());
        for c in text.chars() {
            match c {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                '"' => out.push_str("&quot;"),
                '\'' => out.push_str("&#x27;"),
                c => out.push(c),
            }
        }
        Ok(Value::from(out))
    })
}

fn htmlunescape(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_text(args, |text| Ok(Value::from(htmlize::unescape(text).into_owned())))
}

fn hexencode(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_text(args, |text| Ok(hex(text.as_bytes())))
}

fn hexdecode(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_text(args, |text| {
        let unreadable = || Error::new(format!("hexadécimal illisible : {}", args.get(0).repr()));
        let mut bytes = Vec::new();
        // Les espaces sont admis entre deux octets, pas au milieu d'un.
        for run in text.split(|c: char| c.is_ascii_whitespace() || c == '\x0b') {
            if run.len() % 2 != 0 || !run.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(unreadable());
            }
            for start in (0..run.len()).step_by(2) {
                bytes.push(u8::from_str_radix(&run[start..start + 2], 16).map_err(|_| unreadable())?);
            }
        }
        utf8(bytes).map(Value::from).map_err(|_| unreadable())
    })
}

pub(super) fn functions() -> Vec<FunctionInfo> {
    vec![
        FunctionInfo::new("crc32(token)", crc32).describe(
            "Somme de contrôle CRC32 d'une valeur (entier non signé)",
            "CRC32 checksum of a value (unsigned integer)",
        ),
        FunctionInfo::new("frombase64(token)", frombase64)
            .describe("Décode un texte Base64 en texte UTF-8", "Decodes Base64 text into UTF-8 text"),
        FunctionInfo::new("hexdecode(token)", hexdecode)
            .describe("Relit un texte hexadécimal en chaîne UTF-8", "Reads hexadecimal text back into a UTF-8 string"),
        FunctionInfo::new("hexencode(token)", hexencode).describe(
            "Écrit les octets UTF-8 d'une valeur en hexadécimal",
            "Writes the UTF-8 bytes of a value in hexadecimal",
        ),
        FunctionInfo::new("hmacsha256(token, key)", hmacsha256).describe(
            "Signature HMAC-SHA256 d'une valeur avec une clé secrète, en hexadécimal",
            "HMAC-SHA256 signature of a value with a secret key, in hexadecimal",
        ),
        FunctionInfo::new("htmlescape(token)", htmlescape).describe(
            "Échappe les caractères qui ont un sens en HTML (< > & \" ')",
            "Escapes the characters that mean something in HTML (< > & \" ')",
        ),
        FunctionInfo::new("htmlunescape(token)", htmlunescape).describe(
            "Remplace les entités HTML (&amp;, &lt;…) par leurs caractères",
            "Replaces HTML entities (&amp;, &lt;…) with their characters",
        ),
        FunctionInfo::new("md5(token)", md5).describe(
            "Empreinte MD5 d'une valeur, en hexadécimal (identité, pas signature)",
            "MD5 digest of a value, in hexadecimal (identity, not signature)",
        ),
        FunctionInfo::new("sha1(token)", sha1).describe(
            "Empreinte SHA-1 d'une valeur, en hexadécimal (identité, pas signature)",
            "SHA-1 digest of a value, in hexadecimal (identity, not signature)",
        ),
        FunctionInfo::new("sha256(token)", sha256)
            .describe("Empreinte SHA-256 d'une valeur, en hexadécimal", "SHA-256 digest of a value, in hexadecimal"),
        FunctionInfo::new("sha512(token)", sha512)
            .describe("Empreinte SHA-512 d'une valeur, en hexadécimal", "SHA-512 digest of a value, in hexadecimal"),
        FunctionInfo::new("tobase64(token)", tobase64).describe(
            "Encode une valeur en Base64 (texte UTF-8 ; objet ou tableau sérialisé en JSON)",
            "Encodes a value in Base64 (UTF-8 text; object or array serialised as JSON)",
        ),
        FunctionInfo::new("urldecode(token)", urldecode).describe(
            "Décode une valeur venue d'une URL (%20, %C3%A9…)",
            "Decodes a value coming from a URL (%20, %C3%A9…)",
        ),
        FunctionInfo::new("urlencode(token, mode)", urlencode).describe(
            "Encode une valeur pour une URL (mode path pour conserver les barres obliques)",
            "Encodes a value for a URL (path mode to keep the slashes)",
        ),
    ]
}
