//! Champs d'un objet plat et accès typé.
//!
//! `Fields` est la seule structure que l'API manipule pour lire un corps de
//! requête : une liste ordonnée de `(clé, scalaire)` avec des accesseurs qui
//! convertissent (`get_u8`, `get_bool`, …) et retombent en `None` proprement.

use anyhow::{bail, Result};

use super::parse::Cursor;

/// Valeur scalaire d'un champ.
#[derive(Clone, Debug, PartialEq)]
pub enum Scalar {
    Str(String),
    Num(f64),
    Bool(bool),
    Null,
}

impl Scalar {
    /// Rendu textuel : entier sans `.0`, booléen en `true`/`false`.
    pub fn as_text(&self) -> Option<String> {
        match self {
            Scalar::Str(text) => Some(text.clone()),
            // `160.0` formaté naïvement donnerait « 160.0 », que `parse::<u64>`
            // refuse ; on ne garde donc la virgule que si elle porte une info.
            Scalar::Num(value) if value.fract() == 0.0 && value.abs() < 9.0e15 => {
                Some(format!("{}", *value as i64))
            }
            Scalar::Num(value) => Some(value.to_string()),
            Scalar::Bool(flag) => Some(flag.to_string()),
            Scalar::Null => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Scalar::Str(text) => Some(text),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Scalar::Num(number) => Some(*number),
            Scalar::Str(text) => text.parse().ok(),
            Scalar::Bool(true) => Some(1.0),
            Scalar::Bool(false) => Some(0.0),
            Scalar::Null => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Scalar::Bool(value) => Some(*value),
            Scalar::Num(number) => Some(*number != 0.0),
            Scalar::Str(text) => match text.as_str() {
                "true" | "1" | "on" | "yes" | "oui" => Some(true),
                "false" | "0" | "off" | "no" | "non" => Some(false),
                _ => None,
            },
            Scalar::Null => None,
        }
    }
}

/// Champs d'un objet plat ; la dernière valeur d'une clé gagne.
#[derive(Clone, Debug, Default)]
pub struct Fields {
    pairs: Vec<(String, Scalar)>,
}

impl Fields {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.pairs.is_empty()
    }

    /// Noms des champs reçus (triés), pour les messages d'erreur.
    pub fn keys(&self) -> Vec<&str> {
        let mut names: Vec<&str> = self.pairs.iter().map(|(key, _)| key.as_str()).collect();
        names.sort_unstable();
        names
    }

    pub fn push(&mut self, key: impl Into<String>, value: Scalar) {
        let key = key.into();
        self.pairs.retain(|(existing, _)| existing != &key);
        self.pairs.push((key, value));
    }

    pub fn get(&self, key: &str) -> Option<&Scalar> {
        self.pairs
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value)
    }

    pub fn has(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    pub fn get_str(&self, key: &str) -> Option<&str> {
        self.get(key).and_then(Scalar::as_str)
    }

    /// Forme **textuelle** d'un champ, quel que soit son type JSON.
    ///
    /// Un client a le droit d'écrire `{"pwm": 160}` ou `{"pwm": "160"}` : les
    /// deux doivent aboutir à la même consigne. Se contenter de `get_str`
    /// rejetait les nombres, c'est-à-dire le cas le plus courant.
    pub fn get_text(&self, key: &str) -> Option<String> {
        self.get(key).and_then(Scalar::as_text)
    }

    pub fn get_f64(&self, key: &str) -> Option<f64> {
        self.get(key).and_then(Scalar::as_f64)
    }

    pub fn get_i64(&self, key: &str) -> Option<i64> {
        self.get(key)
            .and_then(|value| value.as_f64())
            .map(|v| v as i64)
    }

    pub fn get_u64(&self, key: &str) -> Option<u64> {
        // 2^64 : première valeur non représentable en `u64`, exacte en f64.
        const LIMIT: f64 = 18_446_744_073_709_551_616.0;
        let value = self.get_f64(key)?;
        // Un `as u64` saturerait à `u64::MAX` : une valeur absurde deviendrait
        // une consigne plausible. On refuse, et c'est l'appelant qui explique.
        if !value.is_finite() || value < 0.0 || value >= LIMIT {
            return None;
        }
        Some(value as u64)
    }

    pub fn get_u8(&self, key: &str) -> Option<u8> {
        self.get_u64(key)
            .map(|value| value.min(u64::from(u8::MAX)) as u8)
    }

    pub fn get_bool(&self, key: &str) -> Option<bool> {
        self.get(key).and_then(Scalar::as_bool)
    }

    /// Analyse un objet plat. Accepte les espaces, refuse l'imbrication.
    pub fn parse_object(text: &str) -> Result<Self> {
        let mut cursor = Cursor::new(text);
        cursor.skip_ws();
        cursor.expect(b'{')?;
        let mut fields = Fields::new();
        cursor.skip_ws();
        if cursor.peek() == Some(b'}') {
            cursor.bump();
        } else {
            loop {
                cursor.skip_ws();
                let key = cursor.string()?;
                cursor.skip_ws();
                cursor.expect(b':')?;
                cursor.skip_ws();
                let value = cursor.scalar()?;
                fields.push(key, value);
                cursor.skip_ws();
                match cursor.bump() {
                    Some(b',') => continue,
                    Some(b'}') => break,
                    Some(other) => bail!("objet JSON : caractère inattendu « {} »", other as char),
                    None => bail!("objet JSON : fin inattendue (accolade fermante manquante)"),
                }
            }
        }
        cursor.skip_ws();
        if cursor.peek().is_some() {
            bail!("objet JSON : contenu en trop après l'accolade fermante");
        }
        Ok(fields)
    }
}
