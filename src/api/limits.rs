//! Limites dures de l'API — défense en profondeur.
//!
//! L'API est locale, mais un processus non privilégié peut l'atteindre : chaque
//! limite ci-dessous existe pour qu'une requête hostile ne puisse pas faire
//! grossir la mémoire du démon ni monopoliser ses threads. Elles sont vérifiées
//! à deux endroits quand c'est possible (couche axum **et** handler), pour que le
//! comportement ne dépende pas d'un détail d'implémentation du framework.

/// Taille maximale du corps accepté (`POST /mode` tient en une centaine d'octets).
pub const MAX_BODY: usize = 16 * 1024;

/// Nombre maximal de requêtes traitées simultanément. Au-delà, les suivantes
/// attendent leur tour au lieu de créer des tâches sans limite.
pub const MAX_INFLIGHT: usize = 32;

/// Lignes de journal renvoyées par `GET /logs` sans paramètre.
pub const DEFAULT_LOG_LINES: usize = 100;

/// Plafond de `GET /logs?limit=` (le tampon circulaire en contient 2 000).
pub const MAX_LOG_LINES: usize = 1000;

/// Longueur maximale d'une entrée hostile recopiée dans un message d'erreur.
///
/// Sans cette borne, un client pourrait faire produire au serveur une réponse de
/// plusieurs kilo-octets par requête (« amplification ») simplement en envoyant
/// un sélecteur très long.
pub const MAX_ECHO: usize = 64;

/// Raccourcit une entrée venue de l'extérieur pour l'afficher sans risque.
pub fn clipped(text: &str) -> String {
    if text.chars().count() <= MAX_ECHO {
        return text.to_string();
    }
    let head: String = text.chars().take(MAX_ECHO).collect();
    format!("{head}…")
}
