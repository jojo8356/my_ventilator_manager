//! Conversions pratiques vers [`Json`] (sucre syntaxique).
//!
//! Elles évitent d'écrire `Json::Int(x as i64)` partout dans l'API et les logs.

use super::Json;

impl From<bool> for Json {
    fn from(value: bool) -> Self {
        Json::Bool(value)
    }
}

impl From<i64> for Json {
    fn from(value: i64) -> Self {
        Json::Int(value)
    }
}

impl From<u64> for Json {
    fn from(value: u64) -> Self {
        Json::uint(value)
    }
}

impl From<usize> for Json {
    fn from(value: usize) -> Self {
        Json::uint(value as u64)
    }
}

impl From<f32> for Json {
    fn from(value: f32) -> Self {
        Json::Float(f64::from(value))
    }
}

impl From<&str> for Json {
    fn from(value: &str) -> Self {
        Json::Str(value.to_string())
    }
}

impl From<String> for Json {
    fn from(value: String) -> Self {
        Json::Str(value)
    }
}
