//! Réponses HTTP : statuts, en-têtes, écriture sur la socket.
//!
//! Toujours `Connection: close` et `Content-Length` explicite : le client n'a
//! jamais à deviner quand la réponse se termine (pas de `chunked`).

use std::io::Write;
use std::net::TcpStream;

use anyhow::{Context, Result};

use crate::json::Json;

/// Une réponse prête à écrire.
#[derive(Clone, Debug)]
pub struct Response {
    pub status: u16,
    pub content_type: &'static str,
    pub body: String,
    pub headers: Vec<(String, String)>,
}

impl Response {
    pub fn json(status: u16, value: &Json) -> Self {
        Self {
            status,
            content_type: "application/json; charset=utf-8",
            body: value.encode(),
            headers: Vec::new(),
        }
    }

    /// Réponse d'erreur normalisée : `{"ok":false,"error":"…"}`.
    pub fn error(status: u16, message: impl Into<String>) -> Self {
        let value = Json::object(vec![
            ("ok", Json::Bool(false)),
            ("error", Json::string(message.into())),
        ]);
        Self::json(status, &value)
    }

    pub fn text(status: u16, body: impl Into<String>) -> Self {
        Self {
            status,
            content_type: "text/plain; charset=utf-8",
            body: body.into(),
            headers: Vec::new(),
        }
    }

    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_string(), value.to_string()));
        self
    }

    fn reason(&self) -> &'static str {
        match self.status {
            200 => "OK",
            201 => "Created",
            202 => "Accepted",
            204 => "No Content",
            400 => "Bad Request",
            401 => "Unauthorized",
            403 => "Forbidden",
            404 => "Not Found",
            405 => "Method Not Allowed",
            409 => "Conflict",
            413 => "Payload Too Large",
            422 => "Unprocessable Entity",
            500 => "Internal Server Error",
            503 => "Service Unavailable",
            _ => "Status",
        }
    }
}

/// Écrit la réponse puis ferme la connexion.
pub fn write_response(stream: &mut TcpStream, response: &Response) -> Result<()> {
    let mut out = format!("HTTP/1.1 {} {}\r\n", response.status, response.reason());
    out.push_str(&format!("Content-Type: {}\r\n", response.content_type));
    out.push_str(&format!("Content-Length: {}\r\n", response.body.len()));
    out.push_str("Cache-Control: no-store\r\n");
    out.push_str("Connection: close\r\n");
    for (name, value) in &response.headers {
        out.push_str(&format!("{name}: {value}\r\n"));
    }
    out.push_str("\r\n");
    out.push_str(&response.body);
    stream.write_all(out.as_bytes()).context("écriture de la réponse")?;
    stream.flush().context("vidage de la réponse")?;
    Ok(())
}
