# Tests et intégration continue

La règle du dépôt : **tout ce qui décide est testable sans matériel**. La
régulation (`curve`, `controller`) est pure, l'API se construit sur un `ApiState`
simulé, et le matériel est isolé derrière `backend`. Il en découle trois niveaux
de tests.

## 1. Trois niveaux

| niveau | emplacement | ce qu'il prouve | privilèges |
|---|---|---|---|
| unitaire | `src/**/tests.rs`, `src/**/*_tests.rs` | logique : courbes, contrôleur, JSON, journal, API en mémoire | aucun |
| intégration | `tests/*.rs` | contrat public : CLI, configuration, API sur une **vraie** socket | aucun |
| terrain | `cargo test` sur la machine cible + `check`/`calibrate` | matériel réel, watchdog, capteurs | root |

Aucun test ne doit exiger root : `--simulate` et `--dry-run` existent pour cela,
et les tests d'intégration utilisent `DeviceSpec::Mock`.

**172 tests** au total : 147 dans la bibliothèque (`cargo test --lib`), 25 dans
`tests/` — 7 pour l'API sur socket réelle, 8 pour le contrat de la CLI, 10 pour
la validation du TOML.

## 2. Lancer les tests

```bash
cargo test --all-targets        # unitaires + intégration (+ binaires)
cargo test --doc                # exemples de documentation
cargo test api::security        # une famille de tests
cargo test -- --nocapture       # voir la sortie du journal
```

## 3. Carte des tests (par risque couvert)

| domaine | fichiers | exemples |
|---|---|---|
| courbes et hystérésis | `src/curve/tests.rs` | montée/descente, temps de résidence |
| décision | `src/controller/tests.rs` | panique, urgence, anti-tachy-muet, anticipation |
| yo-yo | `src/controller/oscillation_tests.rs` | bascules rapides vs montée lente, délai de garde |
| auto-réglage | `src/controller/oscillation_tests.rs` | amplitude sur oscillation confirmée, pic de charge ignoré, bande jamais rétrécie |
| de bout en bout | `tests/api_e2e.rs` | vraie socket, 401, 413, slowloris |
| sécurité API | `src/api/security_tests.rs` | jeton partout, en-têtes, `/healthz` muet |
| entrées hostiles | `src/api/input_tests.rs` | traversée, `%00`, bodies malformés, bornes |
| commandes API | `src/api/write_tests.rs` | `/mode`, TTL, `/dry-run`, `/restore`, `/stop` |
| primitives d'accès | `src/api/auth_tests.rs` | durée constante, loopback, `Bearer` |
| JSON hostile | `src/json/security_tests.rs` | profondeur, échappements, `%XX` |
| journal | `src/logging/tests.rs` | format, filtrage, injection de ligne |
| consigne manuelle | `src/supervisor/manual_tests.rs` | expiration, indices hors bornes |
| configuration | `tests/config.rs` | une règle de validation par test |
| ligne de commande | `tests/cli.rs` | conflits, valeurs par défaut, formats |
| `--listen` | `src/commands/run_tests.rs` | port seul, IPv6, refus explicites |

Les tests sont **parallélisables** : chaque test d'API construit son propre état,
chaque test de bout en bout écoute sur un port éphémère (`:0`). Les seuls états
globaux touchés sont le tampon de journal (remis à zéro par les tests qui le
remplissent) et le drapeau d'arrêt (remis à zéro par `signals::reset`).

## 4. Intégration continue

`.github/workflows/ci.yml` :

| job | bloquant | rôle |
|---|---|---|
| `test` (stable, beta) | oui | compilation, tests, doc testée |
| `warnings` | oui | `cargo build --all-targets` sans le moindre avertissement |
| `clippy` (correction) | oui | `clippy::correctness`, `clippy::suspicious` |
| `docs` | oui | `cargo doc --document-private-items` |
| `msrv` (1.85) | oui | compile avec la version annoncée dans `Cargo.toml` |
| `format` | oui | `cargo fmt --check` |
| `install` | oui | `install.sh` : syntaxe POSIX, installation à blanc, idempotence, désinstallation |
| `audit` | non | `cargo audit` sur les dépendances |

Les jobs qui vérifient le code recompilent le crate avant de mesurer
(`cargo clean -p ventilator-manager`). Sans cela, `Swatinem/rust-cache` peut
restaurer des artefacts plus récents que les sources : `cargo` ne compile rien,
et un contrôle d'avertissement réussit sans avoir rien regardé — constaté sur ce
dépôt, 3 s au lieu de 60 s, avec un avertissement bien présent dans le code.

Le job `install` exécute `tests/install-smoke.sh` : `PREFIX` redirige l'installation
dans un dossier temporaire et le binaire est remplacé par un bouchon, donc rien de
réel n'est installé. Il vérifie la syntaxe, l'arborescence écrite, qu'une
configuration existante survit à un second passage, et que `--uninstall` retire
binaire et unité en gardant la configuration. Ce qui n'est **pas** couvert : le
chemin `systemctl` (pas de systemd dans le conteneur CI) et le matériel réel.

Deux jobs seulement restent *informatifs* : le lint de style, qui signale sans
interdire, et l'audit, qui dépend du réseau. Les autres bloquent, et c'est
délibéré : depuis que le formatage et la MSRV sont passés au vert, un retour au
rouge y serait un vrai défaut, pas du bruit de fond.

## 5. Ce que les tests ne couvrent pas

- **matériel réel** : écriture dans `thinkpad_acpi`, armement du watchdog,
  valeurs de capteurs. Vérifié par `ventilator-manager check` sur la cible.
- **coupure de courant** en mode manuel : seule la conception (watchdog + remise
  au BIOS) le couvre, pas un test.
- **charge concurrente extrême** au-delà de 32 requêtes simultanées : la borne
  est testée fonctionnellement, pas en performance.
- **Formats de journal tiers** (Loki, Elastic) : on vérifie que la ligne est du
  JSON valide, pas l'ingestion côté serveur.

## 6. Ajouter un test

1. Choisir le niveau : logique pure → unitaire ; contrat public → `tests/`.
2. Un test = **une** propriété, nommée en anglais à l'impératif
   (`an_expired_command_is_purged_on_read`), avec une phrase en français qui
   explique *le risque* couvert.
3. Pas de matériel, pas de root, pas de `sleep` long : le test doit tenir en
   quelques millisecondes et fonctionner en parallèle.
4. État global (monde simulé, tampon de journal) : le test prend
   `mock::test_guard()` ou `BUFFER_LOCK`. Sans cela, deux tests se marchent
   dessus et le résultat dépend de l'ordonnancement des threads — c'est
   exactement pourquoi `fan_stops_below_stall_pwm` échouait une fois sur cinq
   alors que tout le reste était vert.
5. Un correctif de sécurité **arrive avec** son test ; `SECURITY.md` liste la
   correspondance garantie → test.
