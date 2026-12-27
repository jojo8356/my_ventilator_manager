//! HTTP/1.1 minimal : lire une requête, écrire une réponse, fermer.
//!
//! Volontairement limité : une requête par connexion (`Connection: close`), pas
//! de `chunked`, pas de TLS, pas de `keep-alive`. L'API est un canal de
//! commande local pour d'autres programmes (curl, Python, Go, Node…), pas un
//! serveur web : ce qu'on refuse en complexité, on le gagne en surface d'attaque
//! et en dépendances.

use std::io::Read;
use std::net::TcpStream;

use anyhow::{bail, Context, Result};

use crate::json::{from_body, Fields};

pub use super::response::{write_response, Response};

/// Taille maximale de l'en-tête (ligne de requête + en-têtes).
pub const MAX_HEAD: usize = 32 * 1024;
/// Taille maximale du corps (les commandes sont minuscules).
pub const MAX_BODY: usize = 16 * 1024;

/// Méthode HTTP reconnue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Other,
}

/// Une requête analysée.
#[derive(Clone, Debug)]
pub struct Request {
    pub method: Method,
    /// Chemin seul, sans la chaîne de requête (`/fans`).
    pub path: String,
    /// Paramètres de la chaîne de requête (`?limit=20`).
    pub query: Fields,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl Request {
    /// En-tête (nom insensible à la casse).
    pub fn header(&self, name: &str) -> Option<&str> {
        let wanted = name.to_ascii_lowercase();
        self.headers
            .iter()
            .find(|(key, _)| key.to_ascii_lowercase() == wanted)
            .map(|(_, value)| value.as_str())
    }

    /// Paramètre d'URL (`?limit=20`).
    pub fn param(&self, name: &str) -> Option<&str> {
        self.query.get_str(name)
    }

    /// Champs du corps (JSON plat ou formulaire), analysés à la demande.
    pub fn fields(&self) -> Result<Fields> {
        from_body(&self.body, self.header("content-type"))
    }
}

/// Lit une requête complète (en-tête + corps annoncé par `Content-Length`).
pub fn read_request(stream: &mut TcpStream) -> Result<Request> {
    let mut raw: Vec<u8> = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];

    loop {
        if raw.len() > MAX_HEAD + MAX_BODY {
            bail!("requête trop volumineuse");
        }
        let Some(end) = head_end(&raw) else {
            let read = stream.read(&mut chunk).context("lecture de la requête")?;
            if read == 0 {
                if raw.is_empty() {
                    bail!("connexion fermée sans requête");
                }
                bail!("en-tête HTTP incomplet");
            }
            raw.extend_from_slice(&chunk[..read]);
            continue;
        };

        let head = String::from_utf8_lossy(&raw[..end]).to_string();
        let body_start = end + separator_len(&raw);
        let length = content_length(&head)?;
        if length > MAX_BODY {
            bail!("corps trop volumineux ({length} octets, maximum {MAX_BODY})");
        }
        while raw.len() < body_start + length {
            let read = stream.read(&mut chunk).context("lecture du corps")?;
            if read == 0 {
                break;
            }
            raw.extend_from_slice(&chunk[..read]);
        }
        let stop = (body_start + length).min(raw.len());
        let body = String::from_utf8_lossy(&raw[body_start.min(raw.len())..stop]).to_string();
        return parse_head(&head, body);
    }
}

fn head_end(raw: &[u8]) -> Option<usize> {
    raw.windows(4).position(|window| window == b"\r\n\r\n")
}

fn separator_len(raw: &[u8]) -> usize {
    if head_end(raw).is_some() {
        4
    } else {
        0
    }
}

fn content_length(head: &str) -> Result<usize> {
    for line in head.split("\r\n").skip(1) {
        if let Some((name, value)) = line.split_once(':') {
            if name.trim().eq_ignore_ascii_case("content-length") {
                return value
                    .trim()
                    .parse::<usize>()
                    .context("Content-Length invalide");
            }
        }
    }
    Ok(0)
}

fn parse_head(head: &str, body: String) -> Result<Request> {
    let mut lines = head.split("\r\n");
    let first = lines.next().unwrap_or_default();
    let mut parts = first.split(' ').filter(|part| !part.is_empty());
    let raw_method = parts.next().unwrap_or_default();
    let target = parts.next().unwrap_or_default();
    let version = parts.next().unwrap_or_default();
    if raw_method.is_empty() || target.is_empty() || !version.starts_with("HTTP/") {
        bail!("ligne de requête invalide ({first:?})");
    }
    let method = match raw_method {
        "GET" => Method::Get,
        "POST" => Method::Post,
        _ => Method::Other,
    };
    let (path, query) = match target.split_once('?') {
        Some((path, query)) => (path, query),
        None => (target, ""),
    };
    let mut headers = Vec::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        if let Some((name, value)) = line.split_once(':') {
            headers.push((name.trim().to_string(), value.trim().to_string()));
        }
    }
    Ok(Request {
        method,
        path: path.to_string(),
        query: crate::json::parse_form(query),
        headers,
        body,
    })
}
