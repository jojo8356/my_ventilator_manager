//! Réponses JSON décrivant les courbes (intégrées + fichier).

use anyhow::Result;

use crate::curve::Curve;
use crate::json::Json;

use super::state::ApiState;

/// Toutes les courbes utilisables (intégrées + fichier).
pub fn curves(state: &ApiState) -> Result<Json> {
    let curves = state.config.curves()?;
    Ok(curves_object(&curves))
}

/// Une courbe précise, ou `None` si le nom est inconnu.
pub fn curve(state: &ApiState, name: &str) -> Result<Option<Json>> {
    let curves = state.config.curves()?;
    Ok(curves.get(name).map(curve_object))
}

/// Réutilisé par `config_dto` pour la section `curves` de `GET /config`.
pub(super) fn curves_object(curves: &std::collections::BTreeMap<String, Curve>) -> Json {
    let mut fields = Vec::with_capacity(curves.len());
    for (name, curve) in curves {
        fields.push((name.clone(), curve_object(curve)));
    }
    Json::Object(fields)
}

fn curve_object(curve: &Curve) -> Json {
    let levels: Vec<Json> = curve
        .levels
        .iter()
        .enumerate()
        .map(|(index, level)| {
            Json::object(vec![
                ("index", Json::uint(index as u64)),
                ("pwm", Json::uint(u64::from(level.pwm))),
                ("up_c", Json::float(level.up)),
                ("down_c", Json::float(level.down)),
            ])
        })
        .collect();
    Json::object(vec![
        ("name", Json::string(curve.name.clone())),
        ("levels", Json::Array(levels)),
    ])
}

/// Réutilisé par les routes pour valider un nom de courbe.
pub fn curve_names(state: &ApiState) -> Result<Vec<String>> {
    Ok(state.config.curves()?.keys().cloned().collect())
}

/// Utilisé par `GET /curves` pour refuser un nom inconnu avec un message utile.
pub fn unknown_curve(name: &str, known: &[String]) -> String {
    format!(
        "courbe « {} » inconnue (disponibles : {})",
        super::limits::clipped(name),
        known.join(", ")
    )
}
