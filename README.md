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
| Sans matériel | `--simulate` (modèle thermique) et `--dry-run` (journalise les consignes) |

Côté Rust : `clap` (arguments, sous-commandes, complétions), `log` + `env_logger`
(journalisation), `serde` + `toml` (configuration), `anyhow` (erreurs
contextualisées). Aucun `async`, aucun `unsafe` hors des deux appels libc minimaux
(`geteuid`, `signal`).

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

# 4. service
sudo ventilator-manager gen-config --path /etc/ventilator-manager/config.toml
sudo cp systemd/ventilator-manager.service /etc/systemd/system/
sudo systemctl enable --now ventilator-manager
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
| [`docs/ventilateurs-optimisation.md`](docs/ventilateurs-optimisation.md) | état de l'art de l'optimisation des ventilateurs : 16 règles justifiées, pièges, courbes, protocole de validation, sources |
| [`docs/architecture.md`](docs/architecture.md) | architecture du programme : modules, threads, algorithmes, modes de défaillance, extension |
| [`docs/installation.md`](docs/installation.md) | installation Debian, systemd, veille/reprise, dépannage |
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

Ce logiciel écrit dans des attributs noyau qui commandent du matériel.
Il est fourni tel quel, sans garantie ; validez toujours avec
`--dry-run` puis `--once` avant de l'installer comme service.

---

## Développement

```bash
cargo test                 # tests unitaires (aucun privilège, aucun matériel)
cargo run -- run --simulate --once
cargo run -- monitor --simulate -n 5
cargo clippy --all-targets
cargo fmt
```

Structure : la logique de décision (`curve`, `controller`) n'a **aucune** E/S ;
les accès matériels sont isolés dans `backend`, `devices` et `util`. Voir
[`docs/architecture.md`](docs/architecture.md) §2.

## Licence

MIT — voir [`LICENSE`](LICENSE).
