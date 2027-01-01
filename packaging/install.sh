#!/usr/bin/env bash
# Install or remove phone approval. Run as root:
#   install.sh install USER [OLD_LAN_SUBNET]   # only specify a subnet when upgrading from Wi-Fi
#   install.sh rule USER   # update only the Bitwarden authorization rule
#   install.sh remove
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
library=/usr/local/lib/bitwarden-nearby
unit=/etc/systemd/system/nearbyd.service
rule=/etc/polkit-1/rules.d/10-bitwarden-nearby.rules
[[ $EUID == 0 ]] || { echo "Run this as root" >&2; exit 1; }

remove_old_rule() {
    local entry="rule family=\"ipv4\" source address=\"$1\" port port=\"47823\" protocol=\"tcp\" accept"
    local scope
    for scope in --permanent ""; do
        if firewall-cmd $scope --query-rich-rule="$entry" >/dev/null; then
            firewall-cmd $scope --remove-rich-rule="$entry"
        fi
    done
}

install_rule() {
    # Last, so Polkit never refers to something that is not there yet.
    # uutils install cannot copy a pipe via /dev/stdin. Publish a complete
    # rule atomically, leaving an identical rule in place during upgrades.
    tmp=$(mktemp "$rule.XXXXXXXX")
    trap 'rm -f "$tmp"' EXIT
    sed "s/@USER@/$user/" "$here/10-bitwarden-nearby.rules" > "$tmp"
    if ! cmp -s "$tmp" "$rule"; then
        chmod 0644 "$tmp"
        mv -f "$tmp" "$rule"
    fi
}

case "${1:-}" in
install|rule)
    user=$2
    [[ $user =~ ^[a-z_][a-z0-9_-]*$ ]] || { echo "Invalid user" >&2; exit 1; }
    id "$user" >/dev/null
    if [[ $1 == rule ]]; then
        [[ -x "$library/nearbyd" ]] || { echo "Install nearbyd first" >&2; exit 1; }
        install_rule
        exit 0
    fi
    if [[ -n ${3:-} ]]; then
        [[ $3 =~ ^[0-9]{1,3}(\.[0-9]{1,3}){3}/[0-9]{1,2}$ ]] || { echo "Invalid subnet" >&2; exit 1; }
        firewall-cmd --state
    fi
    systemctl is-active --quiet bluetooth.service || systemctl start bluetooth.service
    install -d -m 0755 "$library"
    install -m 0755 "$here/../target/release/nearbyd" "$library/nearbyd"
    install -m 0644 "$here/nearbyd.service" "$unit"
    systemctl daemon-reload
    systemctl enable --quiet nearbyd.service
    systemctl restart nearbyd.service
    if [[ -n ${3:-} ]]; then remove_old_rule "$3"; fi
    install_rule
    systemctl is-active nearbyd.service
    ;;
remove)
    rm -f "$rule"
    systemctl disable --now nearbyd.service || true
    rm -f "$unit"
    systemctl daemon-reload
    rm -rf "$library" /var/lib/private/bitwarden-nearby /var/lib/bitwarden-nearby
    ;;
*) sed -n '2,5p' "$0" >&2; exit 1 ;;
esac
