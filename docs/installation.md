# Installation et exploitation (Debian 13 / ThinkPad T560)

## 1. Prérequis

* Rust ≥ 1.85 (paquet `rustup` ou `cargo` de Debian) — uniquement pour compiler ;
* `lm-sensors` (facultatif, pour `sensors`) ;
* le module noyau `thinkpad_acpi` avec `fan_control=1` ;
* les droits root pour l'exécution (écriture de `/sys/class/hwmon/*/pwm*` et
  `/proc/acpi/ibm/fan`).

## 2. Autoriser le contrôle du ventilateur (une seule fois)

Par défaut, le noyau **refuse** les commandes de ventilation ThinkPad : c'est une
protection, pas un bug. [1]

```bash
echo 'options thinkpad_acpi fan_control=1' | sudo tee /etc/modprobe.d/thinkpad_acpi.conf
sudo modprobe -r thinkpad_acpi 2>/dev/null || echo "module non déchargeable : redémarrage nécessaire"
sudo modprobe thinkpad_acpi
cat /sys/module/thinkpad_acpi/parameters/fan_control   # doit afficher Y
cat /proc/acpi/ibm/fan | head -3
```

Si le déchargement échoue (le module est souvent utilisé par d'autres
sous-systèmes), le paramètre sera pris en compte **au prochain démarrage**.

Deuxième point, souvent oublié : charger `coretemp` pour disposer de la
température **du die** (réactive, contrairement aux sondes de la carte).

```bash
echo -e 'thinkpad_acpi\ncoretemp' | sudo tee /etc/modules-load.d/ventilator-manager.conf
```

## 3. Compilation

```bash
git clone <dépôt> my_ventilator_manager
cd my_ventilator_manager
cargo build --release
sudo install -Dm755 target/release/ventilator-manager /usr/local/bin/ventilator-manager
```

`Cargo.lock` est versionné avec le dépôt : il fige les versions exactes des
dépendances. C'est lui qui rend l'exigence « Rust ≥ 1.85 » vérifiable, et qui
garantit que le binaire compilé est précisément celui qu'a contrôlé
`cargo audit`. Ne le supprimez pas, et ne lancez `cargo update` qu'en
connaissance de cause.

## 4. Diagnostic avant le premier lancement

```bash
ventilator-manager list      # capteurs, puces hwmon, backends
sudo ventilator-manager check
```

`check` liste les points bloquants (droits, `fan_control`, configuration,
tachymètre, watchdog). Exemple de sortie saine :

```text
== diagnostic ==
  [ok]   privilèges root (écriture sysfs/procfs)
  [ok]   thinkpad_acpi : fan_control=1
  [ok]   /proc/acpi/ibm/fan présent
  [ok]   capteurs de température détectés : 12
  [ok]   configuration lisible : configuration embarquée
  [ok]   configuration valide
  [ok]   backend thinkpad:tpacpi ouvrable (/proc/acpi/ibm/fan)
  [ok]   thinkpad:tpacpi : watchdog matériel disponible
  [ok]   thinkpad:tpacpi : tachymètre 0 tr/min
```

## 5. Premiers essais (sans risque)

```bash
# 1. Simulation complète : aucun accès matériel, aucun privilège
ventilator-manager run --simulate --once
ventilator-manager run --simulate --duration 60 --profile silent

# 2. Journalisation seule (n'écrit rien, mais lit le vrai matériel)
sudo ventilator-manager run --dry-run --duration 30 -v

# 3. Un seul cycle réel
sudo ventilator-manager run --once

# 4. Surveillance pendant une charge
sudo ventilator-manager monitor --no-clear
```

En `--dry-run`, le programme ne fait que lire les capteurs : le watchdog matériel
n'est **pas** armé et rien n'est rendu au BIOS à la sortie. Le mode est donc
réellement inerte — c'est ce qui en fait le premier essai sûr sur une machine en
production.

## 6. Service permanent (root, au démarrage)

```bash
sudo ./install.sh
```

Le script installe le binaire, la configuration `/etc/ventilator-manager/config.toml`
(si elle n'existe pas déjà), l'option noyau `fan_control=1`, l'unité systemd, puis
l'active et affiche son état. Idempotent ; `--uninstall` rend le ventilateur au
BIOS et retire binaire et unité. Ce que « permanent » exige exactement, les
drop-ins, la mise à jour et le dépannage : [`service.md`](service.md).

Les mêmes étapes à la main :

```bash
sudo ventilator-manager gen-config --path /etc/ventilator-manager/config.toml
sudo cp systemd/ventilator-manager.service /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl enable --now ventilator-manager
sudo journalctl -u ventilator-manager -f
```

L'unité démarre après le chargement des modules, exécute `restore` à l'arrêt
(double sécurité en plus du `Drop` du programme), redémarre en cas d'échec
(5 essais maximum, pour éviter une boucle de redémarrages au démarrage) et
durcit l'accès au système (`ProtectSystem=strict` + `ReadWritePaths` sur les
seuls chemins nécessaires).

### Reprise après veille

Après un `suspend`, l'EC peut repasser en `auto`. Deux mécanismes couvrent ce cas :

1. le démon relit le mode toutes les 5 s et **réapplique** la consigne (le cache
   d'écriture est invalidé), avec un message d'avertissement ;
2. si le démon a été arrêté pendant la veille, le watchdog matériel puis
   `systemd` (selon la configuration) prennent le relais.

Si vous préférez un redémarrage propre après veille :

```bash
sudo tee /usr/lib/systemd/system-sleep/ventilator-manager >/dev/null <<'EOF'
#!/bin/sh
case "$1" in
  post) systemctl try-restart ventilator-manager.service ;;
esac
EOF
sudo chmod +x /usr/lib/systemd/system-sleep/ventilator-manager
```

## 7. Choisir une courbe

```bash
sudo ventilator-manager run --profile silent        # bureautique
sudo ventilator-manager run --profile balanced      # défaut
sudo ventilator-manager run --profile performance   # compilation, VM, export
```

Pour figer un profil dans le service, passez par un drop-in (`install.sh` et un
`git pull` ne le touchent pas) :

```bash
sudo systemctl edit ventilator-manager   # y ajouter --profile silent, voir service.md
```

## 8. Calibrer sur *votre* ventilateur

Le T560 peut recevoir un ensemble Delta (`00UR840`) ou AVC (`00UR841`) — la
relation cran → régime diffère. [2]

```bash
sudo ventilator-manager calibrate --dwell 8 --max-temp 85
```

La commande balaie les 8 crans, mesure le régime et la température, s'arrête si la
température dépasse `--max-temp`, rend la main au BIOS à la fin, et propose un
extrait `[curves.xxx]` à coller dans la configuration.

## 9. Désinstallation / retour à l'état d'origine

```bash
sudo ./install.sh --uninstall   # arrêt, restore (level auto + watchdog 0), retrait
sudo rm /etc/modprobe.d/thinkpad_acpi.conf   # facultatif : garde le contrôle manuel
```

## 10. Dépannage

| Symptôme | Cause probable | Solution |
|---|---|---|
| `commande « level 1 » refusée par thinkpad_acpi` | `fan_control=0` ou pas root | §2 puis `sudo` |
| `Permission denied` sur `pwm1` | exécution sans root | `sudo`, ou service systemd |
| `aucun attribut pwmN trouvé` | pilote absent | charger `thinkpad_acpi`/`coretemp`, sinon `--simulate` |
| `capteur … sans correspondance` | motif de `sensors` erroné | `ventilator-manager list` pour voir les identifiants exacts |
| le ventilateur revient en `auto` toutes les 2 min | watchdog du noyau non nourri (`refresh_ms` > 120 s) | garder `refresh_ms ≤ 60000` |
| oscillation audible | bande d'hystérésis plus étroite que l'inertie du châssis | le programme avertit lui-même (`changements de sens entre PWM x et y`) : élargir `down` des crans concernés (`up − 8`), puis `min_pwm = 36` si la machine ne tient pas le repos à l'arrêt (cf. doc optimisation §6) |
| température qui monte malgré 100 % | poussière, pâte thermique, limite de puissance | entretien matériel ; la courbe n'y peut rien |
| `tachymètre 0 tr/min` alors que le ventilateur tourne | capteur EC indisponible (`fan2_input` d'un modèle sans 2ᵉ ventilateur) | ignoré par le programme si la valeur est absente ; sinon `rpm_guard = false` |

## 11. Sources

1. Documentation noyau *ThinkPad ACPI Extras Driver* (fan_control, crans,
   watchdog) — <https://www.kernel.org/doc/html/latest/admin-guide/laptops/thinkpad-acpi.html>
2. Lenovo, *FRU BOM ThinkPad T560* (références `00UR840`…`00UR843`) —
   <https://download.lenovo.com/parts/ThinkPad/t560_frubom_20160119.pdf>
