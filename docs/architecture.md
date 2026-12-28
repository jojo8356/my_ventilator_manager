# Architecture du programme

## 1. Vue d'ensemble

```text
                     ┌──────────────────────────────────────────────┐
  config.toml ─────► │ Plan::build                                  │
  (serde/toml)       │  • résolution des capteurs (motifs/alias)     │
                     │  • association ventilateur ↔ backend          │
                     │  • regroupement par politique identique       │
                     └───────────────┬──────────────────────────────┘
                                     │ Plan { policies, specs, groups }
                                     ▼
   ┌─────────────────────────────────────────────────────────────────────────┐
   │ supervisor::run                                                         │
   │                                                                         │
   │  thread « vm-sampler »            Shared = Arc<(Mutex<State>,Condvar)>  │
   │  ┌──────────────────┐   seq+1     ┌────────────────────────────────┐    │
   │  │ capteurs + charge│ ──────────► │ sample: Option<Sample>         │    │
   │  │ (period 750 ms)  │ notify_all  │ stop: bool                     │    │
   │  └──────────────────┘             └───────┬────────────────────────┘    │
   │                                           │ attente bloquante           │
   │        ┌──────────────────────────────────┴─────────────────────┐       │
   │        ▼                                                        ▼       │
   │  thread « vm-fan-0 »                                     « vm-fan-1 »    │
   │  ┌─────────────────────────────┐         ┌─────────────────────────────┐ │
   │  │ Runtime (par ventilateur)   │         │ Runtime                      │ │
   │  │ fuse → lissage → courbe     │   ...   │ ...                          │ │
   │  │ → garde-fous → write(2)     │         │                              │ │
   │  └──────────────┬──────────────┘         └──────────────┬───────────────┘ │
   │                 ▼                                        ▼               │
   │        Tel: Arc<Vec<FanTel>> (atomiques, sans verrou)                    │
   │                                                                          │
   │ boucle principale : liveness, redémarrages (backoff), quarantaine,       │
   │                     résumé périodique, signaux, arrêt propre             │
   └─────────────────────────────────────────────────────────────────────────┘
```

## 2. Modules

Un **dossier par module**, des fichiers de moins de 200 lignes (le plus gros du
dépôt : `tests/api_e2e.rs`, 189 lignes). Chaque dossier ré-exporte son API depuis son `mod.rs`
(`pub use`), donc les chemins `crate::curve::advance`,
`crate::backend::FanBackend`, etc. sont inchangés.

| Module | Fichiers (lignes) | Responsabilité | E/S ? |
|---|---|---|---|
| `src/main.rs` (35) | — | binaire : arguments, journalisation, code de sortie | démarrage |
| `src/lib.rs` (66) | — | bibliothèque : déclaration des modules, `deny(unsafe_code)` | non |
| `src/commands/` | `mod` 34, `calibrate` 33, `check` 116, `common` 24, `dispatch` 43, `gen_config` 25, `list` 61, `monitor` 31, `restore` 36, `run` 112 | une sous-commande par fichier (dispatch, list, check, run…) | oui |
| `src/cli/` | `mod` 92, `command` 89, `help` 30 | définition clap (globales + sous-commandes) | non |
| `src/config/` | `mod` 37, `curves` 63, `fan` 87, `load` 49, `model` 34, `tests` 112, `types` 94, `validate` 83 | TOML, validation, courbes, profils | lecture fichier |
| `src/curve/` | `mod` 31, `advance` 98, `builtin` 46, `level` 30, `shape` 98, `tests` 111 | courbes, hystérésis, pentes, cran ↔ PWM | non |
| `src/controller/` | `band` 75, `evaluate` 123, `fusion` 28, `mod` 39, `oscillation` 141, `oscillation_tests` 134, `policy` 74, `reason` 75, `runtime` 47, `tests` 161, `tracker` 59 | fusion, lissage, anticipation, détection du yo-yo, réglage proposé | non |
| `src/sensors/` | `mod` 28, `basic` 16, `cpu` 51, `discover` 161, `load` 11, `select` 66, `sensor` 44, `tests` 72 | découverte `hwmon`/`thermal`, motifs, charge CPU | oui |
| `src/devices/` | `mod` 34, `detect` 68, `detect_fans` 83, `diag` 80, `spec` 59, `tests` 29 | détection, `DeviceSpec` réouvrable, diagnostic | oui |
| `src/backend/` | `mod` 35, `fan_trait` 39, `hwmon` 84, `hwmon_fan` 102, `mock` 76, `mode` 69, `tests` 35, `tpacpi` 123 | `FanBackend` : tpacpi, hwmon, mock | oui |
| `src/supervisor/` | `mod` 68, `actuator` 80, `actuator_loop` 196, `devices_map` 49, `health` 48, `manual_tests` 92, `options` 35, `plan` 116, `restorer` 55, `run` 177, `sampler` 101, `session` 148, `shared` 100, `startup` 34, `telemetry` 117, `tests` 101 | threads, supervision, `Restorer`, télémétrie, consigne manuelle | oui |
| `src/api/` | `mod` 73, `auth` 106, `auth_tests` 106, `config_dto` 160, `curves_dto` 63, `dto` 188, `input_tests` 152, `limits` 36, `meta` 101, `read` 145, `response` 124, `router` 58, `security_tests` 150, `server` 141, `state` 125, `support` 129, `tests` 125, `token` 116, `write` 185, `write_fields` 136, `write_tests` 132 | API interne axum/tokio : routes, auth, handlers, état | socket locale |
| `src/json/` | `mod` 31, `convert` 47, `fields` 183, `form` 72, `parse` 176, `security_tests` 130, `tests` 81, `value` 167 | JSON maison : encodage (logs, API) et analyse des corps | non |
| `src/logging/` | `mod` 88, `buffer` 89, `format` 159, `tests` 187 | journal texte/JSON + tampon circulaire pour `GET /logs` | stderr |
| `src/monitor.rs` (186) | — | affichage temps réel (lecture seule) | oui |
| `src/calibrate/` | `mod` 23, `run` 148, `suggest` 57, `tests` 29 | balayage consigne → régime, courbe proposée | oui |
| `src/mock.rs` (180) | — | modèle thermique simulé | non |
| `src/signals.rs` (54) | — | SIGINT/SIGTERM/API → `AtomicBool` | oui |
| `src/util.rs` (165) | — | sysfs/procfs, verrous, conversions | oui |
| `tests/` | `api_e2e` 189, `cli` 88, `config` 111, `install-smoke.sh` 91 | intégration : `api_e2e`, `cli`, `config` (socket réelle, aucun privilège) ; essai à blanc du script d'installation | non |
| `install.sh` (151) | — | installation permanente en root : binaire, configuration, option noyau, unité systemd | système |

`src/` : 10437 lignes ; `tests/` : 388 lignes ; 172 tests
(`#[test]` + `#[tokio::test]`). **Aucun fichier à 200 lignes ou plus.**

Dépendances directes : `anyhow`, `clap` (+`clap_complete`), `env_logger`, `log`,
`serde`, `toml`, et pour l'API `axum`, `tokio`, `tower`. `serde_json` et
`http-body-util` sont **réservés aux tests** (`[dev-dependencies]`) : le binaire
n'embarque ni sérialiseur JSON générique ni client HTTP.

### 2.1 API interne (facultative)

`src/api/` embarque un serveur **axum** sur **tokio**, activé par `run --listen`.
C'est le seul endroit du programme qui utilise un ordonnanceur asynchrone : le
runtime (deux threads de travail) est créé dans `api::server::serve` et confiné au
thread `vm-api`, donc la régulation reste un ensemble de threads bloquants
prévisibles. L'API partage les `Arc` du superviseur : **aucun second chemin de
décision**, donc rien à synchroniser de plus.

L'empilement des couches est unique et déclaratif (`api/router.rs`) : auth →
borne de concurrence → limite de corps → handlers → `fallback` 404/405. Ajouter
une route = une ligne dans la table plus un handler ; l'authentification, les
erreurs JSON et les en-têtes de sécurité (`no-store`, `nosniff`) sont déjà là.

Un jeton est obligatoire dès qu'un jeton est configuré, et le démon refuse de
démarrer hors loopback sans jeton. Références : [`api.md`](api.md) (contrat
HTTP), [`threat-model.md`](threat-model.md) (menaces), [`testing.md`](testing.md)
(tests).

### 2.2 Journal

`src/logging/` remplace la mise en forme d'`env_logger` (le filtrage `-q`/`-v`/
`RUST_LOG` reste le sien) : `--log-format text` (défaut) ou `json` (une ligne =
un objet `{ts, level, target, msg, uptime_ms}`). Chaque ligne qui passe le filtre
est aussi recopiée dans un tampon circulaire de 2 000 entrées servi par
`GET /logs` — de quoi lire les logs depuis un autre programme sans toucher à
systemd. `src/json/` fournit l'encodeur partagé (logs + API) et l'analyseur des
corps de requête (objet plat ou formulaire).

Règle de dépendance : `curve` et `controller` **n'importent ni `backend` ni
`util`**. La logique de décision est donc testable sans matériel, et le
`unsafe`/les E/S sont concentrés dans `util`, `signals` et `backend`.

## 3. Threads : combien, pourquoi, et à quel coût

| Thread | Nombre | Rôle | Réveils |
|---|---|---|---|
| superviseur | 1 (principal) | liveness, redémarrages, arrêt propre | 5/s (boucle 200 ms) |
| échantillonneur | 1 | lit tous les capteurs, publie un `Sample` | 1,3/s (`poll_interval_ms`) |
| actionneur | 1 par **groupe de politiques** | évalue et écrit les consignes | 1,3/s par groupe |
| API (`vm-api`) | 0 ou 1 | runtime tokio (2 threads de travail) + accueil des connexions | à la demande |

Total typique sur un T560 : **3 threads sans l'API**, ~8 réveils par seconde, moins
de 1 % de CPU, quelques centaines de Kio de RSS. Avec `--listen`, on ajoute le
thread `vm-api` et ses deux threads de travail tokio, qui dorment quand personne
n'appelle l'API. Les threads sont nommés (`vm-sampler`, `vm-fan-0`, `vm-api`) pour
que `htop -H` et `gdb` restent lisibles.

### Pourquoi un seul échantillonneur ?

Deux actionneurs qui lisent les capteurs séparément peuvent voir des valeurs
incohérentes (et des horodatages différents) : les ventilateurs « pompent » alors
en opposition de phase. Avec un échantillonneur unique, chaque cycle possède un
`seq` et un `at_ms` communs : **toutes les décisions sont prises sur la même
photographie thermique**.

### Pourquoi un thread par *groupe de politiques*, et non par ventilateur ?

`Policy::group_key()` calcule une empreinte de la politique (courbe, capteurs,
lissage, bornes, garde-fous). Deux ventilateurs identiques partagent un thread :

* deux fois moins de réveils et de verrous ;
* impossible de les désynchroniser (ils écrivent la même consigne au même
  instant) ;
* à l'inverse, deux politiques **différentes** ont chacune leur thread, donc un
  `write(2)` lent sur un EC ne retarde pas l'autre ventilateur.

Sur un T560 (un seul ventilateur) cela donne un groupe ; sur une machine de
bureau à 6 ventilateurs avec 3 politiques distinctes, 3 threads au lieu de 6.

### Synchronisation

* `Arc<(Mutex<SharedState>, Condvar)>` : un seul verrou pour l'échantillon et le
  drapeau d'arrêt. Les threads **dorment** dans `Condvar::wait_timeout` ; il n'y a
  aucune scrutation active et l'arrêt est immédiat (`notify_all`).
* `Arc<Vec<FanTel>>` : télémétrie en atomiques (`pwm`, `rpm`, `temp_milli`,
  `reason`, `writes`, `errors`…) lue sans verrou par le résumé périodique.
* Les verrous ignorent l'empoisonnement (`util::lock`) : un thread qui panique ne
  peut pas bloquer la remise en mode automatique.

## 4. Chaîne de décision

```text
capteurs ──► fuse() ──► + offset ──► TempTracker ──► curve::advance() ──► bornes
             (max)                   (EMA + pente)    (hystérésis,        min/max
                                                        résidence, pente)
   ──► kick ──► rpm_guard ──► Target { pwm, index, temp, reason }
```

1. **`fuse`** — maximum des capteurs sélectionnés, valeurs non finies ou hors
   `[-10, 150] °C` ignorées. Aucun capteur lisible ⇒ pas de nouvelle consigne
   (on **conserve** la précédente plutôt que de mettre 0).
2. **`TempTracker::update`** — lissage exponentiel à constante de temps
   indépendante de la période (`α = 1 − e^(−Δt/τ)`), puis pente lissée
   (`0,6·pente + 0,4·pente_instantanée`) et anticipation bornée à +6 °C.
3. **`curve::advance`** — montée immédiate vers le palier cible (bornée par
   `max_step_up`), descente seulement sous le seuil `down` **et** après
   `min_dwell_ms`.
4. **Bornes** `[min_pwm, max_pwm]`, **coup de fouet** si l'on repart de 0,
   **garde tachymétrique** si `rpm == 0` trois cycles de suite alors que la
   consigne est ≥ 40.
5. **Garde-fous** évalués **avant** la courbe : `temp ≥ emergency_c` ⇒ dernier
   palier ; `temp ≥ panic_c` ⇒ `max_pwm` (voire `full-speed` via `restore`/
   `calibrate` si l'utilisateur le décide).

Chaque consigne porte une `Reason` (`Steady`, `Up`, `Down`, `Emergency`, `Panic`,
`Kick`, `RpmGuard`, `Clamp`, `Anticipation`) journalisée en `debug!` et exposée
dans la télémétrie : on peut donc expliquer *pourquoi* le ventilateur a accéléré,
pas seulement constater qu'il l'a fait.

## 5. Écriture matérielle : cache et réécriture

* On n'écrit que si la consigne change (`last_written_pwm`) ;
* on réécrit quand même toutes les `refresh_ms` (10 s par défaut) pour nourrir le
  watchdog `thinkpad_acpi` (sinon le noyau reprend la main après 120 s) [1] ;
* toutes les 5 s, on relit le mode réel : si le firmware est repassé en `auto`
  (typiquement après une reprise de veille), le cache est invalidé et la consigne
  est réappliquée au cycle suivant, avec un avertissement dans le journal ;
* 3 erreurs d'écriture consécutives ⇒ `set_auto()` puis sortie du thread (le
  superviseur décide de relancer ou de mettre en quarantaine).

## 6. Modes de défaillance et réactions

| Panne | Détection | Réaction |
|---|---|---|
| capteur muet | `read_all()` renvoie `None` | consigne conservée, compteur d'erreurs, avertissement |
| capteurs figés (valeur constante) | `sampler_hb` plus vieux que 3 × `sensor_stale_ms` | avertissement explicite |
| thread échantillonneur mort | `sampler_alive == false` | arrêt de sécurité : `Err`, remise en `auto` via `Restorer` |
| thread actionneur mort | `JoinHandle::is_finished()` | redémarrage avec backoff exponentiel (×2, plafond 5 s) |
| actionneur qui échoue en boucle | compteur de tentatives > `max_restarts` | quarantaine : `set_auto()` + journal `error!` |
| écriture refusée (droits, `fan_control=0`) | `write(2)` en erreur | 3 essais, puis `set_auto()` et message d'aide |
| ventilateur bloqué (0 tr/min) | `rpm_guard` | +1 cran jusqu'à `max_pwm` |
| surchauffe | `emergency_c` / `panic_c` | dernier palier / plein régime |
| `kill -9` | — | le watchdog matériel rend la main à l'EC en ≤ 120 s [1] |
| `Ctrl-C` / `SIGTERM` | handler → `AtomicBool` | arrêt des threads, `Restorer::drop` ⇒ `auto` |
| reprise de veille | mode relu = `auto` | cache invalidé, contrôle réappliqué |

## 7. Les trois étages de sécurité

1. **Logiciel** : bornes d'urgence/panique, garde tachymétrique, clamp
   `[min_pwm, max_pwm]`, refus de toute température aberrante.
2. **RAII** : `Restorer` rend la main au BIOS sur *toute* sortie de portée
   (`?`, `panic` géré par le hook, signal) ; `--dry-run` ne touche jamais au
   matériel.
3. **Matériel** : watchdog `thinkpad_acpi` armé à 120 s ; même un
   `kill -9`/`systemd` qui tue brutalement aboutit à un niveau sûr choisi par
   l'EC.

## 8. CLI

| Commande | Rôle | Écrit ? |
|---|---|---|
| `list` | inventaire matériel + capteurs + backends | non |
| `monitor` | suivi temps réel (`--json`, `-n`) | non |
| `run` | régulation (`--profile`, `--duration`, `--once`, `--simulate`, `--dry-run`) | oui |
| `calibrate` | table cran → régime, courbe proposée | oui |
| `restore` | remise en `auto` + désarmement du watchdog | oui |
| `check` | diagnostic complet (droits, module, config, tachymètre) | non (test d'écriture idempotent) |
| `gen-config` | écrit la configuration d'exemple | fichier |
| `completions` | complétions bash/zsh/fish | non |

Options globales : `-v/-q` (verbosité), `-c FICHIER`, `--dry-run`, `--simulate`,
`--json`.

## 9. Configuration

Hiérarchie de recherche : `--config` ➜ `/etc/ventilator-manager/config.toml` ➜
`./config/ventilator-manager.toml` ➜ configuration embarquée (`include_str!`).

`deny_unknown_fields` est activé : une faute de frappe (`curvee = "silent"`)
produit une erreur explicite au démarrage plutôt qu'un réglage silencieusement
ignoré. Les températures acceptent indifféremment `92` et `92.5` (désérialisation
via un type `Int`/`Float` non taggé).

Validation : noms uniques, `min_pwm ≤ max_pwm`, `emergency_c < panic_c`,
`panic_c ≤ 110 °C`, courbes monotones, `down ≤ up`, courbe référencée existante,
`poll_interval_ms ≥ 100`.

## 10. Extension

* **Nouveau backend** (ex. `nbfc`, `dell_smm`, EC Acer) : implémenter
  `FanBackend` (7 méthodes), ajouter une variante `DeviceSpec` et un bras dans
  `detect_devices`. Rien d'autre ne change.
* **Nouvelle politique** : soit une courbe dans le TOML, soit un profil nommé
  dans `curve::builtin`.
* **Nouvelle métrique d'entrée** (charge GPU, puissance package via RAPL) :
  ajouter le champ à `Sample`, l'alimenter dans `sampler_main`, l'utiliser dans
  `controller::evaluate` — toujours sans E/S dans le contrôleur.

## 11. Bibliothèque, binaire et tests

Le crate produit **deux** cibles : le binaire `ventilator-manager` (`src/main.rs`,
réduit à l'analyse des arguments) et la bibliothèque `ventilator_manager`
(`src/lib.rs`), qui expose les modules. C'est ce qui rend possible :

- les tests d'intégration du répertoire `tests/` (CLI, configuration, API sur une
  vraie socket), qui ne voient que l'API publique ;
- la réutilisation du plan, des courbes ou du serveur d'API par un autre
  programme Rust.

`#![deny(unsafe_code)]` est déclaré dans `src/lib.rs` ; les deux appels système
nécessaires portent une dérogation locale et documentée.

```bash
cargo test --all-targets              # unitaires + intégration, sans privilège
cargo run -- run --simulate --once    # fumée : monde simulé, 1 cycle
cargo run -- monitor --simulate -n 5  # affichage sans matériel
cargo run -- check                    # diagnostic réel (lecture)
```

Carte complète des tests, niveaux et limites : [`testing.md`](testing.md).
En résumé : décision pure (`curve`, `controller`), sécurité de l'API
(authentification, entrées hostiles, limites), robustesse de l'analyseur JSON et
du journal (injection de ligne), validation de la configuration, et parcours de
bout en bout sur socket réelle (`tests/api_e2e.rs`).

## 12. Références

Voir [`docs/ventilateurs-optimisation.md`](ventilateurs-optimisation.md) §10 pour
les sources (documentation noyau `thinkpad-acpi`, ArchWiki, `thinkfan.conf(5)`,
ARK Intel, Notebookcheck).
