#!/usr/bin/env bash
# Exercise a disposable extension in the system-installed Zen Flatpak.
set -euo pipefail
proxy=$(realpath "${1:?Pass the path to xdg-native-messaging-proxy}")
[[ -x "$proxy" && -f "$proxy" ]] || { echo "Proxy executable missing" >&2; exit 1; }
cd "$(dirname "$0")"

trial=$(mktemp -d /tmp/nearby-zen.XXXXXXXX)
trap 'rm -rf -- "$trial"' EXIT
export HOME="$trial/home" XDG_DATA_HOME="$trial/data" XDG_CONFIG_HOME="$trial/config"
export XDG_CACHE_HOME="$trial/cache" FLATPAK_USER_DIR="$trial/flatpak"
export XNMP_HOST_LOCATIONS="$trial/hosts"
unset DISPLAY WAYLAND_DISPLAY
profile_root="$HOME/.var/app/app.zen_browser.zen/.zen"
export ECHO_RECEIPT="$profile_root/passed"
mkdir -p "$profile_root" "$XNMP_HOST_LOCATIONS" "$FLATPAK_USER_DIR"
cp browser.py "$profile_root/"
python3 -m zipfile -c "$profile_root/echo.xpi" manifest.json echo.js
install -m 700 host.py "$trial/host.py"
cat > "$XNMP_HOST_LOCATIONS/org.example.nearby_echo.json" <<JSON
{
  "name": "org.example.nearby_echo",
  "description": "Nearby test echo",
  "path": "$trial/host.py",
  "type": "stdio",
  "allowed_extensions": ["nearby-test@example.invalid"]
}
JSON

# Private bus with no activatable desktop services. No changes to Flatpak overrides.
cat > "$trial/bus.conf" <<XML
<busconfig>
  <type>session</type>
  <listen>unix:tmpdir=$trial</listen>
  <auth>EXTERNAL</auth>
  <policy context="default">
    <allow send_destination="*"/>
    <allow receive_sender="*"/>
    <allow own="*"/>
  </policy>
</busconfig>
XML
dbus-run-session --config-file="$trial/bus.conf" -- bash -seu -- "$proxy" <<'SESSION'
name=org.freedesktop.NativeMessagingProxy
"$1" &
pid=$!
trap 'kill "$pid" 2>/dev/null || true' EXIT
gdbus wait --session --timeout 5 "$name"
timeout -k 3 45 flatpak run --system --unshare=network --nosocket=wayland --nosocket=x11 \
    --no-documents-portal --talk-name="$name" --command=python3 app.zen_browser.zen \
    "$HOME/.zen/browser.py"
SESSION
test -f "$ECHO_RECEIPT" || { echo "No echo confirmation" >&2; exit 1; }
echo "Zen Flatpak native messaging round trip passed"
