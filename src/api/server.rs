//! Démarrage du serveur axum sur son propre thread, arrêt propre.
//!
//! Pourquoi un thread dédié plutôt qu'un `#[tokio::main]` global ? Parce que le
//! superviseur est un programme à threads bloquants (`Condvar`, sysfs) qui n'a
//! aucune raison de devenir asynchrone : seul le serveur HTTP a besoin d'un
//! ordonnanceur. On construit donc un runtime tokio à deux threads de travail,
//! confiné à `vm-api`, et on l'arrête par `with_graceful_shutdown` dès que le
//! superviseur ou un signal demande l'arrêt.
//!
//! La socket d'écoute est ouverte **avant** de rendre la main, ce qui permet de
//! connaître le port réellement attribué (utile avec `--listen 127.0.0.1:0` dans
//! les tests) et d'échouer tôt si l'adresse est déjà prise.

use std::net::{SocketAddr, TcpListener};
use std::sync::{mpsc, Arc};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use anyhow::{bail, Context, Result};
use log::{debug, error, info, warn};

use super::router;
use super::state::ApiState;
use crate::supervisor::Shared;

/// Poignée sur un serveur lancé.
///
/// `Debug` est requis par les tests (`Result::expect_err` sur un `serve` qui
/// refuse de démarrer).
#[derive(Debug)]
pub struct ApiHandle {
    /// Adresse réellement écoutée (port effectif si on a demandé `:0`).
    pub addr: SocketAddr,
    join: JoinHandle<()>,
}

impl ApiHandle {
    /// Attend la fin du thread (arrêt demandé par signal ou par `POST /stop`).
    pub fn join(self) {
        let _ = self.join.join();
    }
}

/// Démarre l'API et renvoie sa poignée.
///
/// Refuse une écoute non locale sans jeton : piloter un ventilateur depuis le
/// réseau sans authentification serait une très mauvaise idée. Le refus a lieu
/// **avant** l'ouverture de la socket et avant que les actionneurs ne démarrent.
pub fn serve(state: Arc<ApiState>, addr: SocketAddr) -> Result<ApiHandle> {
    if !super::auth::is_local(addr) && state.token.is_none() {
        bail!(
            "refus d'écouter sur {addr} sans jeton : ajoutez --api-token-file <fichier> \
             (ou --api-token <secret>), ou écoutez sur 127.0.0.1"
        );
    }

    let listener = TcpListener::bind(addr)
        .with_context(|| format!("écoute de l'API sur {addr}"))?;
    listener
        .set_nonblocking(true)
        .context("passage de l'API en mode non bloquant")?;
    let bound = listener.local_addr().unwrap_or(addr);
    info!(
        "API interne : http://{bound} ({}), {} ventilateur(s) exposé(s){}",
        if state.token.is_some() {
            "jeton requis"
        } else {
            "loopback, sans jeton"
        },
        state.fan_count(),
        if state.dry_run() { ", dry-run" } else { "" }
    );

    let shared: Shared = state.shared.clone();
    let app = router::app(state);
    // Le thread signale qu'il écoute : sans cela, un client qui se connecte
    // aussitôt peut remplir la file d'attente du noyau avant que `axum::serve`
    // ne soit entré dans sa boucle d'acceptation, et voir sa connexion close
    // sans réponse. Un `serve` qui rend la main trop tôt est un piège à tests
    // autant qu'un démarrage douteux en production.
    let (ready_tx, ready_rx) = mpsc::channel::<()>();
    let join = thread::Builder::new()
        .name("vm-api".to_string())
        .spawn(move || run_runtime(listener, app, shared, ready_tx))
        .context("démarrage du thread d'API")?;
    if ready_rx.recv_timeout(Duration::from_secs(5)).is_err() {
        // Ne pas joindre le thread : s'il n'a pas signalé, il peut être bloqué.
        drop(join);
        bail!("l'API n'a pas démarré son écoute sur {bound}");
    }
    Ok(ApiHandle { addr: bound, join })
}

fn run_runtime(
    listener: TcpListener,
    app: axum::Router,
    shared: Shared,
    ready: mpsc::Sender<()>,
) {
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(err) => {
            error!("API : runtime tokio indisponible ({err:#})");
            return;
        }
    };
    runtime.block_on(async move {
        let listener = match tokio::net::TcpListener::from_std(listener) {
            Ok(listener) => listener,
            Err(err) => {
                error!("API : socket non transférable à tokio ({err})");
                return;
            }
        };
        // L'écoute est en place : on peut rendre la main à l'appelant.
        let _ = ready.send(());
        let shutdown = async move {
            loop {
                if crate::signals::stop_requested() || stopping(&shared) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
        };
        let served = axum::serve(
            listener,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .with_graceful_shutdown(shutdown)
        .await;
        if let Err(err) = served {
            warn!("API : arrêt sur erreur ({err})");
        }
        debug!("API : thread terminé");
    });
}

/// Vrai si le superviseur a demandé l'arrêt (même drapeau que `signals`).
fn stopping(shared: &Shared) -> bool {
    let (mutex, _cv) = &**shared;
    crate::util::lock(mutex).stop
}
