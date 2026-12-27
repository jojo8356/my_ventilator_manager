//! Réponses « méta » : journal circulaire et auto-description de l'API.

use crate::json::Json;

use super::state::ApiState;

/// Dernières lignes de journal.
pub fn logs(limit: usize, min_level: u8) -> Json {
    let lines = crate::logging::recent(limit, min_level);
    let items: Vec<Json> = lines
        .iter()
        .map(|line| {
            Json::object(vec![
                ("ts", Json::string(line.ts.clone())),
                ("level", Json::string(line.level_name)),
                ("target", Json::string(line.target.clone())),
                ("msg", Json::string(line.message.clone())),
                ("uptime_ms", Json::uint(line.uptime_ms)),
            ])
        })
        .collect();
    Json::object(vec![
        ("count", Json::uint(items.len() as u64)),
        ("capacity", Json::uint(crate::logging::CAPACITY as u64)),
        ("lines", Json::Array(items)),
    ])
}

/// Auto-description de l'API (`GET /`).
pub fn help(state: &ApiState) -> Json {
    let routes = vec![
        ("GET", "/", "cette aide"),
        ("GET", "/healthz", "sondage de vie (toujours anonyme)"),
        (
            "GET",
            "/status",
            "état complet : échantillonneur + tous les ventilateurs",
        ),
        ("GET", "/fans", "liste des ventilateurs"),
        (
            "GET",
            "/fans/{id}",
            "un ventilateur (indice, nom ou identifiant matériel)",
        ),
        ("GET", "/sensors", "températures de tous les capteurs"),
        (
            "GET",
            "/config",
            "configuration effective (générale + ventilateurs)",
        ),
        ("GET", "/curves", "courbes disponibles"),
        ("GET", "/curves/{nom}", "points d'une courbe"),
        (
            "GET",
            "/plan",
            "groupes d'actionneurs et politiques résolues",
        ),
        ("GET", "/logs?limit=&level=", "dernières lignes de journal"),
        (
            "POST",
            "/mode",
            "consigne manuelle temporaire (fan, pwm|level, ttl_s) ou retour en auto",
        ),
        (
            "POST",
            "/dry-run",
            "active/désactive la simulation d'écriture (enabled)",
        ),
        (
            "POST",
            "/restore",
            "rend immédiatement tous les ventilateurs au BIOS/EC",
        ),
        ("POST", "/stop", "arrêt propre du démon"),
    ];
    let endpoints: Vec<Json> = routes
        .into_iter()
        .map(|(method, path, description)| {
            Json::object(vec![
                ("method", Json::string(method)),
                ("path", Json::string(path)),
                ("description", Json::string(description)),
            ])
        })
        .collect();
    Json::object(vec![
        ("service", Json::string("ventilator-manager")),
        ("version", Json::string(state.version)),
        ("token_required", Json::Bool(state.token.is_some())),
        ("dry_run", Json::Bool(state.dry_run())),
        ("fans", Json::uint(state.fan_count() as u64)),
        (
            "content_types",
            Json::array(vec![
                Json::string("application/json (objet plat)"),
                Json::string("application/x-www-form-urlencoded"),
            ]),
        ),
        ("endpoints", Json::Array(endpoints)),
    ])
}
