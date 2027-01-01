# Browser setup

The phone answers the same system prompt that Bitwarden Desktop raises for biometric unlock. So first get the extension to unlock through Desktop, then add the phone.

## 1. Bitwarden Desktop

Install Bitwarden Desktop and sign in. In **File → Settings**, enable **Unlock with system authentication** and browser integration. Desktop offers system authentication only when a secret store such as GNOME Keyring or KWallet is available.

A sandboxed Desktop (Flatpak or Snap) cannot install its Polkit policy on the host. Follow [Bitwarden's instructions](https://bitwarden.com/help/biometrics/) to put `com.bitwarden.Bitwarden.policy` in `/usr/share/polkit-1/actions/`.

## 2. Browser

Install the Bitwarden extension, open **Settings → Account security** and enable **Unlock with biometrics**. If it unlocks with your Linux password, the browser is connected. Continue with [the phone](phone.md#install-pair-remove).

A browser installed as a normal package should need nothing else. A Flatpak browser cannot see the file Desktop writes to announce itself, so it needs the bridge below.

## Flatpak browsers

[xdg-native-messaging-proxy](https://github.com/flatpak/xdg-native-messaging-proxy) bridges the sandbox. This was tried with the Zen Flatpak 1.26b and proxy 0.1.0. Other Firefox based Flatpaks should work the same way with their own application ID in place of `app.zen_browser.zen`. Chromium based ones are untested.

Granting a browser access to the proxy lets it start any native messaging host the proxy can see. The service below limits that to `~/.mozilla/native-messaging-hosts`, so anything else placed there also becomes reachable from the browser.

### Proxy

Building needs Meson, Ninja, a C compiler and the development files for GLib, libdex and JSON-GLib.

```sh
git clone https://github.com/flatpak/xdg-native-messaging-proxy
git -C xdg-native-messaging-proxy checkout 6f23def6ceea1338697dab9cc31f91722c24a4f7
meson setup xdg-native-messaging-proxy/build xdg-native-messaging-proxy
meson compile -C xdg-native-messaging-proxy/build
install -D xdg-native-messaging-proxy/build/src/xdg-native-messaging-proxy \
    ~/.local/lib/bitwarden-nearby/xdg-native-messaging-proxy
```

`~/.config/systemd/user/bitwarden-nearby-proxy.service`:

```ini
[Unit]
Description=Native messaging proxy for a Flatpak browser (Bitwarden host only)
PartOf=graphical-session.target

[Service]
Type=dbus
BusName=org.freedesktop.NativeMessagingProxy
Environment=XNMP_HOST_LOCATIONS=%h/.mozilla/native-messaging-hosts
ExecStart=%h/.local/lib/bitwarden-nearby/xdg-native-messaging-proxy
Restart=on-failure
RestartSec=2

[Install]
WantedBy=default.target
```

`~/.local/share/dbus-1/services/org.freedesktop.NativeMessagingProxy.service`, with your home directory written out:

```ini
[D-BUS Service]
Name=org.freedesktop.NativeMessagingProxy
Exec=/home/YOU/.local/lib/bitwarden-nearby/xdg-native-messaging-proxy
SystemdService=bitwarden-nearby-proxy.service
```

Then:

```sh
systemctl --user daemon-reload
systemctl --user enable --now bitwarden-nearby-proxy.service
```

### Browser permission

```sh
flatpak override --user --talk-name=org.freedesktop.NativeMessagingProxy app.zen_browser.zen
```

Add this line to `user.js` in your browser profile, then restart the browser:

```js
user_pref("widget.use-xdg-desktop-portal.native-messaging-proxy", 1);
```

Then enable **Unlock with biometrics** as in step 2.

## Undo the bridge

```sh
systemctl --user disable --now bitwarden-nearby-proxy.service
rm ~/.config/systemd/user/bitwarden-nearby-proxy.service
rm ~/.local/share/dbus-1/services/org.freedesktop.NativeMessagingProxy.service
rm ~/.local/lib/bitwarden-nearby/xdg-native-messaging-proxy
flatpak override --user --no-talk-name=org.freedesktop.NativeMessagingProxy app.zen_browser.zen
```

Remove the `native-messaging-proxy` line from `user.js` and reset that preference in `about:config`.

## Unlock after a reboot

By default Desktop needs your master password once after each start. To use your fingerprint straight away, open **File → Settings → Security** in Desktop, leave **Unlock with system authentication** enabled and clear **Require master password or PIN on app restart**.

On [Linux](https://github.com/bitwarden/clients/blob/desktop-v2026.11.2/apps/desktop/desktop_native/biometric/src/linux.rs), clearing it stores the vault's user key in the operating system's secret store. Other unsandboxed programs running as you may be able to retrieve it without a fingerprint. Check the box again to restore the default.

## Why not synchronized unlock

Bitwarden's [synchronized unlock](https://bitwarden.com/help/synchronized-unlock/) worked between Zen and Desktop on a local test server on 2026-12-23. The hosted service had its feature flag off, so the real account did not offer the setting.
