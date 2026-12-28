# Qui gère le ventilateur, au juste ?

Question courte, réponse courte : **sur un ThinkPad, Linux ne gère pas le
ventilateur par défaut — l'EC (Embedded Controller) le fait**, avec sa propre
courbe, et le noyau se contente de l'observer. Le pilotage manuel existe, mais il
est désactivé à la compilation du module pour une raison simple : rien ne garantit
que l'espace utilisateur continuera de répondre.

| Couche | Qui décide | Par défaut |
|---|---|---|
| Firmware / EC | la courbe interne de Lenovo | **actif** : c'est lui qui tourne |
| `thinkpad_acpi` | expose crans 0–7, `auto`, `pwm1` | lecture seule ; écriture si `fan_control=1` |
| Framework thermique du noyau | zones thermiques, *cooling devices*, gouverneurs | inopérant sur ce type de machine |
| `thermald` | politique Intel (DPTF/RAPL) | ne gère pas ce ventilateur |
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
   devices* disponibles sont ceux du CPU (`Processor`, `intel_powerclamp`,
   `rapl_controller`), donc la seule action possible est de **brider le
   processeur**, jamais d'accélérer le ventilateur.
4. **`thermald` n'y change rien.** Il existe pour les plates-formes Intel qui
   exposent une politique thermique (DPTF) ; sur ces ThinkPad il refuse même de
   démarrer (« Thermald can't run on this platform ») et, quand il croit le
   contraire, il bride sans refroidir [2].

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

## Vérifier sur sa propre machine

```bash
# 1. Qui tient la main, et à quel cran ?
cat /proc/acpi/ibm/fan | head -3          # "level: auto" = l'EC décide

# 2. Le pilotage manuel est-il seulement permis ?
cat /sys/module/thinkpad_acpi/parameters/fan_control   # Y ou N

# 3. Le ventilateur est-il exposé comme cooling device ?
for c in /sys/class/thermal/cooling_device*; do echo "$c: $(cat $c/type)"; done
# ThinkPad T560 : Processor / intel_powerclamp / rapl_controller — pas de "Fan"

# 4. Un démon thermique prétend-il gérer la machine ?
systemctl status thermald --no-pager     # "can't run on this platform" sur ce modèle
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
2. Rapports d'utilisateurs sur `thermald` et les ThinkPad (refus de plate-forme,
   bridage sans refroidissement), forum Linux Mint.
   <https://forums.linuxmint.com/viewtopic.php?t=386290>
