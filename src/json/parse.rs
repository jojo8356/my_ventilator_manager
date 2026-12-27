//! Analyseur d'un objet JSON plat : curseur, chaînes, scalaires.
//!
//! L'API n'accepte que des objets d'un seul niveau : c'est suffisant pour les
//! commandes (`mode`, `pwm`, `ttl_s`, …) et cela évite d'écrire un analyseur
//! JSON complet. Un objet imbriqué est refusé avec un message explicite.

use anyhow::{bail, Result};

use super::fields::Scalar;

pub(super) struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    pub(super) fn new(text: &'a str) -> Self {
        Self {
            bytes: text.as_bytes(),
            pos: 0,
        }
    }

    pub(super) fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    pub(super) fn bump(&mut self) -> Option<u8> {
        let byte = self.peek();
        if byte.is_some() {
            self.pos += 1;
        }
        byte
    }

    pub(super) fn skip_ws(&mut self) {
        while matches!(
            self.peek(),
            Some(b' ') | Some(b'\t') | Some(b'\r') | Some(b'\n')
        ) {
            self.pos += 1;
        }
    }

    pub(super) fn expect(&mut self, expected: u8) -> Result<()> {
        match self.bump() {
            Some(byte) if byte == expected => Ok(()),
            Some(byte) => bail!(
                "objet JSON : attendu « {} », trouvé « {} »",
                expected as char,
                byte as char
            ),
            None => bail!(
                "objet JSON : attendu « {} », fin de requête",
                expected as char
            ),
        }
    }

    pub(super) fn string(&mut self) -> Result<String> {
        self.expect(b'"')?;
        let mut out = String::new();
        loop {
            match self.bump() {
                Some(b'"') => return Ok(out),
                Some(b'\\') => out.push(self.escape()?),
                Some(byte) if byte.is_ascii() => out.push(byte as char),
                Some(_) => {
                    // Reconstruit le caractère UTF-8 complet à partir du flux.
                    let start = self.pos - 1;
                    let width = utf8_width(self.bytes[start]).unwrap_or(1);
                    let end = (start + width).min(self.bytes.len());
                    match std::str::from_utf8(&self.bytes[start..end]) {
                        Ok(text) => {
                            out.push_str(text);
                            self.pos = end;
                        }
                        Err(_) => bail!("objet JSON : chaîne UTF-8 invalide"),
                    }
                }
                None => bail!("objet JSON : chaîne non terminée"),
            }
        }
    }

    pub(super) fn escape(&mut self) -> Result<char> {
        match self.bump() {
            Some(b'"') => Ok('"'),
            Some(b'\\') => Ok('\\'),
            Some(b'/') => Ok('/'),
            Some(b'b') => Ok('\u{08}'),
            Some(b'f') => Ok('\u{0c}'),
            Some(b'n') => Ok('\n'),
            Some(b'r') => Ok('\r'),
            Some(b't') => Ok('\t'),
            Some(b'u') => {
                let hex = self.take(4)?;
                let code = u32::from_str_radix(&hex, 16)
                    .map_err(|_| anyhow::anyhow!("objet JSON : échappement \\u{hex} invalide"))?;
                char::from_u32(code)
                    .ok_or_else(|| anyhow::anyhow!("objet JSON : point de code \\u{hex} invalide"))
            }
            other => bail!("objet JSON : échappement inconnu ({other:?})"),
        }
    }

    pub(super) fn take(&mut self, count: usize) -> Result<String> {
        let end = self.pos + count;
        if end > self.bytes.len() {
            bail!("objet JSON : échappement tronqué");
        }
        let slice = &self.bytes[self.pos..end];
        self.pos = end;
        std::str::from_utf8(slice)
            .map(|text| text.to_string())
            .map_err(|_| anyhow::anyhow!("objet JSON : échappement non UTF-8"))
    }

    pub(super) fn scalar(&mut self) -> Result<Scalar> {
        match self.peek() {
            Some(b'"') => Ok(Scalar::Str(self.string()?)),
            Some(b't') | Some(b'f') => Ok(Scalar::Bool(self.literal("true", "false")?)),
            Some(b'n') => {
                self.literal("null", "")?;
                Ok(Scalar::Null)
            }
            Some(b'{') | Some(b'[') => bail!(
                "objet JSON : les valeurs imbriquées ne sont pas acceptées \
                 (envoyez des champs plats : mode, pwm, ttl_s, fan…)"
            ),
            Some(_) => self.number(),
            None => bail!("objet JSON : valeur attendue"),
        }
    }

    pub(super) fn literal(&mut self, yes: &str, no: &str) -> Result<bool> {
        let raw = self.bytes;
        let start = self.pos;
        for word in [yes, no] {
            if word.is_empty() {
                continue;
            }
            let end = start + word.len();
            if end <= raw.len() && &raw[start..end] == word.as_bytes() {
                self.pos = end;
                return Ok(word == yes);
            }
        }
        bail!("objet JSON : valeur attendue (true, false, null, nombre ou chaîne)")
    }

    pub(super) fn number(&mut self) -> Result<Scalar> {
        let start = self.pos;
        while matches!(
            self.peek(),
            Some(b'0'..=b'9') | Some(b'-') | Some(b'+') | Some(b'.') | Some(b'e') | Some(b'E')
        ) {
            self.pos += 1;
        }
        let text = std::str::from_utf8(&self.bytes[start..self.pos]).unwrap_or("");
        match text.parse::<f64>() {
            Ok(number) => Ok(Scalar::Num(number)),
            Err(_) => bail!("objet JSON : nombre invalide « {text} »"),
        }
    }
}

fn utf8_width(first: u8) -> Option<usize> {
    match first {
        0x00..=0x7f => Some(1),
        0xc0..=0xdf => Some(2),
        0xe0..=0xef => Some(3),
        0xf0..=0xf7 => Some(4),
        _ => None,
    }
}
