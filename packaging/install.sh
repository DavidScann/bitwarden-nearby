#!/usr/bin/env bash
# Install or remove phone approval. Run as root:
#   install.sh install USER               # phones connect over Bluetooth
#   install.sh install USER wifi SUBNET   # over Wi-Fi, for example: wifi 192.168.1.0/24
#   install.sh rule USER   # update only the Bitwarden authorization rule
#   install.sh remove
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
library=/usr/local/lib/bitwarden-nearby
unit=/etc/systemd/system/nearbyd.service
rule=/etc/polkit-1/rules.d/10-bitwarden-nearby.rules
dropin=$unit.d/wifi.conf
port=47823
[[ $EUID == 0 ]] || { echo "Run this as root" >&2; exit 1; }

# add|remove SUBNET. Other firewalls are left to the administrator.
firewall() {
    local entry="rule family=\"ipv4\" source address=\"$2\" port port=\"$port\" protocol=\"tcp\" accept"
    if ! firewall-cmd --state >/dev/null 2>&1; then
        echo "firewalld is not running. In your firewall, $1 TCP port $port from $2." >&2
        return
    fi
    firewall-cmd --quiet --permanent "--$1-rich-rule=$entry"
    firewall-cmd --quiet "--$1-rich-rule=$entry"
}

remove_wifi() {
    [[ -f $dropin ]] || return 0
    firewall remove "$(sed -n 's/^IPAddressAllow=//p' "$dropin")"
    rm -f "$dropin"
    rmdir "$unit.d" 2>/dev/null || true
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
    transport=${3:-bluetooth}
    case $transport in
    bluetooth)
        systemctl is-active --quiet bluetooth.service || systemctl start bluetooth.service ;;
    wifi)
        [[ ${4:-} =~ ^[0-9]{1,3}(\.[0-9]{1,3}){3}/[0-9]{1,2}$ ]] || { echo "Wi-Fi needs your subnet" >&2; exit 1; } ;;
    *) echo "Transport is bluetooth or wifi" >&2; exit 1 ;;
    esac
    install -d -m 0755 "$library"
    # A release download has the binary next to this script, a checkout builds it.
    binary=$here/nearbyd
    [[ -f $binary ]] || binary=$here/../target/release/nearbyd
    install -m 0755 "$binary" "$library/nearbyd"
    install -m 0644 "$here/nearbyd.service" "$unit"
    remove_wifi
    if [[ $transport == wifi ]]; then
        install -d -m 0755 "$unit.d"
        cat > "$dropin" <<EOF
[Service]
ExecStart=
ExecStart=$library/nearbyd serve wifi
RestrictAddressFamilies=AF_INET
IPAddressDeny=any
IPAddressAllow=$4
EOF
        firewall add "$4"
    fi
    systemctl daemon-reload
    systemctl enable --quiet nearbyd.service
    systemctl restart nearbyd.service
    install_rule
    systemctl is-active nearbyd.service
    ;;
remove)
    rm -f "$rule"
    systemctl disable --now nearbyd.service || true
    remove_wifi
    rm -f "$unit"
    systemctl daemon-reload
    rm -rf "$library" /var/lib/private/bitwarden-nearby /var/lib/bitwarden-nearby
    ;;
*) sed -n '2,6p' "$0" >&2; exit 1 ;;
esac
