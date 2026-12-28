#!/bin/sh
# =============================================================================
#  ventilator-manager — installation permanente (root)
#
#      sudo ./install.sh                installe et active le service au démarrage
#      sudo ./install.sh --uninstall    arrête tout et rend le ventilateur au BIOS
#
#  Idempotent : relancer le script met à jour binaire et unité, mais ne touche
#  jamais à une configuration existante. Détail de chaque fichier écrit :
#  docs/service.md.
#
#  Variables d'environnement (tests, empaquetage) :
#      PREFIX=/tmp/essai   installe sous ce préfixe et n'appelle pas systemctl
#      BIN=/chemin         binaire à installer (défaut : target/release/…)
# =============================================================================
set -eu

SELF_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
BIN=${BIN:-$SELF_DIR/target/release/ventilator-manager}
PREFIX=${PREFIX:-}

BINDIR=$PREFIX/usr/local/bin
ETCDIR=$PREFIX/etc/ventilator-manager
UNITDIR=$PREFIX/etc/systemd/system
UNIT=$UNITDIR/ventilator-manager.service
MODPROBE=$PREFIX/etc/modprobe.d/thinkpad_acpi.conf
MODULES=$PREFIX/etc/modules-load.d/ventilator-manager.conf

say() { printf '\n== %s\n' "$1"; }
warn() { printf 'install.sh : %s\n' "$1" >&2; }
die() {
    warn "$1"
    exit 1
}

need_root() {
    [ "$(id -u)" -eq 0 ] || die "à exécuter avec sudo (écriture de /etc et /usr/local)"
}

# --- Désinstallation ---------------------------------------------------------
uninstall() {
    need_root
    say "arrêt du service"
    if [ -z "$PREFIX" ]; then
        systemctl disable --now ventilator-manager.service 2>/dev/null ||
            warn "service déjà inactif"
    fi
    say "le ventilateur est rendu au BIOS/EC"
    if [ -x "$BINDIR/ventilator-manager" ]; then
        "$BINDIR/ventilator-manager" restore || warn "restore a échoué : lancez-le à la main"
    fi
    say "suppression des fichiers installés"
    rm -f "$UNIT" "$BINDIR/ventilator-manager"
    if [ -z "$PREFIX" ]; then
        systemctl daemon-reload
    fi
    printf '\nConservés (supprimez-les si vous voulez désactiver le pilotage manuel) :\n'
    printf '  %s\n  %s\n  %s\n' "$ETCDIR/config.toml" "$MODPROBE" "$MODULES"
    return 0
}

# --- Installation ------------------------------------------------------------
install_service() {
    need_root
    if [ ! -f "$BIN" ]; then
        command -v cargo >/dev/null 2>&1 ||
            die "binaire absent ($BIN) et cargo introuvable : compilez puis relancez"
        say "compilation du binaire ($BIN)"
        cargo build --release --manifest-path "$SELF_DIR/Cargo.toml"
    fi

    say "binaire : $BINDIR/ventilator-manager"
    install -Dm755 "$BIN" "$BINDIR/ventilator-manager"
    "$BINDIR/ventilator-manager" --version

    say "configuration : $ETCDIR/config.toml"
    install -d -m755 "$ETCDIR"
    if [ -f "$ETCDIR/config.toml" ]; then
        printf 'existante, conservée telle quelle\n'
    else
        "$BINDIR/ventilator-manager" gen-config --path "$ETCDIR/config.toml"
        [ -f "$ETCDIR/config.toml" ] ||
            die "gen-config n'a pas écrit $ETCDIR/config.toml"
        chmod 0644 "$ETCDIR/config.toml"
    fi

    say "autorisation noyau : $MODPROBE"
    install -d -m755 "$(dirname -- "$MODPROBE")" "$(dirname -- "$MODULES")"
    if [ -f "$MODPROBE" ]; then
        printf 'existante, conservée telle quelle\n'
    else
        printf '# ventilator-manager : autorise le pilotage manuel du ventilateur\noptions thinkpad_acpi fan_control=1\n' >"$MODPROBE"
    fi
    if [ -f "$MODULES" ]; then
        printf 'existante, conservée telle quelle : %s\n' "$MODULES"
    else
        printf 'thinkpad_acpi\ncoretemp\n' >"$MODULES"
    fi

    say "unité systemd : $UNIT"
    install -d -m755 "$UNITDIR"
    sed -e "s|/usr/local/bin|$BINDIR|g" -e "s|/etc/ventilator-manager|$ETCDIR|g" \
        "$SELF_DIR/systemd/ventilator-manager.service" >"$UNIT"
    chmod 0644 "$UNIT"

    if [ -n "$PREFIX" ]; then
        say "PREFIX actif : systemctl non appelé"
        return 0
    fi

    say "activation au démarrage"
    was_active=no
    [ "$(systemctl is-active ventilator-manager.service 2>/dev/null)" = active ] && was_active=yes
    systemctl daemon-reload
    systemctl enable --now ventilator-manager.service
    i=0
    while [ "$(systemctl is-active ventilator-manager.service)" != active ] && [ "$i" -lt 10 ]; do
        sleep 1
        i=$((i + 1))
    done
    if [ "$was_active" = yes ]; then
        # Le binaire a changé : sans cela, l'ancien tournerait jusqu'au reboot.
        systemctl restart ventilator-manager.service
    fi
    printf 'activé : %s\n' "$(systemctl is-enabled ventilator-manager.service)"
    printf 'actif  : %s\n' "$(systemctl is-active ventilator-manager.service)"
    [ "$(systemctl is-active ventilator-manager.service)" = active ] ||
        warn "service inactif : sudo journalctl -u ventilator-manager -n 30 --no-pager"

    say "état"
    if [ ! -e /proc/acpi/ibm/fan ]; then
        warn "/proc/acpi/ibm/fan absent : le service sera ignoré (ConditionPathExists) au démarrage"
    fi
    if [ "$(cat /sys/module/thinkpad_acpi/parameters/fan_control 2>/dev/null)" != "Y" ]; then
        warn "fan_control=0 pour l'instant : l'option sera prise en compte au prochain démarrage"
    fi
    printf 'journal : sudo journalctl -u ventilator-manager -b\n'
    printf 'API      : curl -s 127.0.0.1:7654/status\n'
    printf 'sans root: curl -s 127.0.0.1:7654/logs?limit=50 | jq -r .lines[].msg\n'
}

case ${1:-} in
    "") install_service ;;
    --uninstall) uninstall ;;
    -h | --help)
        printf 'usage : sudo ./install.sh [--uninstall]\n\n'
        printf '  (sans option)  binaire, configuration, autorisation noyau et service\n'
        printf '                 systemd, activés au démarrage\n'
        printf '  --uninstall    arrête le service, rend le ventilateur au BIOS, retire\n'
        printf '                 binaire et unité (configuration conservée)\n\n'
        printf 'PREFIX=… et BIN=… : essai à blanc, sans systemctl (docs/service.md).\n'
        ;;
    *) die "option inconnue : $1 (essayez --help)" ;;
esac
