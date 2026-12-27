# Sécurité

`ventilator-manager` pilote du matériel : il écrit dans `/sys` et `/proc` et,
pour cela, tourne en **root**. Toute faille dans son entrée (configuration, ligne
de commande, API interne) peut donc avoir des conséquences matérielles. Ce
document décrit le modèle de sécurité attendu, comment le vérifier, et comment
signaler un problème.

Le détail des menaces, des frontières de confiance et des contre-mesures —
avec, pour chacune, le test qui la couvre — se trouve dans
[`docs/threat-model.md`](docs/threat-model.md).

## Versions prises en charge

| version | correctifs de sécurité |
|---|---|
| 0.1.x (branche `main`) | oui |

Le projet est en `0.x` : les correctifs sont publiés sur la branche courante, il
n'y a pas encore de branches de maintenance.

## Signaler une vulnérabilité

**N'ouvrez pas d'issue publique** pour une vulnérabilité exploitable.

1. Utilisez l'onglet *Security → Report a vulnerability* du dépôt GitHub
   (avis privé), ou écrivez au mainteneur indiqué dans `Cargo.toml`.
2. Décrivez : version, configuration, commande ou requête exacte, effet observé,
   et si possible une reproduction minimale (un `--simulate` suffit souvent).
3. Attendez un accusé de réception sous **5 jours ouvrés**. Un correctif ou une
   mesure de contournement est publié sous **30 jours** pour les cas graves.
4. Merci de laisser un délai de 90 jours avant toute divulgation publique.

## Modèle de sécurité, en bref

**Ce que le projet protège**

- le ventilateur lui-même : aucune configuration ne peut dépasser `max_pwm`, et
  les seuils `emergency_c` / `panic_c` reprennent toujours la main sur une
  consigne manuelle venue de l'API ;
- le retour au BIOS/EC : à l'arrêt (y compris sur panic, `kill -9` couvert par le
  watchdog matériel), le firmware reprend la main ;
- le jeton de l'API : comparaison à durée constante, jamais journalisé, jamais
  accepté dans l'URL.

**Ce que le projet *ne* protège pas**

- un attaquant déjà **root** : il peut écrire dans sysfs directement ;
- un utilisateur local non privilégié qui atteint l'API **si** vous écoutez hors
  loopback sans jeton (le démon refuse de démarrer dans ce cas, mais un proxy
  mal configuré devant lui reste de votre responsabilité) ;
- le matériel lui-même face à une configuration volontairement extrême mais
  *valide* (`max_pwm = 255` en permanence, par exemple) : c'est un choix
  d'exploitation, pas une faille.

## Configuration recommandée

```bash
# 1. Jeton dans un fichier 0600, jamais en argument (visible dans `ps`).
sudo install -m 600 -o root -g root /dev/stdin /etc/ventilator-manager/api.token <<<"$(openssl rand -hex 32)"

# 2. Écoute locale uniquement, avec le jeton (défense en profondeur).
sudo ventilator-manager run --listen 127.0.0.1:7654 --api-token-file /etc/ventilator-manager/api.token
```

- Le service fourni (`systemd/ventilator-manager.service`) écoute sur
  `127.0.0.1:7654` et restreint les familles d'adresses à `AF_UNIX`,
  `AF_INET`, `AF_INET6` ; il est en `ProtectSystem=strict`, `NoNewPrivileges=yes`
  et `PrivateTmp=yes`.
- N'exposez **jamais** l'API sur `0.0.0.0` sans jeton ni pare-feu : le démon
  refuse de démarrer sans jeton dans ce cas, et c'est volontaire.
- Le jeton se transmet par `X-Api-Token` ou `Authorization: Bearer …`. Les URL
  finissent dans les journaux : ne mettez pas de secret dedans.

## Garanties vérifiées par les tests

| garantie | test |
|---|---|
| écoute non locale sans jeton → refus au démarrage | `tests/api_e2e.rs::listening_beyond_loopback_without_a_token_is_refused` |
| jeton exigé partout dès qu'il est configuré | `src/api/security_tests.rs::a_configured_token_is_required_even_from_loopback` |
| jeton jamais accepté dans l'URL | `src/api/security_tests.rs::the_token_is_never_accepted_from_the_url` |
| préfixes/suffixes/casse du jeton refusés | `src/api/security_tests.rs::wrong_tokens_are_rejected` |
| comparaison à durée constante | `src/api/auth_tests.rs::constant_time_comparison_is_exact` |
| `/healthz` muet (aucune donnée) | `src/api/security_tests.rs::healthz_is_anonymous_but_says_nothing` |
| traversée de chemin sans effet | `src/api/input_tests.rs::traversal_like_selectors_never_touch_the_filesystem` |
| corps > 16 Kio refusé | `src/api/input_tests.rs::oversized_bodies_are_rejected` |
| imbrication profonde refusée (pas de récursion) | `src/json/security_tests.rs::deep_nesting_is_rejected_without_recursion` |
| injection de journal impossible | `src/logging/tests.rs::messages_cannot_forge_log_lines` |
| consigne manuelle qui expire | `src/supervisor/manual_tests.rs::an_expired_command_is_purged_on_read` |
| réponse 401 en JSON, non cachable | `src/api/security_tests.rs::unauthorised_answers_are_json_and_not_cacheable` |

## Choix techniques liés à la sécurité

- `#![deny(unsafe_code)]` à l'échelle du crate ; deux dérogations explicites et
  documentées (`geteuid`, `signal`).
- Aucune dépendance JSON à l'exécution : l'encodeur/décodeur d'API est écrit à la
  main, ~600 lignes testées. `serde_json` n'est utilisé que par les tests.
- `axum`/`tokio`/`tower` pour la couche HTTP : le parsing de requêtes est celui
  des bibliothèques de référence, pas un analyseur maison.
- Corps limité à 16 Kio, 32 requêtes en vol, `Cache-Control: no-store`,
  `X-Content-Type-Options: nosniff` sur toutes les réponses JSON.
- Le jeton n'est jamais journalisé : aucune ligne de log ne contient sa valeur,
  y compris en `--verbose`.
