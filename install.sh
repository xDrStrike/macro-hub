#!/bin/sh
# Lädt das neueste Release von Macro Hub von GitHub, baut es und installiert es für den aktuellen Benutzer:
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
    # Höchste Version unter den Tags "vX.Y.Z"; Vorabversionen wie "v1.0.0-rc1" zählen nicht.
    tags=$(git ls-remote --tags --refs --sort=-v:refname "$REPO" 'v*') || die "$REPO ist nicht erreichbar."
    tag=$(printf '%s\n' "$tags" | sed -n 's|.*refs/tags/\(v[0-9][0-9.]*\)$|\1|p' | head -n 1)
    [ -n "$tag" ] || die "in $REPO gibt es noch kein Release."
    echo "Installiere Macro Hub $tag"
    git -c advice.detachedHead=false clone --quiet --depth 1 --branch "$tag" "$REPO" "$tmp/macro-hub" ||
        die "Download von $tag fehlgeschlagen."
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
