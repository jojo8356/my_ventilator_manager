# Optimiser les ventilateurs intelligemment — état de l'art et règles appliquées

Ce document répond à trois questions :

1. que peut-on réellement piloter sur cette machine (et qu'est-ce qui est
   dangereux ou inutile) ?
2. quelles règles de régulation sont défendables, et pourquoi ?
3. comment ces règles se traduisent-elles dans la configuration du programme ?

L'objectif n'est pas « faire tourner le ventilateur plus vite » mais **obtenir la
température la plus basse possible au niveau sonore le plus faible possible**, sans
jamais compromettre la sécurité matérielle.

---

## 1. Le principe de base : ne pas se battre contre le firmware

Sur un ThinkPad, le ventilateur n'est pas un ventilateur de PC de bureau. C'est un
actionneur d'**Embedded Controller** :

* il n'accepte que **8 crans** (`level 0`…`level 7`) ; [1]
* l'EC applique lui-même une courbe interne en mode `auto` ; [1]
* il **met plusieurs secondes** à réagir à un changement, et jusqu'à deux minutes
  pour passer en `full-speed` ; [1]
* les crans adjacents donnent souvent **le même régime** : la résolution utile est
  de 4 à 6 vitesses, pas 8 ; [1]
* le mode manuel est **désactivé par défaut** au niveau du noyau
  (`fan_control=0`) pour des raisons de sécurité. [1][2]

Conséquence : une « courbe PWM fine à 16 points » n'a aucun sens ici. La bonne
approche est une courbe à **6–8 paliers alignés sur les crans réels**, avec de
l'hystérésis et un temps de résidence — c'est exactement ce que fait `thinkfan`
avec ses triplets `(niveau, seuil_bas, seuil_haut)`, [3][4] et ce que ce projet
généralise.

Sur un portable, l'EC est aussi le **garde-fou** : même si le logiciel se trompe,
l'EC a ses propres limites de survie. Mais il ne faut pas compter dessus : la
température de throttling (100 °C pour le i7-6600U, Tjmax) [5] est atteinte bien
après le point où le confort et les performances se dégradent (~85–90 °C).

---

## 2. Ce que l'on peut espérer gagner (et ce que l'on ne peut pas)

| Gain | Mécanisme | Ordre de grandeur |
|---|---|---|
| Silence au repos / en bureautique | supprimer les montées inutiles autour de la température d'inactivité | le plus gros gain (un cran de moins = plusieurs dB perçus) |
| Stabilité acoustique | hystérésis + lissage + temps de résidence | supprime le « yo-yo » audible toutes les 3 s |
| Réactivité sous charge | anticipation (pente) + seuils placés sous la zone de throttling | évite les pics à 95 °C |
| Durée de vie du ventilateur | éviter les arrêts/démarrages répétés, limiter les à-coups | moins d'usure du roulement |
| Température soutenue | **pas** la courbe seule : pâte thermique, poussière, limites de puissance | physique, pas logiciel |

Ce que la courbe **ne fait pas** : réduire la chaleur produite. Sur un 15 W dont le
Turbo autorise ~19 W en pointe (puis retombe à 15 W après une trentaine de
secondes), [6] une courbe plus agressive ne fait que déplacer le point d'équilibre
de quelques degrés, au prix du bruit. Si les températures restent mauvaises
ventilateur à 100 %, le problème est matériel : poussière dans le radiateur, pâte
thermique sèche, ou puissance excessive.

---

## 3. Interfaces disponibles

| Interface | Chemin | Granularité | Watchdog | Remarques |
|---|---|---|---|---|
| `thinkpad_acpi` procfs | `/proc/acpi/ibm/fan` | 8 crans + `auto` + `full-speed` | oui (`watchdog 1..120`) | nécessite `fan_control=1` ; le plus fidèle au firmware [1] |
| hwmon `thinkpad` | `…/pwm1`, `pwm1_enable`, `fan1_input` | 0..255 (projeté sur 8 crans) | oui (`fan_watchdog`) | `pwm1_enable` : 0 = full-speed, 1 = manuel, 2 = auto [1] |
| hwmon générique | `…/pwmN`, `pwmN_enable` | 0..255 continu | non (sauf pilote) | utilisé par `fancontrol` ; sur portable, souvent inopérant [2] |
| `thermal_zone` | `/sys/class/thermal/thermal_zone*/temp` | lecture seule | — | utile en secours si `thinkpad_acpi` ne remonte aucun capteur |

Deux pièges classiques, que le programme évite par construction :

* **numérotation `hwmonN` instable** : l'ordre de chargement des modules varie
  d'un démarrage à l'autre ; une configuration qui pointe sur `hwmon2/temp1_input`
  casse au prochain boot. [2] On identifie donc les capteurs par
  `nom_du_pilote:tempN` (`coretemp:temp1`, `thinkpad:temp1`), jamais par index.
* **`pwm1 = 255` ≠ plein régime non régulé** : le mode *disengaged* s'obtient par
  `pwm1_enable = 0` (ou `level full-speed`), pas par la valeur 255. [1]

---

## 4. Les 16 règles appliquées, et pourquoi

Chaque règle est implémentée et réglable ; la colonne « réglage » donne la clé de
configuration correspondante.

| # | Règle | Justification | Réglage |
|---|---|---|---|
| 1 | Fusionner les capteurs par **maximum**, pas par moyenne | on refroidit pour le composant le plus chaud ; une moyenne masque un point chaud | `fan.sensors` |
| 2 | Rejeter les valeurs aberrantes (< −10 °C, > 150 °C, NaN) | un capteur non initialisé à 0 °C couperait la ventilation | interne (`controller::fuse`) |
| 3 | Lisser la température (constante de temps ~4 s) | la température du die fait des bonds de 10 °C en une seconde ; sans lissage le ventilateur « chasse » chaque pic [7][8] | `smoothing_s` |
| 4 | Anticiper la montée (pente × 3 s, bornée à 6 °C) | compense la latence de l'EC (plusieurs secondes) et l'inertie du radiateur [1][7] | `anticipation_s` |
| 5 | Hystérésis asymétrique : monter à `up`, descendre à `down` (3–5 °C plus bas) | supprime le battement autour d'un seuil | `curves.*.levels` |
| 6 | Temps de résidence minimal avant de redescendre (≥ 6 s) | empêche un yo-yo rapide pendant une charge oscillante | `min_dwell_ms` |
| 7 | Pente de montée bornée (1 cran/cycle max en usage normal) | évite le « woosh » brutal et respecte la rampe de l'EC | `max_step_up` |
| 8 | Pente de descente plus lente que la montée (≈ 1 cran/cycle) | redescendre vite est audible et inutile : la chaleur met du temps à évacuer | `max_step_down` |
| 9 | Ne pas arrêter le ventilateur au-dessus de ~46–50 °C | un démarrage/arrêt répété s'entend et use le roulement ; les crans bas sont silencieux | `curves.*` (1er palier) + `min_pwm` |
| 10 | Ne jamais demander une consigne sous le seuil de décrochage | sous ~20–30 % un ventilateur peut ne pas démarrer ou grogner ; prévoir un « coup de fouet » | `min_pwm`, `kick_pwm`, `kick_ms` |
| 11 | Paliers plats autour de la température d'inactivité | si le repos se situe pile sur une pente forte, le ventilateur oscille [7][8] | courbes fournies |
| 12 | Sommet de courbe **avant** la zone de throttling (100 °C sur ce CPU) : plein régime à 86–90 °C, urgence à 92 °C, panique à 97 °C | agir avant la limite, pas à la limite [5] | `emergency_c`, `panic_c` |
| 13 | Période d'échantillonnage 0,5–1 s | plus court ne sert à rien (inertie de l'EC), plus long rend la régulation molle | `poll_interval_ms` |
| 14 | Écrire la consigne seulement quand elle change, mais la réécrire périodiquement | évite d'inonder l'EC, tout en nourrissant le watchdog noyau (sinon il reprend la main) [1] | `refresh_ms` |
| 15 | Armer le watchdog matériel et rendre la main au BIOS à l'arrêt | si le processus est tué, l'EC reprend un niveau sûr en ≤ 120 s [1] | `arm_watchdog_s`, `restore_on_exit` |
| 16 | Vérifier par un test de charge long, un changement à la fois | une courbe est une hypothèse tant qu'elle n'a pas été mise à l'épreuve [8] | protocole §7 |

Règles secondaires retenues par la pratique (convergentes chez plusieurs auteurs,
sources secondaires) : pente douce entre 60 et 85 °C plutôt qu'un « coude »
vertical, minimum audible autour d'un socle stable (20–25 %), réponse lente en
bas de courbe et ferme en haut. [7][8][9]

---

## 5. Pourquoi un module de contrôle *séparé des entrées/sorties*

Trois raisons, toutes vérifiables dans le code :

* **testabilité** : `curve` et `controller` ne font aucune E/S. Les 20+ tests
  unitaires couvrent l'hystérésis, les pentes, la fusion des capteurs, les
  garde-fous, sans toucher au matériel ;
* **reproductibilité** : le même `evaluate()` produit la même consigne pour le
  même couple (température, temps). On peut rejouer un scénario ;
* **sécurité** : les garde-fous (`emergency_c`, `panic_c`, `rpm_guard`) sont des
  branches explicites, pas des effets de bord d'un `write()`.

---

## 6. Courbes fournies (et leur logique)

Un T560/i7-6600U au repos se situe typiquement entre 45 et 55 °C selon la charge
d'arrière-plan ; sous charge soutenue il se stabilise autour de 75–85 °C
(la limite de puissance fait le reste). D'où trois profils :

**`silent`** — pour la bureautique, le plus silencieux qui reste sûr :

| PWM | cran | on monte à | on descend à |
|---|---|---|---|
| 0 | 0 | — (repos) | 48 °C |
| 36 | 1 | 54 °C | 51 °C |
| 73 | 2 | 60 °C | 57 °C |
| 110 | 3 | 66 °C | 63 °C |
| 146 | 4 | 72 °C | 69 °C |
| 182 | 5 | 78 °C | 75 °C |
| 219 | 6 | 84 °C | 81 °C |
| 255 | 7 | 90 °C | 86 °C |

**`balanced`** (par défaut) — monte dès 50 °C, plafonne à 86 °C :

| PWM | cran | up | down |
|---|---|---|---|
| 0 | 0 | — | 46 °C |
| 40 | 1 | 50 °C | 47 °C |
| 73 | 2 | 56 °C | 53 °C |
| 110 | 3 | 62 °C | 59 °C |
| 146 | 4 | 68 °C | 65 °C |
| 182 | 5 | 74 °C | 71 °C |
| 219 | 6 | 80 °C | 77 °C |
| 255 | 7 | 86 °C | 83 °C |

**`performance`** — ventilateur jamais arrêté, réponse rapide (compilation, VM,
export vidéo) :

| PWM | cran | up | down |
|---|---|---|---|
| 73 | 2 | — | 44 °C |
| 110 | 3 | 48 °C | 45 °C |
| 146 | 4 | 55 °C | 52 °C |
| 182 | 5 | 62 °C | 59 °C |
| 219 | 6 | 70 °C | 66 °C |
| 255 | 7 | 78 °C | 74 °C |

Remarques :

* 36 unités PWM ≈ 1 cran ThinkPad (`255/7`) : les paliers ci-dessus tombent donc
  sur des crans réels, pas entre deux ;
* l'écart `up − down` (3 à 4 °C) est la bande morte qui empêche le battement ;
* le premier palier de `balanced` (40) est **au-dessus** du cran 1 (36) pour
  garantir le démarrage du ventilateur, sous le seuil de décrochage.

Ces courbes sont un point de départ raisonnable, **pas** une vérité mesurée :
`ventilator-manager calibrate` mesure la table réelle, et le protocole §7 valide.

---

### Le cycle limite, mesuré sur un T560

Un profil `silent` peut avoir une bande d'hystérésis **plus étroite que l'inertie
de la machine**. Relevé réel, 600 s, ventilateur `thinkpad:tpacpi`, aucune erreur
d'écriture :

| | valeur |
|---|---|
| changements de consigne | 26 |
| dont changements de **sens** | 15 (un toutes les 40 s) |
| température pendant l'alternance | 50,6 → 56,0 °C en ~10 s |
| temps passé à 0 tr/min | 59 s |

Le mécanisme est arithmétique : à 50 °C, `silent` demande PWM 0 ; le ventilateur
s'arrête, le châssis emmagasine **+6 °C en dix secondes** ; 54 °C franchit le
seuil de montée du cran 1 ; le ventilateur repart, la température retombe sous
51 °C — et la boucle recommence. **L'effet d'une commande dépasse la bande qui
décide de cette commande** : aucun réglage de seuil ne peut stabiliser cela tant
que la bande reste plus étroite que la réponse.

Rejouer `tracker` et `advance` sur un modèle thermique calé sur ce même relevé
reproduit le journal (16 bascules simulées contre 15 observées) et permet de
comparer les réglages. Le résultat est net, et il contredit l'intuition :

| bande de la courbe | charge constante | charge qui dérive | T moyenne |
|---|---:|---:|---:|
| **3 °C** (toutes les courbes livrées) | **25 bascules** | 12,1 | 58,1 °C |
| 5 °C | 7,4 | 4,8 | 56,7 °C |
| **7 °C** | **0** | 2,2 | **55,8 °C** |
| 9 °C | 0 | 2,0 | 56,8 °C |

**C'est la largeur de bande qui décide, pas la temporisation.** Avec une bande de
3 °C, passer `min_dwell_ms` de 6 à 25 s ne change presque rien (25,1 → 24,8
bascules) : le cycle de yo-yo dure déjà plus que la temporisation. Avec 7 °C, le
régime s'arrête complètement à charge constante — et la température moyenne
**baisse** de 2,3 °C, parce qu'un ventilateur qui oscille refroidit moins bien
qu'un ventilateur qui reste à un cran.

Deux autres enseignements. **Ne jamais arrêter le ventilateur refroidit** : chaque
arrêt laisse le châssis emmagasiner de la chaleur. Et l'anticipation (3 s de
pente) travaille sur un capteur bruité à ±1,5 °C, où elle fabrique des bascules
qui n'existent pas (25 → 20 bascules à bande égale) : utile sur un pic franc,
néfaste sur du bruit.

### Réglages recommandés

Une seule règle : **la bande doit dépasser d'au moins 2 °C l'écart entre deux
crans** (6 °C sur un ThinkPad, soit 36 PWM), sinon chaque frontière oscille.
Concrètement, `down` se place à `up − 8` :

```toml
[curves.silent]
levels = [
    [0, 0, 48],
    [36, 54, 46],
    [73, 60, 52],
    [110, 66, 58],
    [146, 72, 64],
    [182, 78, 70],
    [219, 84, 76],
    [255, 90, 82],
]
```

La règle vaut pour n'importe quelle courbe, pas seulement `silent` — c'est même
la courbe par défaut du dépôt (`balanced`) qui est la plus exposée, parce qu'elle
démarre plus bas et demande donc deux crans de plus à température égale :

```toml
[curves.balanced]
levels = [
    [0, 0, 46],
    [40, 50, 42],
    [73, 56, 48],
    [110, 62, 54],
    [146, 68, 60],
    [182, 74, 66],
    [219, 80, 72],
    [255, 86, 78],
]
```

À température égale, `balanced` et `silent` ne demandent pas le même régime : à
58 °C, `balanced` tient le cran 2 (PWM 73, ~3 400 tr/min) alors que `silent`
demande le cran 1 (PWM 36, ~2 900 tr/min) jusqu'à 60 °C. Le profil par défaut
d'un service est donc un choix acoustique, pas un détail — et c'est la
configuration qui le porte, pas l'unité systemd.

Et, sur une machine qui ne tient pas le repos à l'arrêt (repos au-dessus de
45 °C), un plancher pour ne pas repasser par 0 tr/min :

```toml
[[fans]]
min_pwm = 36        # le cran 1 en permanence : ronronnement stable plutôt que 0 ↔ 2 500 tr/min
anticipation_s = 0  # ou 1.0 si les pics de charge sont francs
```

### Auto-réglage : mesurer l'amplitude au lieu de la deviner

Tout le réglage ci-dessus se déduit d'une seule grandeur : **de combien la
température voyage pendant l'oscillation**. Le programme la mesure — mais
seulement quand l'oscillation est *confirmée*, c'est-à-dire quand il a compté
cinq changements de sens en deux minutes au même endroit de la courbe.

Ce n'est pas une précaution de principe. Une première version mesurait l'écart
entre deux changements de sens sans exiger cette confirmation, et un relevé réel
de dix minutes sur le T560 lui a donné tort : une compilation a fait monter la
machine de 46 à 67 °C puis redescendre — un seul changement de sens, 8,5 °C
parcourus — et le programme a proposé `down = 49 °C` au lieu de 57. Élargir une
bande de 11 °C sur les traces d'une compilation est exactement ce qu'un réglage
ne doit pas faire.

En fin d'exécution, chaque frontière qui a réellement oscillé est proposée :

```
INFO supervisor::telemetry: « cpu » : cran 0 <> 36 oscillant sur 10,0 °C
(1 constat(s)) — `down` proposé 42 °C (actuel 51 °C, montée à 54 °C)
```

La bande n'est **jamais rétrécie** : élargir retarde une descente, donc
refroidit ; l'inverse n'est pas vrai. Et rien n'est appliqué automatiquement :
le programme mesure et propose, la configuration reste sous la main de
l'utilisateur — un réglage écrit tout seul dans un fichier que personne ne
relit est un réglage qu'on ne comprend plus.

**Pourquoi pas d'apprentissage automatique ?** La littérature récente le fait :
bandes mortes optimales calculées par programmation linéaire en nombres entiers,
puis modèle prédictif entraîné à les imiter (voir §10). Cela suppose un modèle
physique du bâtiment et des mois de relevés météo. Sur un portable, la charge
varie au gré de l'utilisateur, et un modèle appris sur une semaine conclurait à
des bandes qui n'ont plus de sens le mois suivant. La mesure directe, elle, se
refait à chaque exécution — et tient en 140 lignes testables sans matériel.

Le programme détecte ce régime tout seul et le dit, au plus une fois toutes les
dix minutes :

```
WARN supervisor::actuator_loop: « cpu » : 5 changements de sens en 120 s entre PWM 36
et 73, de 53 à 63 °C — la bande de la courbe est plus étroite que l'inertie
thermique : élargir `down` des crans concernés (bande >= 7 °C) ou augmenter `min_dwell_ms`
```

## 7. Protocole de validation (20 minutes, un changement à la fois)

```bash
# 1. relever l'état de référence (BIOS seul, aucune écriture)
sudo ventilator-manager restore
sudo ventilator-manager monitor -n 60 > /tmp/ref-idle.txt &
stress-ng --cpu 4 --timeout 5m &
sleep 300; pkill stress-ng

# 2. appliquer la courbe et mesurer
sudo ventilator-manager run --profile balanced --duration 3600 &
sudo ventilator-manager monitor -n 400 --no-clear > /tmp/essai.txt
```

À comparer entre les deux relevés :

| Indicateur | Objectif |
|---|---|
| température maximale sous charge | ≤ 85 °C, jamais proche de 100 °C |
| nombre de changements de cran par minute à l'inactivité | 0 (sinon : réduire la pente ou décaler les seuils) |
| temps pour revenir au silence après la charge | < 60 s (sinon la descente est trop rapide et se re-déclenche) |
| absence d'oscillation pendant la charge | un palier doit tenir plusieurs minutes |

Si le ventilateur « pulse » au repos : baisser `max_step_up` à 36, augmenter
`min_dwell_ms` à 10 000, et surtout **décaler les seuils** de sorte que la
température de repos tombe au milieu d'un palier, pas sur un seuil.

---

## 8. Ce qu'il ne faut pas faire

| Pratique | Risque |
|---|---|
| `echo 0 > pwm1_enable` ou `level full-speed` en permanence | le mode *disengaged* peut dépasser les limites normales du ventilateur [1] |
| `level 0` (arrêt) avec surveillance approximative | surchauffe silencieuse ; le noyau a justement désactivé le contrôle manuel par défaut [1] |
| Écrire en boucle dans `pwm1` | charge inutile de l'EC, usure, journal saturé |
| Désarmer le watchdog en mode manuel | plus aucun filet de sécurité si le processus meurt [1] |
| Courbe descendante ou non monotone | le ventilateur accélère puis ralentit sans raison |
| Modifier plusieurs paramètres à la fois | impossible d'attribuer un effet (et de revenir en arrière) |
| Configurer `hwmon0/temp1_input` en dur | casse au prochain démarrage (numérotation instable) [2] |

---

## 9. Ce que fait le programme, en une phrase par mécanisme

* **échantillonneur unique** : tous les ventilateurs voient le même instant de
  mesure → pas de dérive ;
* **fusion par maximum** des capteurs choisis, valeurs aberrantes ignorées ;
* **lissage exponentiel + anticipation de pente** pour absorber les pics et
  compenser la latence de l'EC ;
* **automate de courbe** à hystérésis, temps de résidence et pente bornée ;
* **garde-fous** d'urgence et de panique qui écrasent la courbe ;
* **garde tachymétrique** : si le régime reste à 0 alors que la consigne est
  haute, on monte d'un cran (ventilateur bloqué, poussière, roulement) ;
* **watchdog matériel** + remise en `auto` à l'arrêt, y compris via `Drop`
  (donc sur erreur, sur `Ctrl-C` et sur `SIGTERM`) ;
* **supervision des threads** : redémarrage avec backoff, quarantaine après N
  échecs, et reprise du contrôle si le firmware reprend la main (veille/reprise).

---

## 10. Sources

1. **[noyau]** *ThinkPad ACPI Extras Driver* (Documentation/admin-guide/laptops/
   thinkpad-acpi.rst) — crans 0–7, `auto`, `full-speed`/`disengaged`, latence de
   l'EC (secondes, jusqu'à 2 min), `fan_watchdog` 1–120 s, `pwm1`/`pwm1_enable`
   (`0` offline, `1` manuel, `2` auto), `fan1_input`/`fan2_input`, `fan_control=1`
   obligatoire.
   <https://www.kernel.org/doc/html/latest/admin-guide/laptops/thinkpad-acpi.html>
2. **[ArchWiki]** *Fan speed control* — `fancontrol`/`pwmconfig`, nécessité de
   `fan_control=1`, table des crans ThinkPad, instabilité des chemins `hwmonN`,
   alternatives (`thinkfan`), rechargement du module.
   <https://wiki.archlinux.org/title/Fan_speed_control>
3. **[man]** `thinkfan.conf(5)` — sémantique des triplets `(niveau, borne_basse,
   borne_haute)`, mode simple vs complexe, `tp_fan` vs `pwm_fan`, un seul
   ventilateur par instance.
   <https://manpath.be/f32/5/thinkfan.conf>
4. **[exemple concret]** *Adjusting ThinkPad cooling with thinkfan* — configuration
   réelle avec chevauchement des paliers pour éviter l'hystérésis, interface tpacpi
   vs hwmon.
   <https://kudashevs.com/posts/2026/07/thinkfan>
5. **[auto-réglage]** Eurotherm *2416 TUNING* — « one-shot tune » et « adaptive
   tune » (recalcul automatique quand une réponse oscillante est reconnue), avec
   la mise en garde : à ne pas employer là où des perturbations externes
   tromperaient l'algorithme.
   <https://eurothermonline.com/blog/eurotherm-2416-tuning/>
6. **[théorie]** Åström & Hägglund, *Automatic tuning of simple regulators with
   specifications on phase and amplitude margins* (1984) ; Hang, Wang, *Relay
   feedback auto-tuning of process controllers — a tutorial review*, Journal of
   Process Control 12 (2002) — identification par oscillation entretenue.
   <https://www.sciencedirect.com/science/article/abs/pii/0009250995003711>
7. **[bande morte apprise]** *Supervised learning-driven dead band control of
   occupant thermostats* (2025) — bandes optimales par MILP, puis apprentissage
   supervisé pour les imiter en temps réel.
   <https://www.sciencedirect.com/science/article/abs/pii/S2352467725004928>
5. **[Intel]** ARK, *Intel Core i7-6600U* — Tjmax 100 °C, TDP 15 W / cTDP 25 W.
   <https://www.intel.com/content/www/us/en/products/sku/88192/intel-core-i76600u-processor-4m-cache-up-to-3-40-ghz/specifications.html>
6. **[Notebookcheck]** *ThinkPad T560 review* — Turbo ≈19 W en pointe puis
   limitation à 15 W, composants de fournisseurs variables.
   <https://www.notebookcheck.net/Lenovo-ThinkPad-T560-Core-i7-940MX-3K-Notebook-Review.167770.0.html>
7. **[pratique, secondaire]** Guides de courbes de ventilation convergent sur :
   lissage 5–10 s, hystérésis 2–4 °C, socle minimum 20–25 %, éviter les coudes
   verticaux près de la température d'inactivité, test de charge long.
   <https://pccaselab.com/pc-fan-curves> · <https://infotechtudo.com/setting-fan-curves-that-keep-the-pc-quiet-and-cool/>
8. **[implémentation de référence, secondaire]** `fw-fan-smooth` — lissage +
   hystérésis + pentes bornées (3 %/s montée, 1 %/s descente) + retour à
   `pwm1_enable=2` en cas d'échec : mêmes choix que ce projet, sur un autre
   portable.
   <https://github.com/katulevskiy/fw-fan-smooth>
9. **[outil]** `tpfancontrol-rs` — exemple d'usage de l'interface sysfs
   `thinkpad` (découverte du hwmon par `name`, nécessité de `fan_control=1`).
   <https://github.com/Arnavion/tpfancontrol-rs>
