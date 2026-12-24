#!/bin/sh
# Installs macro-hubd (service) and macro-hub (GUI) for the current user.
set -eu
cd "$(dirname "$0")/.."
PREFIX="${HOME}/.local"

# Migration from the former name (g915d / g915-hub): take over the configuration, remove the old files.
CONF="${XDG_CONFIG_HOME:-$HOME/.config}"
if [ -d "$CONF/g915-hub" ] && [ ! -e "$CONF/macro-hub" ]; then
    cp -a "$CONF/g915-hub" "$CONF/macro-hub"
fi
if [ -f "$HOME/.config/systemd/user/g915d.service" ]; then
    systemctl --user disable --now g915d
    rm "$HOME/.config/systemd/user/g915d.service"
fi
for bin in g915d g915-hub; do
    if [ -e "$PREFIX/bin/$bin" ]; then cargo uninstall --root "$PREFIX" "$bin"; fi
done
rm -f "$PREFIX/share/applications/g915-hub.desktop" "$PREFIX/share/icons/hicolor/scalable/apps/g915-hub.svg"

cargo install --path crates/macro-hubd --root "$PREFIX"
cargo install --path crates/macro-hub --root "$PREFIX"

mkdir -p "$HOME/.config/systemd/user" "$PREFIX/share/applications" "$PREFIX/share/icons/hicolor/scalable/apps"
cp contrib/macro-hubd.service "$HOME/.config/systemd/user/"
# Full path, so the menu entry works even without ~/.local/bin in PATH.
sed "s|^Exec=macro-hub$|Exec=$PREFIX/bin/macro-hub|" contrib/macro-hub.desktop >"$PREFIX/share/applications/macro-hub.desktop"
cp contrib/macro-hub.svg "$PREFIX/share/icons/hicolor/scalable/apps/"

systemctl --user daemon-reload
systemctl --user enable macro-hubd
command -v update-desktop-database >/dev/null && update-desktop-database "$PREFIX/share/applications" || true
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q -t "$PREFIX/share/icons/hicolor" || true

echo "Done. Start 'Macro Hub' from your application menu."
echo "Now (re)start the service: systemctl --user restart macro-hubd"
