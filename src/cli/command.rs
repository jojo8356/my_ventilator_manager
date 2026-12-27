//! Sous-commandes de la ligne de commande.

use std::path::PathBuf;
use clap::Subcommand;
use clap_complete::Shell;

/// Sous-commandes.
#[derive(Subcommand, Debug)]
pub enum Command {
    /// Détecte les capteurs et les ventilateurs, puis affiche un rapport
    List,

    /// Affiche températures et régimes en temps réel (lecture seule)
    Monitor {
        /// Période de rafraîchissement, en secondes
        #[arg(long, value_name = "S", default_value_t = 1.0)]
        interval: f64,

        /// Nombre d'échantillons avant sortie
        #[arg(short = 'n', long, value_name = "N")]
        samples: Option<u64>,

        /// N'efface pas l'écran entre deux rafraîchissements
        #[arg(long)]
        no_clear: bool,
    },

    /// Lance la régulation des ventilateurs
    Run {
        /// Profil de courbe : silent, balanced, performance (ou une courbe du fichier)
        #[arg(long, value_name = "NOM")]
        profile: Option<String>,

        /// Arrêt automatique après N secondes (0 = infini)
        #[arg(long, value_name = "S")]
        duration: Option<f64>,

        /// Effectue un seul cycle de contrôle puis sort (vérification)
        #[arg(long)]
        once: bool,

        /// Période du résumé dans les logs, en secondes (0 = jamais)
        #[arg(long, value_name = "S", default_value_t = 60.0)]
        stats_interval: f64,

        /// N'arme pas le watchdog matériel thinkpad_acpi
        #[arg(long)]
        no_watchdog: bool,

        /// Redémarrages d'un actionneur avant mise en quarantaine
        #[arg(long, value_name = "N")]
        max_restarts: Option<u32>,
    },

    /// Mesure la relation consigne → régime et propose une courbe
    Calibrate {
        /// Temps d'attente par palier, en secondes
        #[arg(long, value_name = "S", default_value_t = 8.0)]
        dwell: f64,

        /// Température d'abandon, en °C
        #[arg(long, value_name = "C", default_value_t = 85.0)]
        max_temp: f32,
    },

    /// Rend tous les ventilateurs au BIOS/EC
    Restore,

    /// Diagnostic : droits, module noyau, watchdog, configuration
    Check,

    /// Écrit la configuration d'exemple
    GenConfig {
        /// Destination (défaut : /etc/ventilator-manager/config.toml)
        #[arg(long, value_name = "FICHIER")]
        path: Option<PathBuf>,

        /// Écrase un fichier existant
        #[arg(long)]
        force: bool,
    },

    /// Génère les complétions pour un shell
    Completions {
        /// Shell cible
        #[arg(value_enum)]
        shell: Shell,
    },
}
