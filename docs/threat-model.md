# Modèle de menaces

Document de travail pour les revues de sécurité : ce que le démon manipule, qui
peut l'atteindre, et ce qui empêche chaque abus. Chaque contre-mesure renvoie au
test qui la vérifie (voir aussi [`testing.md`](testing.md)).

## 1. Actifs

| actif | pourquoi il compte | conséquence d'une compromission |
|---|---|---|
| le ventilateur (PWM, mode) | c'est le matériel piloté | usure, bruit, surchauffe si mal piloté |
| la boucle de régulation | elle décide à 1 Hz | un arrêt du ventilateur fait throttler le CPU ; un plein régime permanent l'use |
| le jeton d'API | il autorise toute écriture | prise de contrôle du démon par un processus local |
| le journal | il sert de preuve d'incident | un journal falsifiable rend l'analyse impossible |
| la configuration TOML | elle définit les bornes | des bornes absurdes annulent les garde-fous |

## 2. Frontières de confiance

```text
  root (l'opérateur)                    utilisateur local non privilégié
        │  CLI, TOML, systemd                     │  socket 127.0.0.1:7654
        ▼                                         ▼
  ┌──────────────────────────────────────────────────────────┐
  │  ventilator-manager (root)                              │
  │  cli → commands → supervisor (threads) → backend → sysfs │
  └──────────────────────────────────────────────────────────┘
        │
        ▼
   /sys/class/hwmon/*, /proc/acpi/ibm/fan, watchdog
```

Trois entrées non fiables : **la ligne de commande**, **le fichier TOML**, **la
requête HTTP**. Les deux premières viennent d'un opérateur (root), la troisième
peut venir de n'importe quel processus local.

## 3. Menaces et contre-mesures

### T1 — Prise de contrôle de l'API par un processus local

*Scénario* : un programme non privilégié atteint `127.0.0.1:7654` et impose
`pwm=0` (« ventilo à l'arrêt ») ou `POST /stop` en boucle.

- Écoute **loopback** par défaut ; hors loopback, un jeton est **obligatoire**
  sinon le démon refuse de démarrer (`api::server::serve`).
- Consigne manuelle à **TTL** (défaut 30 s, plafond 3600 s) : une commande
  oubliée ne fige rien (`supervisor::manual_for` purge à la lecture).
- Plafond matériel : `max_pwm` de la configuration ; la consigne manuelle ne peut
  pas le dépasser (`supervisor/actuator_loop.rs`).
- Seuil de panique : au-delà de `panic_c`, la régulation de sécurité reprend la
  main sur la consigne manuelle.
- Test : `api::security_tests::a_configured_token_is_required_even_from_loopback`,
  `supervisor::manual_tests::an_expired_command_is_purged_on_read`.

### T2 — Vol du jeton

*Scénario* : lecture de `/proc/<pid>/cmdline` ou `/proc/<pid>/environ`, ou d'un
fichier de jeton trop permissif.

- `--api-token-file` évite `ps` ; avertissement si le fichier est lisible par le
  groupe ou les autres (`api::token::permissions_are_loose`), avertissement si le
  jeton est court.
- Jeton accepté uniquement dans les en-têtes ; **jamais** dans l'URL, jamais
  recopié dans une ligne de journal (`--verbose` compris).
- Test : `api::token::tests::loose_permissions_are_detected`,
  `api::security_tests::the_token_is_never_accepted_from_the_url`.

### T3 — Devinette du jeton (canal auxiliaire temporel)

*Scénario* : mesure du temps de réponse pour reconstruire le jeton octet par
octet.

- Comparaison **à durée constante**, longueur comparée d'abord (une longueur
  différente est un refus immédiat, sans information utile).
- Test : `api::auth_tests::constant_time_comparison_is_exact`.

### T4 — Entrées hostiles dans l'API (traversée, injection, DoS)

*Scénario* : sélecteur `../../etc/passwd`, `%00`, sélecteur de 100 000 octets,
corps de 500 Mo, JSON à 10 000 niveaux d'imbrication, `?limit=999999999`.

- Le sélecteur ne sert qu'à comparer à des noms connus : **aucun** chemin de
  fichier n'en est construit (`api::state::resolve_fans`).
- Corps limité à 16 Kio (couche `DefaultBodyLimit` **et** revérification dans le
  handler), 32 requêtes en vol maximum, `limit` borné à 1..=1000.
- L'analyseur JSON n'accepte qu'un objet **plat** : aucune récursion, donc aucune
  bombe de profondeur.
- Tests : `api::input_tests::*` (six tests), `json::security_tests::*`.

### T5 — Falsification du journal

*Scénario* : un nom de dispositif ou un message contenant `\n` fabrique une
fausse entrée « tout va bien » après une vraie erreur.

- Les caractères de contrôle sont échappés en texte (`logging::sanitise`) et par
  l'encodeur JSON.
- Test : `logging::tests::messages_cannot_forge_log_lines`,
  `logging::tests::json_lines_stay_valid_json_for_hostile_messages`.

### T6 — Configuration annulant les garde-fous

*Scénario* : `min_pwm > max_pwm`, `emergency_c >= panic_c`, `poll_interval_ms`
absurde, courbe inexistante, noms de ventilateurs dupliqués.

- `Config::validate()` refuse tout cela **avant** le démarrage ; `resolve()`
  refuse une courbe inconnue.
- Test : `tests/config.rs` (neuf tests, un par règle).

### T7 — Panique ou arrêt brutal laissant le ventilateur en mode manuel

*Scénario* : `panic!`, `SIGKILL`, coupure de courant.

- `Restorer` rend la main au BIOS/EC à la sortie (y compris sur panique) ;
  crochet de panique qui imprime la commande de secours.
- Watchdog matériel `thinkpad_acpi` armé (`arm_watchdog_s`) : le firmware reprend
  la main même après `kill -9`.
- Test : `api::write_tests::restore_releases_every_fan` (chemin logiciel) ; le
  watchdog n'est pas testable sans matériel, il est vérifié par `check`.

### T8 — Épuisement de ressources par connexions lentes

*Scénario* : 1 000 sockets ouvertes qui n'envoient jamais la fin de leurs
en-têtes (« slowloris »).

- Runtime tokio multi-thread : une connexion lente n'occupe pas un thread
  bloquant ; 32 requêtes simultanées au maximum, les autres attendent.
- Test : `tests/api_e2e.rs::a_stalled_connection_does_not_block_the_others`.
- **Limite connue** : pas de délai d'expiration sur la *lecture* des en-têtes
  (hyper n'expose pas ce réglage via `axum::serve`). Mitigation : écoute locale,
  borne de concurrence, et le pare-feu de l'hôte. Accepté tant que l'API reste
  un canal local — à revoir si une exposition réseau devenait un cas d'usage.

## 4. Hors périmètre

- Attaquant **root** ou noyau compromis.
- Attaques physiques (EC, firmware, SPI) et canaux électromagnétiques.
- Matériel non ThinkPad/non `hwmon` : les backends tiers sont hors périmètre.
- Chaîne d'outils de compilation et registre crates.io : on s'appuie sur
  `cargo audit` (CI) et sur le petit nombre de dépendances directes.
