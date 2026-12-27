//! Serveur HTTP local : acceptation des connexions, arrêt propre.
//!
//! Un seul thread, une connexion à la fois, `accept()` non bloquant sondé toutes
//! les 100 ms pour pouvoir s'arrêter proprement. Le débit d'une API de pilotage
//! se compte en requêtes par minute : inutile de complexifier.

use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use anyhow::{bail, Context, Result};
use log::{debug, info, warn};

use super::http::{self, Response};
use super::routes;
use super::state::ApiState;

/// Paramètres d'écoute.
#[derive(Clone, Debug)]
pub struct ApiConfig {
    pub addr: SocketAddr,
    pub token: Option<String>,
}

impl ApiConfig {
    pub fn new(addr: SocketAddr, token: Option<String>) -> Self {
        Self { addr, token }
    }

    /// Refuse une écoute non locale sans jeton : piloter un ventilateur depuis
    /// le réseau sans authentification serait une très mauvaise idée.
    pub fn validate(&self) -> Result<()> {
        if !super::state::is_local(self.addr) && self.token.is_none() {
            bail!(
                "refus d'écouter sur {} sans jeton : ajoutez --api-token <secret> \
                 (ou écoutez sur 127.0.0.1)",
                self.addr
            );
        }
        Ok(())
    }
}

/// Démarre le serveur ; le thread s'arrête quand le démon s'arrête.
pub fn serve(state: Arc<ApiState>, config: ApiConfig) -> Result<JoinHandle<()>> {
    config.validate()?;
    let listener = TcpListener::bind(config.addr)
        .with_context(|| format!("écoute de l'API sur {}", config.addr))?;
    listener
        .set_nonblocking(true)
        .context("passage de l'API en mode non bloquant")?;
    let bound = listener.local_addr().unwrap_or(config.addr);
    info!(
        "API interne : http://{bound} ({}), {} ventilateur(s) exposé(s){}",
        if config.token.is_some() {
            "jeton requis"
        } else {
            "loopback, sans jeton"
        },
        state.fan_count(),
        if state.dry_run() { ", dry-run" } else { "" }
    );

    thread::Builder::new()
        .name("vm-api".to_string())
        .spawn(move || {
            loop {
                if shutdown_requested(&state) {
                    break;
                }
                match listener.accept() {
                    Ok((mut stream, remote)) => serve_one(&state, &mut stream, remote),
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(100));
                    }
                    Err(err) => {
                        warn!("API : accept() a échoué ({err})");
                        thread::sleep(Duration::from_millis(200));
                    }
                }
            }
            debug!("API : thread terminé");
        })
        .context("démarrage du thread d'API")
}

fn shutdown_requested(state: &ApiState) -> bool {
    if crate::signals::stop_requested() {
        return true;
    }
    let (mutex, _cv) = &*state.shared;
    crate::util::lock(mutex).stop
}

fn serve_one(state: &ApiState, stream: &mut TcpStream, remote: SocketAddr) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

    let response = match http::read_request(stream) {
        Ok(request) => {
            debug!("API : {:?} {} de {remote}", request.method, request.path);
            routes::handle(state, &request, remote)
        }
        Err(err) => Response::error(400, format!("requête invalide : {err}")),
    };
    if let Err(err) = http::write_response(stream, &response) {
        debug!("API : réponse non écrite ({err:#})");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_listening_requires_a_token() {
        let addr: SocketAddr = "0.0.0.0:7654".parse().unwrap();
        assert!(ApiConfig::new(addr, None).validate().is_err());
        assert!(ApiConfig::new(addr, Some("jeton".to_string())).validate().is_ok());
        let local: SocketAddr = "127.0.0.1:7654".parse().unwrap();
        assert!(ApiConfig::new(local, None).validate().is_ok());
    }
}
