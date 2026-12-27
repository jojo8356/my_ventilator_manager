//! Tests de bout en bout de l'API interne : **vraie** socket TCP, vrai HTTP.
//!
//! Les tests unitaires de `src/api` exercent le routeur en mémoire ; ceux-ci
//! vérifient ce que seul un client réel peut vérifier : lecture d'une requête
//! malformée, refus d'un corps trop gros, et surtout qu'une connexion lente ne
//! bloque pas les autres (le serveur ne doit pas être séquentiel).
//!
//! Aucun privilège, aucun matériel : le plan est simulé et l'écoute se fait sur
//! le port 0 (attribué par le noyau), donc les tests sont parallélisables.
//!
//! Piège à connaître : le client **ne doit pas** faire `shutdown(Write)` après
//! avoir envoyé sa requête. hyper a `http1_half_close` à `false` par défaut, et
//! ferme alors la connexion dès qu'il lit un EOF — la réponse en cours d'écriture
//! est abandonnée, le client lit zéro octet sans la moindre erreur. C'est
//! `Connection: close` qui borne l'échange, pas une demi-fermeture.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::{Duration, Instant};

use ventilator_manager::api::{serve, ApiState};
use ventilator_manager::config::Config;
use ventilator_manager::devices::DeviceSpec;
use ventilator_manager::sensors::SensorSet;
use ventilator_manager::supervisor::{new_shared, FanTel, Plan};

const TOKEN: &str = "s3cret-0123456789";

fn state_with(token: Option<&str>) -> Arc<ApiState> {
    let sensors = Arc::new(SensorSet::mock());
    let plan = Plan::build(
        Config::builtin().expect("config"),
        vec![DeviceSpec::Mock { channel: 1 }],
        sensors,
        true,
        true,
        None,
    )
    .expect("plan simulé");
    let fans = plan.policies.len();
    let tel = Arc::new((0..fans).map(|_| FanTel::new()).collect::<Vec<_>>());
    Arc::new(ApiState::from_plan(
        new_shared(fans),
        tel,
        &plan,
        Arc::new(AtomicBool::new(true)),
        Instant::now(),
        token.map(str::to_string),
    ))
}

/// Envoie une requête brute et renvoie la réponse brute.
fn http(addr: SocketAddr, request: &str) -> String {
    let mut stream = TcpStream::connect(addr).expect("connexion");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("timeout");
    // Un serveur qui refuse (413) peut fermer avant la fin : l'erreur d'écriture
    // est normale et ne doit pas faire échouer le test.
    let written = stream.write_all(request.as_bytes());
    let mut response = String::new();
    let read = stream.read_to_string(&mut response);
    if response.is_empty() {
        // Connexion acceptée puis refermée sans un octet. Le cas le plus probable
        // reste une demi-fermeture côté client (voir l'en-tête du fichier) ;
        // l'erreur de lecture, elle, distingue RST et délai dépassé.
        eprintln!(
            "réponse vide sur {addr} pour {request:?} — écriture {written:?}, lecture {read:?}"
        );
    }
    response
}

fn get(addr: SocketAddr, path: &str, token: Option<&str>) -> String {
    let auth = token
        .map(|token| format!("X-Api-Token: {token}\r\n"))
        .unwrap_or_default();
    http(
        addr,
        &format!("GET {path} HTTP/1.1\r\nHost: localhost\r\n{auth}Connection: close\r\n\r\n"),
    )
}

#[test]
fn serve_reports_the_bound_address() {
    let handle =
        serve(state_with(None), "127.0.0.1:0".parse().expect("adresse")).expect("démarrage");
    assert_eq!(handle.addr.ip().to_string(), "127.0.0.1");
    assert_ne!(handle.addr.port(), 0, "port réel attendu");
}

#[test]
fn healthz_answers_without_a_token() {
    let handle = serve(
        state_with(Some(TOKEN)),
        "127.0.0.1:0".parse().expect("adresse"),
    )
    .expect("démarrage");
    let response = get(handle.addr, "/healthz", None);
    assert!(response.starts_with("HTTP/1.1 200"), "{response}");
    assert!(response.contains("\"ok\":true"), "{response}");
    assert!(!response.contains("pwm"), "{response}");
}

#[test]
fn status_needs_the_token_and_then_answers_json() {
    let handle = serve(
        state_with(Some(TOKEN)),
        "127.0.0.1:0".parse().expect("adresse"),
    )
    .expect("démarrage");

    let refused = get(handle.addr, "/status", None);
    assert!(refused.starts_with("HTTP/1.1 401"), "{refused}");

    let accepted = get(handle.addr, "/status", Some(TOKEN));
    assert!(accepted.starts_with("HTTP/1.1 200"), "{accepted}");
    assert!(
        accepted.contains("application/json"),
        "content-type absent : {accepted}"
    );
    assert!(accepted.contains("no-store"), "{accepted}");
}

#[test]
fn listening_beyond_loopback_without_a_token_is_refused() {
    // Refus au démarrage, pas au premier appel : c'est la garantie qui compte.
    let error = serve(state_with(None), "0.0.0.0:0".parse().expect("adresse"))
        .expect_err("écoute non locale acceptée sans jeton");
    assert!(error.to_string().contains("jeton"), "{error}");
}

#[test]
fn a_malformed_request_does_not_kill_the_server() {
    let handle =
        serve(state_with(None), "127.0.0.1:0".parse().expect("adresse")).expect("démarrage");
    let garbage = http(handle.addr, "N'IMPORTE QUOI\r\n\r\n");
    // hyper répond 400 ou ferme ; dans les deux cas le serveur survit.
    assert!(
        garbage.is_empty() || garbage.starts_with("HTTP/1.1 4"),
        "réponse inattendue : {garbage}"
    );
    let after = get(handle.addr, "/healthz", None);
    assert!(after.starts_with("HTTP/1.1 200"), "{after}");
}

#[test]
fn an_oversized_body_is_refused() {
    let handle =
        serve(state_with(None), "127.0.0.1:0".parse().expect("adresse")).expect("démarrage");
    let body = "x".repeat(64 * 1024);
    let response = http(
        handle.addr,
        &format!(
            "POST /mode HTTP/1.1\r\nHost: localhost\r\nContent-Type: text/plain\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        ),
    );
    assert!(
        response.starts_with("HTTP/1.1 413") || response.starts_with("HTTP/1.1 400"),
        "corps de 64 Kio accepté : {response}"
    );
}

#[test]
fn a_stalled_connection_does_not_block_the_others() {
    let handle =
        serve(state_with(None), "127.0.0.1:0".parse().expect("adresse")).expect("démarrage");

    // Connexion qui n'envoie jamais la fin de ses en-têtes (« slowloris »).
    let mut stalled = TcpStream::connect(handle.addr).expect("connexion lente");
    stalled
        .write_all(b"GET /status HTTP/1.1\r\nHost: localhost\r\n")
        .expect("écriture partielle");

    // Une requête complète doit aboutir malgré tout, et vite.
    let started = Instant::now();
    let response = get(handle.addr, "/healthz", None);
    assert!(response.starts_with("HTTP/1.1 200"), "{response}");
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "bloqué {:?} par la connexion lente",
        started.elapsed()
    );
    drop(stalled);
}
