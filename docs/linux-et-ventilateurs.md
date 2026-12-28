# Qui gère le ventilateur, au juste ?

Question courte, réponse courte : **sur un ThinkPad, Linux ne gère pas le
ventilateur par défaut — l'EC (Embedded Controller) le fait**, avec sa propre
courbe, et le noyau se contente de l'observer. Tout ce que Linux peut réguler sur
cette machine, c'est la **puissance** du processeur (et du Wi-Fi), jamais l'air. Le pilotage manuel existe, mais il
est désactivé à la compilation du module pour une raison simple : rien ne garantit
que l'espace utilisateur continuera de répondre.

| Couche | Qui décide | Par défaut |
|---|---|---|
| Firmware / EC | la courbe interne de Lenovo | **actif** : c'est lui qui tourne |
| `thinkpad_acpi` | expose crans 0–7, `auto`, `pwm1` | lecture seule ; écriture si `fan_control=1` |
| Framework thermique du noyau | zones thermiques, *cooling devices*, gouverneurs | inopérant sur ce type de machine |
| `thermald` | politique Intel (DPTF/RAPL) | **tourne**, mais n'agit que sur le CPU et le Wi-Fi |
| Programme utilisateur (`thinkfan`, ce dépôt) | la courbe qu'on écrit | rien, tant qu'on n'en installe pas |

## Ce que « par défaut » veut dire concrètement

1. **L'EC décide seul.** Le noyau expose son état, pas ses raisons : `level auto`
   dans `/proc/acpi/ibm/fan` signifie « l'EC applique son algorithme interne »,
   dont la documentation du noyau dit seulement qu'il est *« basé sur les
   lectures des capteurs thermiques »* [1]. Aucun seuil n'est publié.
2. **Linux ne peut pas prendre la main par accident.** Le module `thinkpad_acpi`
   refuse les commandes de ventilation tant qu'il n'est pas chargé avec
   `fan_control=1` [1]. Une machine où personne n'a touché à
   `/etc/modprobe.d/` ne peut donc pas se retrouver avec un ventilateur arrêté
   par un programme distrait.
3. **Le framework thermique générique ne s'applique pas.** Les gouverneurs
   (`step_wise`, `power_allocator`) agissent sur les *cooling devices* des zones
   thermiques. Quand la machine en expose un pour le ventilateur (ACPI `PNP0C0B`,
   ou un `hwmon` type `nct6775` sur une carte mère de bureau), Linux sait le
   réguler. Sur un ThinkPad, le ventilateur est derrière l'EC : les *cooling
   devices* disponibles sont ceux du CPU (`Processor`, `intel_powerclamp`) et,
   sur cette machine, du Wi-Fi (`iwlwifi`), donc la seule action possible est de
   **brider**, jamais d'accélérer le ventilateur.
4. **`thermald` tourne, et ne touche pas au ventilateur.** Sur la machine de
   référence il est actif depuis le démarrage (`--adaptive`), mais ses leviers
   sont les mêmes *cooling devices* : il baisse la fréquence des cœurs, injecte
   des états d'inactivité (`intel_powerclamp`) ou bride la carte Wi-Fi. Il agit
   donc **en amont**, en réduisant la chaleur produite, et non sur le
   ventilateur. Aucun conflit avec une courbe utilisateur — mais aucun effet
   refroidissant direct non plus. Sur d'autres modèles (X1 Extreme, P1), il
   s'active à tort et bride sans refroidir [2] : à vérifier avec
   `journalctl -u thermald -b` si les performances semblent anormalement
   basses.

## Est-ce que l'EC gère « bien » ?

Honnêtement : correctement, pour un cas pire. Il ne cale pas la machine et ne
laisse pas le CPU cuire — c'est son travail, et il le fait sans surveillance. Ses
limites sont mesurables, et c'est précisément la raison d'être de ce dépôt :

| Limite | Effet observable |
|---|---|
| 8 crans, dont certains donnent le même régime | ~4 à 6 vitesses réelles : la granularité est grossière [1] |
| réaction en plusieurs secondes | un pic de charge fait monter la température avant que le cran suivant arrive |
| algorithme inconnu, non publiable | impossible de savoir *pourquoi* il tourne à ce régime-là |
| réglé pour le pire cas | bruyant en bureautique, et lent à redescendre après la charge |
| hystérésis invisible | sur une machine où un cran déplace la température de 7 à 10 °C, une bande trop étroite produit des changements de vitesse audibles |

Autrement dit : l'EC est un bon garde-fou et un piètre régulateur de confort. Ce
dépôt ne le remplace pas — il prend la main avec une courbe explicite, un
watchdog matériel (≤ 120 s) et une remise en `auto` à la sortie, y compris en cas
d'erreur ou de signal.

## Relevé sur la machine de référence (28/12/2026)

Les quatre commandes ci-dessous, exécutées service en marche :

```text
$ head -3 /proc/acpi/ibm/fan
status:         enabled
speed:          3164
level:          2

$ cat /sys/module/thinkpad_acpi/parameters/fan_control
Y

$ for c in /sys/class/thermal/cooling_device*; do echo "$c: $(cat $c/type)"; done
…/cooling_device0: Processor      …/cooling_device3: Processor
…/cooling_device1: Processor      …/cooling_device4: intel_powerclamp
…/cooling_device2: Processor      …/cooling_device5: iwlwifi

$ systemctl status thermald --no-pager
Active: active (running) since … 23min ago
```

Trois lectures. **Aucun `Fan` parmi les *cooling devices*** : les gouverneurs ne
peuvent pas accélérer ce ventilateur, la prédiction est vérifiée. **`level: 2`**
n'est pas l'EC mais ce programme (un `level: auto` signifierait que personne ne
pilote). Et **`thermald` actif** ne contredit pas ce qui précède : il régule la
puissance, pas l'air.

Faut-il le désactiver ? Non, par défaut. C'est la dernière couche de sécurité si
la courbe ou le pilote échouent, et il ne coûte rien quand la machine reste sous
ses seuils. Le désactiver est un choix à faire en connaissance de cause — gagner
quelques pour cent de performance au prix du seul garde-fou qui reste si le
ventilateur ne suit pas.

## Vérifier sur sa propre machine

```bash
# 1. Qui tient la main, et à quel cran ?
cat /proc/acpi/ibm/fan | head -3          # "level: auto" = l'EC décide

# 2. Le pilotage manuel est-il seulement permis ?
cat /sys/module/thinkpad_acpi/parameters/fan_control   # Y ou N

# 3. Le ventilateur est-il exposé comme cooling device ?
for c in /sys/class/thermal/cooling_device*; do echo "$c: $(cat $c/type)"; done
# T560 : Processor ×4, intel_powerclamp, iwlwifi — aucun "Fan"

# 4. Un démon thermique agit-il en parallèle ?
systemctl status thermald --no-pager     # actif ici : il régule la puissance, pas l'air
```

Si `fan_control` vaut `N`, rien ne peut agir sur le ventilateur — ni ce programme,
ni `thinkfan` : voir `docs/installation.md` §2 (option de module + redémarrage).

## Ce que ça change pour la configuration

Puisque l'EC reste le garde-fou et que le programme n'ajoute qu'une courbe, les
réglages se placent là où l'EC est grossier : les **bandes d'hystérésis**, la
**temporisation** et la **courbe** elle-même. `ventilateurs-optimisation.md` §6
donne les valeurs mesurées sur cette machine, §7 le protocole pour les reprendre
sur une autre.

## Sources

1. Documentation du noyau, *ThinkPad ACPI Extras Driver* — `fan_control=1`
   obligatoire, crans 0–7, `auto`, `full-speed`/`disengaged`, `fan_watchdog` de
   1 à 120 s, `pwm1`/`pwm1_enable`/`fan1_input`.
   <https://www.kernel.org/doc/html/latest/admin-guide/laptops/thinkpad-acpi.html>
2. Rapports d'utilisateurs sur `thermald` et les ThinkPad (plate-forme non
   reconnue, bridage sans refroidissement sur X1 Extreme/P1), forum Linux Mint.
   <https://forums.linuxmint.com/viewtopic.php?t=386290>
