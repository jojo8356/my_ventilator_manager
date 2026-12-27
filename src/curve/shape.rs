//! Courbe validée : structure immuable, recherche du palier cible.
#![allow(unused_imports)]

use super::*;
use anyhow::{bail, Result};

/// Courbe validée, immuable après construction.
#[derive(Clone, Debug, PartialEq)]
pub struct Curve {
    pub name: String,
    pub levels: Vec<Level>,
}

impl Curve {
    /// Construit et valide une courbe.
    ///
    /// Règles vérifiées :
    /// - au moins un niveau ;
    /// - `pwm` croissants (une courbe qui redescend crée des à-coups) ;
    /// - `up` croissants ;
    /// - `down <= up` à partir du **deuxième** niveau (hystérésis positive) ;
    /// - le premier niveau démarre à `up <= 1 °C` (état de repos défini).
    ///
    /// Le niveau 0 est le plancher : `advance` ne le quitte jamais vers le bas,
    /// donc son `down` n'est jamais lu. On l'ignore à la validation **et** on le
    /// ramène à `up` pour que l'invariant reste vrai sur les données — les
    /// courbes livrées écrivent `[0, 0, 46]` sans que cela ne signifie rien.
    pub fn new(name: &str, mut levels: Vec<Level>) -> Result<Self> {
        if levels.is_empty() {
            bail!("courbe « {name} » : aucun niveau défini");
        }
        for (i, lvl) in levels.iter().enumerate() {
            if i > 0 && lvl.down > lvl.up {
                bail!(
                    "courbe « {name} » niveau {i} : down ({}) > up ({}) — l'hystérésis serait négative",
                    lvl.down,
                    lvl.up
                );
            }
            if i > 0 {
                let prev = &levels[i - 1];
                if lvl.pwm < prev.pwm {
                    bail!(
                        "courbe « {name} » niveau {i} : pwm {} < pwm précédent {} (la courbe doit être monotone)",
                        lvl.pwm,
                        prev.pwm
                    );
                }
                if lvl.up < prev.up {
                    bail!(
                        "courbe « {name} » niveau {i} : up {} < up précédent {} (seuils non croissants)",
                        lvl.up,
                        prev.up
                    );
                }
            }
        }
        if levels[0].up > 1.0 {
            // On force l'état de repos à couvrir les basses températures plutôt
            // que de rejeter la config : c'est sans danger et évite un piège.
            levels[0].up = 0.0;
        }
        // Champ mort au plancher : on le neutralise pour que `down <= up` reste
        // vérifiable partout ailleurs.
        levels[0].down = levels[0].up;
        Ok(Self {
            name: name.to_string(),
            levels,
        })
    }

    pub fn len(&self) -> usize {
        self.levels.len()
    }

    pub fn is_empty(&self) -> bool {
        self.levels.is_empty()
    }

    /// Indice du niveau le plus haut dont le seuil `up` est atteint.
    pub fn target_index(&self, temp_c: f32) -> usize {
        let mut idx = 0usize;
        for (i, lvl) in self.levels.iter().enumerate() {
            if temp_c >= lvl.up {
                idx = i;
            }
        }
        idx
    }

    pub fn pwm_at(&self, index: usize) -> u8 {
        let i = index.min(self.levels.len().saturating_sub(1));
        self.levels[i].pwm
    }

    pub fn level_at(&self, index: usize) -> &Level {
        let i = index.min(self.levels.len().saturating_sub(1));
        &self.levels[i]
    }
}
