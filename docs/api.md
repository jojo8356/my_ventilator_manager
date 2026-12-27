# API interne HTTP/JSON

Objectif : **piloter et interroger `ventilator-manager` depuis n'importe quel
langage**, sans écrire de Rust ni lier de bibliothèque. Un `curl`, trois lignes de
Python ou un widget Waybar suffisent.

```text
┌──────────────┐   HTTP/1.1 + JSON    ┌───────────────────────────────┐
│ curl, Python │ ───────────────────► │ /status /fans /sensors /logs  │
│ Go, Node,    │ ◄─────────────────── │ /config /curves /plan         │
│ Grafana…     │   {"ok":true,…}      │ POST /mode /dry-run /restore  │
└──────────────┘                      │      /stop                    │
                                      └───────────────┬───────────────┘
                                                      │ mêmes `Arc` que les threads
                                       ┌──────────────▼──────────────┐
                                       │ superviseur + actionneurs   │
                                       └─────────────────────────────┘
```

L'API ne duplique **aucune** donnée : elle lit la télémétrie atomique des
actionneurs et écrit dans l'état partagé qu'ils consultent. Ce qu'elle affiche
est donc exactement ce que la régulation fait.

Pile : **axum** (routeur typé, extracteurs, middleware) sur **tokio**, confiné au
thread `vm-api` — le superviseur reste un programme à threads bloquants. Le JSON
est produit par l'encodeur maison (`src/json`), testé par ailleurs.

---

## 1. Démarrage

```bash
# boucle locale, sans authentification (défaut sûr)
sudo ventilator-manager run --listen 127.0.0.1:7654

# un simple numéro de port suffit (→ 127.0.0.1:7654)
sudo ventilator-manager run --listen 7654

# forme recommandée dès qu'un jeton est nécessaire : un fichier 0600
sudo install -m 600 /dev/stdin /etc/ventilator-manager/api.token <<<"$(openssl rand -hex 32)"
sudo ventilator-manager run --listen 7654 --api-token-file /etc/ventilator-manager/api.token
```

Sans `--listen`, aucun port n'est ouvert : l'API est strictement facultative.

## 2. Sécurité

| Situation | Comportement |
|---|---|
| `--listen 127.0.0.1:…` ou `[::1]:…` | accepté sans jeton (connexions locales seulement) |
| `--listen` sur une autre adresse | **refus de démarrer** sans `--api-token` |
| `--api-token <secret>` | chaque requête doit fournir `X-Api-Token: <secret>` ou `Authorization: Bearer <secret>` |
| `--api-token-file <fichier>` | même chose, mais le secret reste hors de `ps` (0600 recommandé, avertissement sinon) |
| `GET /healthz` | toujours anonyme (sondage de vie, sans détail : ni températures, ni ventilateurs) |

`--api-token` et `--api-token-file` sont **exclusifs** ; les variables
`$VM_API_TOKEN` / `$VM_API_TOKEN_FILE` font la même chose. Un jeton configuré
s'applique **partout**, loopback compris : une fois qu'un secret existe, il n'y a
plus d'exception locale.

Le jeton ne se transmet **jamais** dans l'URL (`?api_token=…` est ignoré) : les
URL finissent dans les journaux d'accès et dans l'historique du shell.

Autres garde-fous :

- comparaison du jeton à **durée constante** (pas de fuite de préfixe) ;
- corps limité à **16 Kio** (`413` au-delà) et **32 requêtes** simultanées au
  maximum ; réponses en `Cache-Control: no-store` +
  `X-Content-Type-Options: nosniff`, donc jamais mises en cache ;
- les entrées hostiles (sélecteur de 8 Ko, `../../etc/passwd`, `%00`) sont
  tronquées ou refusées : elles ne sont jamais recopiées intégralement dans une
  réponse, et ne servent jamais à construire un chemin ;
- toute commande est **journalisée** (`API : …`) donc visible dans le journal
  systemd et dans `GET /logs`.

## 3. Protocole

- **HTTP/1.1** (hyper) : `keep-alive` accepté, `Connection: close` honoré,
  `Content-Length` obligatoire pour un corps.
- **Requêtes** : `GET` et `POST`. Toute autre méthode renvoie `405`.
- **Corps** : objet JSON **plat** *ou* formulaire `a=1&b=2`, au choix. Les
  valeurs imbriquées sont refusées avec un message explicite.
- **Réponses** : `application/json; charset=utf-8`, objets compacts. En cas
  d'erreur : `{"ok":false,"error":"…"}`.
- **Codes** : `200` OK · `202` accepté (arrêt) · `400` requête illisible ou
  corps malformé · `401` jeton manquant/invalide · `404` route ou ventilateur
  inconnu · `405` méthode incorrecte pour cette route · `413` corps trop gros ·
  `422` valeur hors bornes · `500` erreur interne. Toutes les erreurs ont la
  même forme `{"ok":false,"error":"…"}` (sauf `413`, émis par hyper avant le
  handler).

## 4. Routes de lecture

| Méthode | Route | Contenu |
|---|---|---|
| `GET` | `/` | aide : liste des routes, version, jeton requis |
| `GET` | `/healthz` | `{"ok":true,"uptime_s":…,"fans":N}` — anonyme |
| `GET` | `/status` | vue complète : service, échantillonneur, `fan[]` |
| `GET` | `/fans` | `{"count":N,"fans":[…]}` |
| `GET` | `/fans/{id}` | un ventilateur (`0`, nom `cpu`, ou `thinkpad:pwm1`) |
| `GET` | `/sensors` | une entrée par capteur, avec sa valeur courante |
| `GET` | `/config` | configuration **effective** (générale, backend, ventilateurs, courbes) |
| `GET` | `/curves` | toutes les courbes (intégrées + fichier) |
| `GET` | `/curves/{nom}` | points d'une courbe (`pwm`, `up_c`, `down_c`) |
| `GET` | `/plan` | groupes de threads et politiques résolues |
| `GET` | `/logs?limit=&level=` | dernières lignes de journal (les plus récentes d'abord) |

### `/status`

```json
{"ok":true,"service":"ventilator-manager","version":"0.1.0","pid":4711,
 "uptime_ms":912340,"uptime_s":912,"dry_run":false,"simulate":false,
 "fans":1,"groups":1,"sensors":14,"poll_interval_ms":750,"log_lines":37,
 "cpu_load":0.18,
 "sampler":{"alive":true,"heartbeat_age_ms":12,"errors":0,"seq":1216,
            "sample_age_ms":40,"stale":false},
 "fan":[{"index":0,"name":"cpu","device":"thinkpad:tpacpi","curve":"balanced",
         "mode":"manual","pwm":146,"level":4,"rpm":3120,"temp_c":52.3,
         "temp_raw_c":54.1,"reason":"montée","writes":842,"errors":0,"cycles":1216,
         "restarts":0,"alive":true,"degraded":false,"min_pwm":0,"max_pwm":255,
         "sensors":[0,3],"manual":{"active":false,"pwm":null,"remaining_ms":null}}]}
```

`temp_c` est la température **effective** (après offset et lissage) utilisée pour
choisir le palier ; `temp_raw_c` est la mesure fusionnée brute. `reason` vient de
la même énumération que les logs (`stable`, `montée`, `descente`, `urgence`,
`panique`, `démarrage`, `tachy-muet`, `borné`, `anticipation`, `manuel`).

### `/logs`

| Paramètre | Défaut | Effet |
|---|---|---|
| `limit` | `100` | nombre de lignes (1…1000) |
| `level` | `info` | niveau minimal : `error`, `warn`, `info`, `debug`, `trace` |

```json
{"count":2,"capacity":2000,"lines":[
  {"ts":"2026-12-27T10:31:07.412Z","level":"warn","target":"supervisor::session",
   "msg":"actionneur 0 terminé prématurément (tentative 1/5)","uptime_ms":912340},
  {"ts":"2026-12-27T10:31:05.001Z","level":"info","target":"api::server",
   "msg":"API interne : http://127.0.0.1:7654 …","uptime_ms":910000}]}
```

Le tampon (2000 lignes) reflète le niveau **actif** du journal : servez-vous de
`RUST_LOG=debug` si vous voulez du détail dans `/logs`.

## 5. Commandes

### `POST /mode` — consigne manuelle temporaire

| Champ | Type | Défaut | Sens |
|---|---|---|---|
| `fan` | `all`, indice, nom ou id | `all` | ventilateurs visés |
| `mode` | `manual` ou `auto` | `manual` | consigne imposée, ou retour à la courbe |
| `pwm` | 0…255 | — | consigne PWM directe |
| `level` | 0…7 | — | cran ThinkPad (converti en PWM) |
| `ttl_s` | secondes | `30` | validité ; `0` = jusqu'à annulation ; max `3600` |

```bash
curl -s -X POST localhost:7654/mode -d '{"mode":"manual","pwm":160,"ttl_s":60}'
curl -s -X POST localhost:7654/mode -d 'mode=manual&level=7&ttl_s=0'   # plein régime
curl -s -X POST localhost:7654/mode -d '{"mode":"auto","fan":"cpu"}'  # rend la main
```

Sémantique :

- la consigne **remplace la sortie de la courbe** (c'est le but : forcer un
  régime), mais **pas** le seuil de panique : au-delà de `panic_c`, la régulation
  de sécurité reprend la main et l'écrit dans le journal ;
- la courbe continuant d'être évaluée (lissage, hystérésis, temps de résidence),
  l'expiration de la consigne n'entraîne pas de saut : le régime suivant est déjà
  calculé ;
- une consigne `ttl_s` expirée est purgée automatiquement (au plus tard au cycle
  suivant) et la courbe redevient maître ;
- `mode=auto` (ou `/restore`) efface immédiatement la consigne ;
- l'arrêt du démon efface tout : `Restorer` rend les ventilateurs au BIOS/EC.

### `POST /dry-run` — basculer la simulation d'écriture

```bash
curl -s -X POST localhost:7654/dry-run -d '{"enabled":true}'
# {"ok":true,"dry_run":true}
```

Pratique pour tester une courbe sur une machine en production : les consignes
sont calculées et journalisées, mais rien n'est écrit dans `/sys` ni `/proc`.

Ce basculement arrête les **consignes** ; le watchdog matériel, lui, a été armé
au démarrage (quand le démon n'a pas été lancé avec `--dry-run`) et reste armé
jusqu'à l'arrêt — `POST /stop` le désarme et rend la main au BIOS.

### `POST /restore` — rendre la main au BIOS/EC

```bash
curl -s -X POST localhost:7654/restore
# {"ok":true,"fans":[{"device":"thinkpad:tpacpi","ok":true,"error":null}]}
```

Ouvre chaque backend, appelle `set_auto()`, lève toutes les consignes manuelles.
`ok` vaut `false` si un ventilateur a refusé.

### `POST /stop` — arrêt propre

```bash
curl -s -X POST localhost:7654/stop      # 202 {"ok":true,"stopping":true}
```

Équivalent de `SIGTERM` : arrêt des threads, remise au BIOS, désarmement du
watchdog — c'est le chemin de sortie normal du démon.

## 6. Exemples prêts à copier

**Barre de statut (15 s)** :

```bash
curl -s localhost:7654/status \
  | jq -r '"🌡 \(.fan[0].temp_c)°C  🌀 \(.fan[0].rpm) tr/min  PWM \(.fan[0].pwm)"'
```

**Alerte si les capteurs sont figés** :

```bash
curl -s localhost:7654/status | jq -e '.sampler.stale == false' >/dev/null \
  || echo "capteurs figés depuis \(.sampler.sample_age_ms) ms"
```

**Python (bibliothèque standard uniquement)** :

```python
import json, urllib.request

def api(path, payload=None, token=None):
    data = json.dumps(payload).encode() if payload is not None else None
    request = urllib.request.Request(f"http://127.0.0.1:7654{path}", data=data,
                                     method="POST" if data else "GET")
    if token:
        request.add_header("X-Api-Token", token)
    with urllib.request.urlopen(request, timeout=5) as response:
        return json.load(response)

etat = api("/status")
if etat["fan"][0]["temp_c"] > 75:
    api("/mode", {"mode": "manual", "pwm": 220, "ttl_s": 120})
print(api("/logs", None)["lines"][0]["msg"])
```

**Booster pendant une compilation, puis rendre la main** :

```bash
curl -s -X POST localhost:7654/mode -d '{"mode":"manual","level":6,"ttl_s":600}'
# … 10 minutes plus tard, plus rien à faire : la consigne expire seule
```

## 7. Journal

L'API et les logs partagent la même sortie structurée. `--log-format json`
produit une ligne = un objet :

```json
{"ts":"2026-12-27T10:31:07.412Z","level":"info","target":"api::write",
 "msg":"API : consigne manuelle PWM 160 sur 1 ventilateur(s) [0] (ttl 60 s)",
 "uptime_ms":912340}
```

| Champ | Sens |
|---|---|
| `ts` | horodatage ISO-8601 UTC, à la milliseconde |
| `level` | `error`, `warn`, `info`, `debug`, `trace` |
| `target` | module émetteur, sans le préfixe de crate |
| `msg` | message déjà formaté |
| `uptime_ms` | millisecondes depuis le démarrage (corrélation avec `/status`) |

En `text` (défaut) : `10:31:07.412 INFO  api::write: API : …`. Le niveau reste
piloté par `-q`, `-v`/`-vv` et `RUST_LOG`.

## 8. Limites assumées

- HTTP en clair, sans TLS : c'est une API **locale**, pas un service réseau ; pour
  un accès distant, passez par un tunnel SSH ou un reverse-proxy.
- Pas de délai d'expiration sur la **lecture** des en-têtes (hyper ne l'expose
  pas via `axum::serve`) : une connexion qui n'envoie jamais la fin de ses
  en-têtes occupe un slot jusqu'à ce que le client abandonne. Mitigé par
  l'écoute locale et la borne de 32 requêtes en vol ; voir
  `docs/threat-model.md` (T8).
- Pas de streaming ni d'`EventSource` : pour suivre en continu, pollez `/status`
  (750 ms est déjà la période de la régulation).
- Une connexion **demi-fermée** (`shutdown(SHUT_WR)`) juste après la requête ne
  reçoit pas de réponse : hyper a `http1_half_close` à `false` par défaut et
  referme la connexion dès qu'il lit un EOF. Envoyez `Connection: close` et
  laissez le serveur fermer — c'est ce que font `curl`, les bibliothèques HTTP et
  les sondes `systemd`.
- Pas de modification de la configuration à chaud (`/config` est en lecture
  seule) : changez le TOML puis redémarrez le service ; ça évite de reconstruire
  les politiques sous les threads.

## 9. Depuis Rust : la bibliothèque

Le crate expose `ventilator_manager` (en plus du binaire) : on peut démarrer
l'API depuis un autre programme Rust, sans réimplémenter le routage.

```rust
use std::sync::Arc;
use ventilator_manager::api::{serve, ApiState};

fn demarrer(state: ApiState) -> anyhow::Result<()> {
    let handle = serve(Arc::new(state), "127.0.0.1:7654".parse()?)?;
    println!("API sur http://{}", handle.addr); // port réellement attribué
    handle.join();
    Ok(())
}
```

C'est ce mécanisme qu'utilisent les tests de bout en bout
(`tests/api_e2e.rs`) : écoute sur le port `0`, requêtes HTTP réelles, aucun
privilège. Voir [`testing.md`](testing.md) pour la carte des tests et
[`threat-model.md`](threat-model.md) pour les menaces couvertes.
