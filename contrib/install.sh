#!/bin/sh
# Installiert g915d (Dienst) und g915-hub (GUI) für den aktuellen Benutzer.
set -eu
cd "$(dirname "$0")/.."
PREFIX="${HOME}/.local"

cargo install --path crates/g915d --root "$PREFIX"
cargo install --path crates/g915-hub --root "$PREFIX"

mkdir -p "$HOME/.config/systemd/user" "$PREFIX/share/applications" "$PREFIX/share/icons/hicolor/scalable/apps"
cp contrib/g915d.service "$HOME/.config/systemd/user/"
cp contrib/g915-hub.desktop "$PREFIX/share/applications/"
cp contrib/g915-hub.svg "$PREFIX/share/icons/hicolor/scalable/apps/"

systemctl --user daemon-reload
systemctl --user enable g915d
command -v update-desktop-database >/dev/null && update-desktop-database "$PREFIX/share/applications" || true
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q -t "$PREFIX/share/icons/hicolor" || true

echo "Fertig. Starte 'G915 Macro Hub' aus dem Anwendungsmenü."
echo "Dienst jetzt (neu) starten: systemctl --user restart g915d"
