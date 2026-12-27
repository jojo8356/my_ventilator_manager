//! Interface en ligne de commande (clap, mode `derive`).
//!
//! Deux familles d'options :
//! * globales (`-v`, `-c`, `--dry-run`, `--simulate`, `--json`) ;
//! * propres à une sous-commande.
//!
//! `--dry-run` et `--simulate` sont volontairement globaux : on peut ainsi
//! valider une configuration complète (`check --simulate`) ou rejouer une courbe
//! (`run --dry-run`) sans jamais écrire dans le matériel.

use std::path::PathBuf;

use clap::{Parser, Subcommand};
use clap_complete::Shell;

use crate::logging::LogFormat;

const AFTER_HELP: &str = "\
EXEMPLES :
  ventilator-manager list                     # capteurs + ventilateurs détectés
  ventilator-manager monitor --n 20            # suivi temps réel, 20 échantillons
  sudo ventilator-manager run                   # régulation avec la config par défaut
  sudo ventilator-manager run --profile silent  # courbe silencieuse
  ventilator-manager run --simulate             # démonstration sans matériel
  sudo ventilator-manager calibrate              # mesure consigne → régime
  sudo ventilator-manager restore                 # rend tout au BIOS/EC
  sudo ventilator-manager run --listen 127.0.0.1:7654   # + API HTTP/JSON locale
  curl -s localhost:7654/status | jq .fan[0]    # lire l'état depuis n'importe quel langage
  curl -s -X POST localhost:7654/mode -d '{\"mode\":\"manual\",\"pwm\":160,\"ttl_s\":60}'
  sudo ventilator-manager run --log-format json  # journal machine-lisible (une ligne = un objet)

API INTERNE (--listen, commande `run` uniquement) :
  HTTP/1.1 + JSON, 127.0.0.1 par défaut. Toute écoute hors loopback exige un
  jeton (--api-token, --api-token-file ou $VM_API_TOKEN) ; sans jeton, le démon
  refuse de démarrer. Le jeton se transmet par l'en-tête X-Api-Token ou
  Authorization: Bearer … (jamais dans l'URL : les URL finissent dans les logs).
  GET /  /healthz  /status  /fans  /fans/{id}  /sensors  /config  /curves
      /curves/{nom}  /plan  /logs?limit=&level=
  POST /mode  /dry-run  /restore  /stop
  Corps : JSON plat ou formulaire, 16 Kio maximum. POST /stop et /restore sont
  journalisés ; /mode expire tout seul (ttl_s, 3600 s maximum).

SÉCURITÉ :
  Le démon rend les ventilateurs au BIOS à l'arrêt (Ctrl-C compris) et arme le
  watchdog `thinkpad_acpi` (retour automatique à un régime sûr même en cas de
  kill -9). Aucune configuration ne peut faire tourner un ventilateur plus vite
  que son maximum, ni le laisser à l'arrêt au-delà des seuils d'urgence.";

/// Ligne de commande complète.
#[derive(Parser, Debug)]
#[command(
    name = "ventilator-manager",
    version,
    about = "Gestion intelligente des ventilateurs (ThinkPad / hwmon) : courbes, hystérésis, supervision",
    after_help = AFTER_HELP,
    propagate_version = true
)]
pub struct Cli {
    /// Verbosité : -v (debug), -vv (trace)
    #[arg(short = 'v', long = "verbose", action = clap::ArgAction::Count, global = true)]
    pub verbose: u8,

    /// N'affiche que les erreurs
    #[arg(short = 'q', long = "quiet", global = true)]
    pub quiet: bool,

    /// Fichier de configuration TOML
    #[arg(short = 'c', long = "config", value_name = "FICHIER", global = true)]
    pub config: Option<PathBuf>,

    /// N'écrit rien dans le matériel : journalise seulement les consignes
    #[arg(long = "dry-run", global = true)]
    pub dry_run: bool,

    /// Utilise un ventilateur et des capteurs simulés (aucun privilège requis)
    #[arg(long = "simulate", global = true)]
    pub simulate: bool,

    /// Sortie JSON (pour `list` et `monitor`)
    #[arg(long = "json", global = true)]
    pub json: bool,

    /// Format du journal : `text` (lisible) ou `json` (une ligne = un objet)
    #[arg(
        long = "log-format",
        value_name = "FORMAT",
        value_enum,
        default_value = "text",
        global = true
    )]
    pub log_format: LogFormat,

    /// Écoute une API HTTP/JSON sur ADRESSE, ex. `127.0.0.1:7654` (commande `run`)
    #[arg(long = "listen", value_name = "ADRESSE", global = true)]
    pub listen: Option<String>,

    /// Jeton exigé par l'API ; obligatoire si `--listen` sort du loopback
    ///
    /// Visible dans `ps` : préférez `--api-token-file`.
    #[arg(
        long = "api-token",
        value_name = "JETON",
        env = "VM_API_TOKEN",
        global = true
    )]
    pub api_token: Option<String>,

    /// Fichier contenant le jeton d'API (0600 recommandé, invisible dans `ps`)
    #[arg(
        long = "api-token-file",
        value_name = "FICHIER",
        env = "VM_API_TOKEN_FILE",
        global = true,
        conflicts_with = "api_token"
    )]
    pub api_token_file: Option<PathBuf>,

    #[command(subcommand)]
    pub command: Command,
}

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
