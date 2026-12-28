#!/bin/sh
# =============================================================================
#  Vérifie install.sh sans toucher au système : PREFIX redirige tout, systemctl
#  n'est pas appelé et le binaire est remplacé par un bouchon.
#
#      ./tests/install-smoke.sh        (sudo demandé si nécessaire)
# =============================================================================
set -eu

cd "$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"
SUDO=""
if [ "$(id -u)" -ne 0 ]; then
    SUDO=sudo
fi

root=$(mktemp -d)
stub=$(mktemp -d)
cleanup() { $SUDO rm -rf "$root" "$stub"; }
trap cleanup EXIT

cat >"$stub/ventilator-manager" <<'STUB'
#!/bin/sh
case ${1:-} in
    --version) echo "ventilator-manager 0.0.0-bouchon" ;;
    gen-config) [ "${2:-}" = "--path" ] && printf '# configuration de test\n' >"${3:?}" ;;
esac
exit 0
STUB
chmod 755 "$stub/ventilator-manager"

run_install() {
    $SUDO env PREFIX="$root" BIN="$stub/ventilator-manager" ./install.sh "$@"
}

fail() {
    printf 'ÉCHEC : %s\n' "$1" >&2
    exit 1
}

# --- Première installation ---------------------------------------------------
run_install >/dev/null
for f in \
    "$root/usr/local/bin/ventilator-manager" \
    "$root/etc/ventilator-manager/config.toml" \
    "$root/etc/modprobe.d/thinkpad_acpi.conf" \
    "$root/etc/modules-load.d/ventilator-manager.conf" \
    "$root/etc/systemd/system/ventilator-manager.service"; do
    [ -e "$f" ] || fail "fichier manquant : $f"
done
grep -q 'fan_control=1' "$root/etc/modprobe.d/thinkpad_acpi.conf" ||
    fail "fan_control=1 absent de l'option du module"
grep -q "$root/usr/local/bin/ventilator-manager" \
    "$root/etc/systemd/system/ventilator-manager.service" ||
    fail "unité non réécrite pour le préfixe"
grep -q "ExecStop=.*restore" "$root/etc/systemd/system/ventilator-manager.service" ||
    fail "ExecStop=restore absent de l'unité"

# --- Deuxième passage : la configuration de l'utilisateur survit -------------
printf '# réglage de l’utilisateur\n[curves.maison]\n' | $SUDO tee \
    "$root/etc/ventilator-manager/config.toml" >/dev/null
run_install >/dev/null
grep -q 'réglage de l’utilisateur' "$root/etc/ventilator-manager/config.toml" ||
    fail "une configuration existante a été écrasée"

# --- Désinstallation ---------------------------------------------------------
run_install --uninstall >/dev/null
[ ! -e "$root/etc/systemd/system/ventilator-manager.service" ] ||
    fail "unité toujours présente après --uninstall"
[ ! -e "$root/usr/local/bin/ventilator-manager" ] ||
    fail "binaire toujours présent après --uninstall"
[ -e "$root/etc/ventilator-manager/config.toml" ] ||
    fail "la configuration doit être conservée par --uninstall"

printf 'install.sh : %s\n' "installation, idempotence et désinstallation vérifiées"
