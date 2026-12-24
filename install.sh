#!/bin/sh
# Lädt Macro Hub von GitHub, baut ihn und installiert ihn für den aktuellen Benutzer:
#   curl -fsSL https://raw.githubusercontent.com/xDrStrike/macro-hub/main/install.sh | sh
set -eu

REPO="${MACRO_HUB_REPO:-https://github.com/xDrStrike/macro-hub.git}"

die() {
    echo "Fehler: $*" >&2
    exit 1
}

# Alles in einer Funktion: Ein abgebrochener Download führt so nichts halb aus.
main() {
    [ "$(id -u)" -ne 0 ] || die "bitte ohne sudo starten, installiert wird nach ~/.local."
    for cmd in git cargo cc systemctl; do
        command -v "$cmd" >/dev/null || die "'$cmd' fehlt. Benötigt: git, Rust (cargo), ein C-Compiler und systemd."
    done

    tmp=$(mktemp -d)
    trap 'rm -rf "$tmp"' EXIT
    git clone --quiet --depth 1 "$REPO" "$tmp/macro-hub" || die "Download von $REPO fehlgeschlagen."
    "$tmp/macro-hub/contrib/install.sh"
    systemctl --user restart macro-hubd

    # Rechte nur prüfen; Änderungen mit sudo bleiben dem Benutzer überlassen.
    if ! id -nG | tr ' ' '\n' | grep -qx input; then
        echo
        echo "Hinweis: Du bist nicht in der Gruppe 'input'. Danach neu anmelden:"
        echo "  sudo usermod -aG input \"$(id -un)\""
    fi
    if [ ! -w /dev/uinput ]; then
        echo
        echo "Hinweis: Kein Schreibzugriff auf /dev/uinput, Makros können so nichts tippen. Einmalig:"
        echo "  echo 'KERNEL==\"uinput\", GROUP=\"input\", MODE=\"0660\", OPTIONS+=\"static_node=uinput\"' | sudo tee /etc/udev/rules.d/80-uinput.rules"
        echo "  sudo modprobe uinput && sudo udevadm control --reload && sudo udevadm trigger /dev/uinput"
    fi
}

main
