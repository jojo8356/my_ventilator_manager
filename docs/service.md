# Service permanent (root, au démarrage)

Le démon a besoin de root (il écrit dans `/sys/class/hwmon/*/pwm*` et
`/proc/acpi/ibm/fan`) et doit tourner **avant** que la machine ne chauffe, donc
au démarrage, sans intervention. Quatre choses doivent survivre au reboot :

| Ce qui doit survivre | Où | Sans lui |
|---|---|---|
| le binaire | `/usr/local/bin/ventilator-manager` | rien à lancer |
| la configuration | `/etc/ventilator-manager/config.toml` | réglages par défaut, non modifiables |
| l'autorisation noyau | `/etc/modprobe.d/thinkpad_acpi.conf` | `level` refusé par l'EC |
| l'unité systemd **activée** | `/etc/systemd/system/ventilator-manager.service` | binaire installé mais jamais démarré |

Un `sudo ventilator-manager run` lancé à la main ne coche aucune des quatre : il
oublie tout au reboot. C'est le service qui rend l'installation permanente.

## Une commande

```bash
git pull
sudo ./install.sh
```

Le script est idempotent : il compile si besoin, installe les quatre éléments,
active le service et affiche son état. Relancé après un `git pull`, il met à
jour binaire et unité **sans toucher** à une configuration existante.

Vérification immédiate :

```bash
systemctl is-enabled ventilator-manager   # enabled
systemctl is-active ventilator-manager    # active
systemctl status ventilator-manager --no-pager
journalctl -u ventilator-manager -b --no-pager | tail -20
curl -s 127.0.0.1:7654/status | jq '.fan[0] | {temp_c, pwm, rpm, reason}'
```

## Vérifier que c'est vraiment permanent

`is-enabled` répond à la question « redémarrera-t-il ? », pas « redémarre-t-il
bien ? ». Le seul essai honnête est un reboot :

```bash
sudo reboot
# après redémarrage, sans rien lancer à la main :
systemctl is-active ventilator-manager         # active
journalctl -u ventilator-manager -b | head -5  # démarrage de ce boot
sensors | grep -i fan                          # un régime tenu, pas 0
```

Si le service est `inactive (dead)` après reboot alors qu'il était `active`
avant : c'est le signe que la machine démarre dans un état où
`/proc/acpi/ibm/fan` n'existe pas encore (module pas chargé) — l'unité porte
`ConditionPathExists=/proc/acpi/ibm/fan` et systemd l'**ignore** alors sans
erreur. Charger `thinkpad_acpi` au démarrage (`/etc/modules-load.d/`) corrige
la cause ; `systemctl restart ventilator-manager` la contourne à chaud.

## Régler sans casser la permanence

Ne modifiez pas `/etc/systemd/system/ventilator-manager.service` : `install.sh`
le réécrit. Utilisez un **drop-in**, que systemd fusionne et que le script ne
touche jamais :

```bash
sudo systemctl edit ventilator-manager        # crée …service.d/override.conf
```

```ini
[Service]
# Profil figé, sans changer le script ni l'unité livrée
ExecStart=
ExecStart=/usr/local/bin/ventilator-manager run --config /etc/ventilator-manager/config.toml --profile silent --listen 127.0.0.1:7654
```

(L'`ExecStart=` vide est obligatoire : sans lui, systemd refuse deux `ExecStart`.)

Même méthode pour un jeton d'API, lu depuis un fichier `0600` plutôt qu'un
argument visible dans `ps` :

```bash
sudo install -m 600 /dev/stdin /etc/ventilator-manager/api.token <<<"$(openssl rand -hex 32)"
```

```ini
[Service]
ExecStart=
ExecStart=/usr/local/bin/ventilator-manager run --config /etc/ventilator-manager/config.toml --listen 7654 --api-token-file /etc/ventilator-manager/api.token
```

Puis `sudo systemctl daemon-reload && sudo systemctl restart ventilator-manager`.

Les réglages de régulation (courbes, `down`, bandes) vivent dans
`/etc/ventilator-manager/config.toml`, pas dans l'unité : les modifier ne
demande qu'un `restart`.

## Mettre à jour

```bash
git pull
sudo ./install.sh          # recompile si besoin, réinstalle, redémarre si actif
journalctl -u ventilator-manager -b --no-pager | tail -5
```

`install.sh` détecte si le service tournait déjà et le redémarre : sans cela,
l'ancien binaire continuerait de réguler jusqu'au prochain reboot.

## Désinstaller

```bash
sudo ./install.sh --uninstall
```

Le service est arrêté, le ventilateur rendu au BIOS (`restore`), binaire et
unité supprimés. Sont conservés — volontairement — la configuration, l'option
`fan_control=1` et le chargement des modules : rien de tout cela ne gêne une
machine sans démon, et les supprimer aveuglément retirerait un choix que
l'utilisateur a pu faire pour d'autres outils.

## Essai à blanc

`PREFIX` redirige toute l'installation et court-circuite `systemctl`, ce qui
permet de vérifier le script sans toucher au système :

```bash
sudo PREFIX=/tmp/essai BIN=./target/release/ventilator-manager ./install.sh
find /tmp/essai -type f        # tout est écrit sous /tmp/essai
```

## Dépannage

| Symptôme | Cause | Solution |
|---|---|---|
| `actif : inactive` juste après l'installation | binaire qui sort en erreur (droits, config) | `journalctl -u ventilator-manager -n 30 --no-pager` |
| `level 1 refusé par thinkpad_acpi` | `fan_control=0` | l'option n'est lue qu'au chargement du module : redémarrer |
| `inactive (dead)` après reboot | `/proc/acpi/ibm/fan` absent au démarrage | voir « Vérifier que c'est vraiment permanent » |
| le service redémarre en boucle | matériel incompatible, configuration invalide | `StartLimitBurst=5` l'arrête au bout de 5 essais : lire le journal |
| le journal ne montre rien | mauvais utilisateur/terminal | `journalctl -u ventilator-manager -b`, pas `~/.xsession-errors` |
