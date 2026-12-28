# my_ventilator_manager — `ventilator-manager`

Gestionnaire de ventilateurs pour Linux (ThinkPad et matériel `hwmon`) écrit en
Rust. Il remplace avantageusement un `thinkfan` statique par une régulation
**lissée, à hystérésis, anticipée et supervisée par threads**, avec des garde-fous
thermiques et un retour automatique au BIOS/EC en toutes circonstances.

Cible de référence de ce dépôt : **ThinkPad T560 `20FJS03M00`** (i7-6600U,
Debian 13, un ventilateur piloté par l'EC), mais tout matériel exposant
`/proc/acpi/ibm/fan` ou des attributs `pwmN`/`pwmN_enable` convient.

---

## Ce que ça fait

| Fonction | Détail |
|---|---|
| Courbes par ventilateur | paliers `[pwm, seuil_montée, seuil_descente]`, hystérésis 3–5 °C |
| Lissage + anticipation | filtre exponentiel (τ ≈ 4 s) et correction de pente pour compenser la latence de l'EC |
| Fusion de capteurs | maximum des capteurs choisis (alias `cpu`, `gpu`, `carte`, `ssd`, `wifi`), valeurs aberrantes ignorées |
| Anti-yo-yo | temps de résidence minimal, pentes bornées, socle de consigne |
| Garde-fous | `emergency_c` (dernier cran), `panic_c` (plein régime), garde tachymétrique |
| Threads intelligents | 1 échantillonneur + 1 actionneur **par groupe de politiques identiques** + superviseur |
| Tolérance aux pannes | redémarrage avec backoff exponentiel, quarantaine (retour BIOS) après N échecs |
| Sécurité | watchdog matériel `thinkpad_acpi` (≤ 120 s), remise en `auto` sur sortie/erreur/signal |
| Outils | `list`, `monitor`, `check`, `calibrate`, `restore`, `gen-config`, `completions` |
| API interne | HTTP/1.1 + JSON sur `127.0.0.1` (`--listen`) : état, capteurs, courbes, journal, consigne manuelle temporaire — utilisable en `curl`, Python, Go, Node… |
| Journal | `--log-format text` (lisible) ou `json` (une ligne = un objet), tampon circulaire exposé par `GET /logs` |
| Sans matériel | `--simulate` (modèle thermique) et `--dry-run` (journalise les consignes) |

Côté Rust : `clap` (arguments, sous-commandes, complétions), `log` + `env_logger`
(journalisation), `serde` + `toml` (configuration), `anyhow` (erreurs
contextualisées), et pour l'API `axum` + `tokio` + `tower` (HTTP/1.1, routage,
middleware). L'asynchrone est **confiné** au thread `vm-api` : la régulation reste
un ensemble de threads bloquants. `unsafe` est interdit à l'échelle du crate
(`#![deny(unsafe_code)]`), hors deux appels libc documentés (`geteuid`, `signal`).
Le JSON de l'API et des logs est écrit à la main ; `serde_json` n'est utilisé que
par les tests.

---

## API interne (pilotage sans Rust)

Le démon peut exposer une petite API HTTP/JSON : elle évite d'écrire du Rust
pour lire l'état ou agir depuis un script, un widget de barre de statut, Grafana
ou Home Assistant.

```bash
sudo ventilator-manager run --listen 127.0.0.1:7654            # loopback, sans jeton
curl -s localhost:7654/status | jq '.fan[0] | {temp_c, pwm, rpm, reason}'
curl -s -X POST localhost:7654/mode -d '{"mode":"manual","pwm":160,"ttl_s":60}'
curl -s -X POST localhost:7654/mode -d 'mode=auto'            # formulaire accepté aussi
curl -s 'localhost:7654/logs?limit=20&level=warn' | jq -r '.lines[].msg'
```

Écouter ailleurs que sur la boucle locale exige un jeton (sinon le démon refuse
de démarrer). Préférez un fichier `0600` à un argument, qui resterait visible dans
`ps` :

```bash
install -m 600 /dev/stdin /etc/ventilator-manager/api.token <<<"$(openssl rand -hex 32)"
sudo ventilator-manager run --listen 7654 --api-token-file /etc/ventilator-manager/api.token
curl -s -H "X-Api-Token: $(cat /etc/ventilator-manager/api.token)" localhost:7654/status
```

Le jeton se lit uniquement dans les en-têtes (`X-Api-Token` ou
`Authorization: Bearer …`), jamais dans l'URL. Corps limité à 16 Kio, 32 requêtes
simultanées, réponses `no-store`. Contrat complet : [`docs/api.md`](docs/api.md) ;
menaces et contre-mesures : [`docs/threat-model.md`](docs/threat-model.md).

## Journal en JSON

```bash
sudo ventilator-manager run --log-format json 2>&1 | jq -r 'select(.level=="warn") | .msg'
RUST_LOG=debug ventilator-manager monitor --log-format json | loki-push   # une ligne = un objet
```

Chaque ligne contient `ts` (ISO-8601 UTC), `level`, `target` (module), `msg` et
`uptime_ms` ; le format `text` reste le défaut.

---

## Démarrage rapide

```bash
cargo build --release
sudo install -Dm755 target/release/ventilator-manager /usr/local/bin/ventilator-manager

# 1. autoriser le contrôle du ventilateur (une fois, puis redémarrer si besoin)
echo 'options thinkpad_acpi fan_control=1' | sudo tee /etc/modprobe.d/thinkpad_acpi.conf
echo -e 'thinkpad_acpi\ncoretemp' | sudo tee /etc/modules-load.d/ventilator-manager.conf

# 2. diagnostic
ventilator-manager list
sudo ventilator-manager check

# 3. essai sans risque (simulation), puis journalisation seule, puis un cycle réel
ventilator-manager run --simulate --once
sudo ventilator-manager run --dry-run --duration 20
sudo ventilator-manager run --once

# 4. service permanent (root, au démarrage) : binaire, config, option noyau, unité
sudo ./install.sh
systemctl status ventilator-manager --no-pager
```

Documentation détaillée : [`docs/installation.md`](docs/installation.md).

---

## Commandes

```text
ventilator-manager list                     inventaire capteurs + ventilateurs
ventilator-manager monitor [-n N] [--json]  suivi temps réel (lecture seule)
ventilator-manager run [--profile NOM]      régulation
                       [--duration S] [--once] [--dry-run] [--simulate]
ventilator-manager calibrate                mesure cran → tr/min, courbe proposée
ventilator-manager restore                  rend tout au BIOS/EC
ventilator-manager check                    diagnostic (droits, module, config)
ventilator-manager gen-config [--force]     écrit la configuration d'exemple
ventilator-manager completions bash|zsh|fish
```

Options globales : `-v/-vv` (debug/trace), `-q`, `-c FICHIER`, `--dry-run`,
`--simulate`, `--json`.

---

## Documentation

| Document | Contenu |
|---|---|
| [`docs/fiche-technique-pc.md`](docs/fiche-technique-pc.md) | fiche complète de la machine (T560) : CPU, mémoire, écran, batteries, **ventilateur et FRU**, interfaces noyau, points à confirmer, sources |
| [`docs/linux-et-ventilateurs.md`](docs/linux-et-ventilateurs.md) | qui gère le ventilateur par défaut (l'EC, pas Linux), ce que le noyau peut et ne peut pas faire, comment vérifier |
| [`docs/ventilateurs-optimisation.md`](docs/ventilateurs-optimisation.md) | état de l'art de l'optimisation des ventilateurs : 16 règles justifiées, pièges, courbes, protocole de validation, sources |
| [`docs/architecture.md`](docs/architecture.md) | architecture du programme : modules, threads, algorithmes, modes de défaillance, extension |
| [`docs/installation.md`](docs/installation.md) | installation Debian, systemd, veille/reprise, dépannage |
| [`docs/service.md`](docs/service.md) | service permanent : ce qui survit au reboot, drop-ins, mise à jour |
| [`docs/api.md`](docs/api.md) | API interne HTTP/JSON : routes, sécurité, exemples `curl`/`jq`/Python |
| [`docs/testing.md`](docs/testing.md) | niveaux de tests, carte des tests, CI, ce qui n'est pas couvert |
| [`docs/threat-model.md`](docs/threat-model.md) | modèle de menaces : actifs, frontières, contre-mesures, limites |
| [`SECURITY.md`](SECURITY.md) | versions prises en charge, signalement, configuration durcie |
| [`config/ventilator-manager.toml`](config/ventilator-manager.toml) | configuration commentée (c'est aussi la configuration embarquée) |

---

## Sécurité — à lire avant de lancer en root

* Sur ThinkPad, le noyau désactive le contrôle manuel par défaut
  (`fan_control=0`). Le programme ne le contourne pas : il explique quoi faire.
* Les modes `full-speed`/`disengaged` (ventilateur non régulé) ne sont jamais
  utilisés spontanément : seulement par `restore`/`calibrate` si demandé, et pour
  la panique thermique on plafonne à `max_pwm`.
* Le watchdog `thinkpad_acpi` est armé à 120 s : si le processus est tué
  brutalement, l'EC reprend un niveau sûr sans intervention.
* `--dry-run` et `--simulate` ne touchent jamais au matériel.
* Une courbe ne remplace pas l'entretien : poussière dans le radiateur et pâte
  thermique sèche sont les causes premières d'un portable qui chauffe.
* Politique de signalement et modèle de sécurité : [`SECURITY.md`](SECURITY.md).

Ce logiciel écrit dans des attributs noyau qui commandent du matériel.
Il est fourni tel quel, sans garantie ; validez toujours avec
`--dry-run` puis `--once` avant de l'installer comme service.

---

## Développement

```bash
cargo test --all-targets   # unitaires + intégration (aucun privilège, aucun matériel)
cargo run -- run --simulate --once
cargo run -- monitor --simulate -n 5
cargo clippy --all-targets
cargo fmt
```

Le crate est **lib + bin** : `src/lib.rs` expose les modules, `src/main.rs` se
limite aux arguments, ce qui rend testables la CLI, la configuration et l'API
depuis `tests/` (socket réelle, port éphémère).

| où | quoi |
|---|---|
| `src/**/tests.rs`, `src/**/*_tests.rs` | logique pure et API en mémoire |
| `tests/api_e2e.rs` | vrai TCP : 401, 413, requête malformée, connexion lente |
| `tests/cli.rs`, `tests/config.rs` | contrat public de la CLI et validation du TOML |

Carte complète, niveaux et limites : [`docs/testing.md`](docs/testing.md) ; CI
(`.github/workflows/ci.yml`) : tests stable/beta, clippy, doc, MSRV, audit.

Structure : la logique de décision (`curve`, `controller`) n'a **aucune** E/S ;
les accès matériels sont isolés dans `backend`, `devices` et `util`. Voir
[`docs/architecture.md`](docs/architecture.md) §2.

## Licence

MIT — voir [`LICENSE`](LICENSE).
