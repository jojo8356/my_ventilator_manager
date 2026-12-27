//! Valeurs JSON et encodage compact (aucune dépendance externe).
//!
//! Pourquoi pas `serde_json` ? Parce que le binaire n'a besoin que d'écrire des
//! objets plats et de relire des corps de requête plats : 150 lignes suffisent,
//! et cela évite une dépendance de plus à auditer sur un démon qui tourne en
//! root. Les structures internes restent en Rust ; le JSON n'est qu'un format
//! de sortie (logs, API).

use std::fmt::Write as _;

/// Une valeur JSON.
#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    /// Entier (compteurs, indices, durées en ms).
    Int(i64),
    /// Flottant (températures, PWM) : affiché avec trois décimales au plus.
    Float(f64),
    Str(String),
    Array(Vec<Json>),
    /// Objet **ordonné** : la sortie est stable d'un appel à l'autre, ce qui
    /// rend les tests et les diffs de logs lisibles.
    Object(Vec<(String, Json)>),
}

impl Json {
    pub fn string(value: impl Into<String>) -> Self {
        Json::Str(value.into())
    }

    pub fn int(value: i64) -> Self {
        Json::Int(value)
    }

    /// Compteur non signé, borné pour ne jamais déborder `i64`.
    pub fn uint(value: u64) -> Self {
        Json::Int(value.min(i64::MAX as u64) as i64)
    }

    pub fn float(value: f32) -> Self {
        Json::Float(f64::from(value))
    }

    pub fn f64(value: f64) -> Self {
        Json::Float(value)
    }

    pub fn array(items: Vec<Json>) -> Self {
        Json::Array(items)
    }

    /// Construit un objet à partir de paires `("clé", valeur)`.
    pub fn object(fields: Vec<(&str, Json)>) -> Self {
        Json::Object(
            fields
                .into_iter()
                .map(|(key, value)| (key.to_string(), value))
                .collect(),
        )
    }

    pub fn opt_str(value: Option<impl Into<String>>) -> Self {
        match value {
            Some(text) => Json::Str(text.into()),
            None => Json::Null,
        }
    }

    pub fn opt_float(value: Option<f32>) -> Self {
        match value {
            Some(number) => Json::Float(f64::from(number)),
            None => Json::Null,
        }
    }

    pub fn opt_uint(value: Option<u64>) -> Self {
        match value {
            Some(number) => Json::uint(number),
            None => Json::Null,
        }
    }

    /// Série JSON compacte (une seule ligne, sans espace superflu).
    pub fn encode(&self) -> String {
        let mut out = String::with_capacity(256);
        self.write_into(&mut out);
        out
    }

    fn write_into(&self, out: &mut String) {
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(true) => out.push_str("true"),
            Json::Bool(false) => out.push_str("false"),
            Json::Int(value) => {
                let _ = write!(out, "{value}");
            }
            Json::Float(value) => write_number(*value, out),
            Json::Str(text) => quote(text, out),
            Json::Array(items) => {
                out.push('[');
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    item.write_into(out);
                }
                out.push(']');
            }
            Json::Object(fields) => {
                out.push('{');
                for (index, (key, value)) in fields.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    quote(key, out);
                    out.push(':');
                    value.write_into(out);
                }
                out.push('}');
            }
        }
    }
}

/// Écrit une chaîne entre guillemets, échappée selon la RFC 8259.
pub fn quote(value: &str, out: &mut String) {
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            ch if (ch as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", ch as u32);
            }
            ch => out.push(ch),
        }
    }
    out.push('"');
}

/// Échappe une chaîne et renvoie le résultat entre guillemets.
pub fn quoted(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    quote(value, &mut out);
    out
}

fn write_number(value: f64, out: &mut String) {
    if !value.is_finite() {
        // `NaN`/`inf` n'existent pas en JSON : on dégrade en `null` plutôt que
        // de produire un document invalide qu'aucun client ne saura lire.
        out.push_str("null");
        return;
    }
    if value == value.trunc() && value.abs() < 1e15 {
        let _ = write!(out, "{}", value as i64);
    } else {
        let _ = write!(out, "{value:.3}");
    }
}
