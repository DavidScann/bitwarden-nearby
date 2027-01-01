#!/usr/bin/env bash
# Read-only checks for the Zen Flatpak + system Chromium experiment on EndeavourOS.
# Do not start Desktop, a messaging host or a portal, or open browser profiles.
set -u
export LC_ALL=C

printf 'Installed packages (synchronized unlock requires Bitwarden 2026.11.1+)\n'
for name in app.zen_browser.zen com.bitwarden.desktop; do
    version=$(flatpak info "$name" 2>/dev/null | awk '$1 == "Version:" { print $2 }')
    printf '  %-32s %s\n' "$name" "${version:-not detected via Flatpak}"
done
for name in chromium bitwarden; do
    version=$(pacman -Q "$name" 2>/dev/null | awk '{print $2}')
    printf '  %-32s %s\n' "$name" "${version:-not detected via pacman}"
done

printf '\nSandbox connections\n'
portal=unknown
if interfaces=$(busctl --user --auto-start=no --list introspect \
    org.freedesktop.portal.Desktop /org/freedesktop/portal/desktop 2>/dev/null); then
    portal=absent
    if grep -q '^org\.freedesktop\.portal\.WebExtensions ' <<<"$interfaces"; then
        portal=present
    fi
fi
proxy=unknown
if names=$(busctl --user --no-pager list 2>/dev/null); then
    proxy=absent
    if grep -q '^org\.freedesktop\.NativeMessagingProxy ' <<<"$names"; then
        proxy=present
    fi
fi
printf '  WebExtensions portal             %s\n' "$portal"
printf '  Native messaging proxy on host   %s\n' "$proxy"
# Report the named rule only. A service on the host does not imply access from Zen.
grant=unknown
if policy=$(flatpak info --show-permissions app.zen_browser.zen 2>/dev/null); then
    grant=$(awk -F= '
        /^\[/ { session = ($0 == "[Session Bus Policy]") }
        session && $1 == "org.freedesktop.NativeMessagingProxy" { print $2 }
    ' <<<"$policy")
    grant=${grant:-not listed}
fi
printf '  Zen explicit proxy policy        %s\n' "$grant"

check_manifest() {
    local label=$1 directory
    shift
    for directory in "$@"; do
        if [[ -f "$directory/com.8bit.bitwarden.json" ]]; then
            printf '  %-32s present\n' "$label"
            return
        fi
    done
    printf '  %-32s not found in checked paths\n' "$label"
}

printf '\nBitwarden host manifests (presence only)\n'
firefox_host="$HOME/.mozilla/native-messaging-hosts"
firefox_flatpak="$HOME/.var/app/org.mozilla.firefox/.mozilla/native-messaging-hosts"
check_manifest 'Firefox on host' "$firefox_host" \
    /usr/lib/mozilla/native-messaging-hosts /usr/lib64/mozilla/native-messaging-hosts
check_manifest 'Firefox Flatpak app data' "$firefox_flatpak"
check_manifest 'Zen Flatpak app data' "$HOME/.var/app/app.zen_browser.zen/"{.mozilla,.zen}/native-messaging-hosts
check_manifest 'Chromium on host' "${XDG_CONFIG_HOME:-$HOME/.config}/chromium/NativeMessagingHosts" \
    /etc/chromium/native-messaging-hosts

zen_access() {
    local label=$1 directory=$2 access
    access=$(flatpak info --file-access="$directory/com.8bit.bitwarden.json" \
        app.zen_browser.zen 2>/dev/null) || access=unknown
    printf '  %-32s %s\n' "$label" "${access:-unknown}"
}

printf '\nZen Flatpak direct file access (independent of file existence)\n'
zen_access 'Firefox user manifest' "$firefox_host"
zen_access 'Firefox Flatpak manifest' "$firefox_flatpak"

if [[ $portal == absent && $proxy == absent ]]; then
    printf '\nNeither sandbox connection was detected. Check Zen compatibility first.\n'
fi
printf 'These checks cannot confirm communication or an unlock. See docs/zen.md.\n'
