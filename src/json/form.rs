//! Formulaires `clé=valeur&…` et choix du mode d'analyse du corps.
//!
//! Toute l'API accepte indifféremment un corps JSON plat ou un formulaire :
//! `curl -d '{"mode":"manual","pwm":128}'` et
//! `curl -d 'mode=manual&pwm=128'` sont équivalents. Cela évite d'imposer un
//! client particulier (shell, Python, Go, Node…).

use anyhow::Result;

use super::fields::{Fields, Scalar};

/// Analyse un corps `application/x-www-form-urlencoded`.
pub fn parse_form(body: &str) -> Fields {
    let mut fields = Fields::new();
    for pair in body.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (key, value) = match pair.split_once('=') {
            Some((key, value)) => (key, value),
            None => (pair, ""),
        };
        fields.push(percent_decode(key), Scalar::Str(percent_decode(value)));
    }
    fields
}

/// Choisit l'analyseur d'après le `Content-Type`, avec repli sur le contenu.
pub fn from_body(body: &str, content_type: Option<&str>) -> Result<Fields> {
    let trimmed = body.trim();
    let looks_json = trimmed.starts_with('{');
    let declared_json = content_type
        .map(|value| value.contains("json"))
        .unwrap_or(false);
    if looks_json || declared_json {
        return Fields::parse_object(trimmed);
    }
    Ok(parse_form(trimmed))
}

/// Décode `%XX` et les `+` d'un formulaire.
pub fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                out.push(b' ');
                index += 1;
            }
            b'%' if index + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(byte) => {
                        out.push(byte);
                        index += 3;
                    }
                    Err(_) => {
                        out.push(b'%');
                        index += 1;
                    }
                }
            }
            byte => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}
