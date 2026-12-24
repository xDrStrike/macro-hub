#!/bin/sh
# Downloads the latest Macro Hub release from GitHub, builds it and installs it for the current user:
#   curl -fsSL https://raw.githubusercontent.com/xDrStrike/macro-hub/main/install.sh | sh
set -eu

REPO="${MACRO_HUB_REPO:-https://github.com/xDrStrike/macro-hub.git}"

die() {
    echo "Error: $*" >&2
    exit 1
}

# Everything in one function, so an interrupted download cannot run half a script.
main() {
    [ "$(id -u)" -ne 0 ] || die "please run without sudo, everything is installed to ~/.local."
    for cmd in git cargo cc systemctl; do
        command -v "$cmd" >/dev/null || die "'$cmd' is missing. Required: git, Rust (cargo), a C compiler and systemd."
    done

    tmp=$(mktemp -d)
    trap 'rm -rf "$tmp"' EXIT
    # Highest version among the "vX.Y.Z" tags; pre-releases like "v1.0.0-rc1" do not count.
    tags=$(git ls-remote --tags --refs --sort=-v:refname "$REPO" 'v*') || die "$REPO cannot be reached."
    tag=$(printf '%s\n' "$tags" | sed -n 's|.*refs/tags/\(v[0-9][0-9.]*\)$|\1|p' | head -n 1)
    [ -n "$tag" ] || die "there is no release in $REPO yet."
    echo "Installing Macro Hub $tag"
    git -c advice.detachedHead=false clone --quiet --depth 1 --branch "$tag" "$REPO" "$tmp/macro-hub" ||
        die "download of $tag failed."
    "$tmp/macro-hub/contrib/install.sh"
    systemctl --user restart macro-hubd

    # Only check permissions; changes that need sudo are left to the user.
    if ! id -nG | tr ' ' '\n' | grep -qx input; then
        echo
        echo "Note: you are not in the 'input' group. Run this, then log in again:"
        echo "  sudo usermod -aG input \"$(id -un)\""
    fi
    if [ ! -w /dev/uinput ]; then
        echo
        echo "Note: no write access to /dev/uinput, so macros cannot type anything. Run once:"
        echo "  echo 'KERNEL==\"uinput\", GROUP=\"input\", MODE=\"0660\", OPTIONS+=\"static_node=uinput\"' | sudo tee /etc/udev/rules.d/80-uinput.rules"
        echo "  sudo modprobe uinput && sudo udevadm control --reload && sudo udevadm trigger /dev/uinput"
    fi
}

main
