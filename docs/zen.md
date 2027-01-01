# Zen setup

The Zen Flatpak cannot see the native messaging manifest that Bitwarden Desktop writes, so its Bitwarden extension cannot reach Desktop on its own. [xdg-native-messaging-proxy](https://github.com/flatpak/xdg-native-messaging-proxy) bridges the sandbox. This setup was used with Zen 1.26b, Bitwarden Desktop 2026.11.2 and proxy 0.1.0.

Granting Zen access to the proxy lets it start any native messaging host the proxy can see. The service below limits that to `~/.mozilla/native-messaging-hosts`, so anything else placed there also becomes reachable from Zen.

## 1. Bitwarden Desktop

Install `com.bitwarden.desktop` from Flathub and sign in. The Flatpak cannot install its Polkit policy on the host, so put Bitwarden's [`com.bitwarden.Bitwarden.policy`](https://bitwarden.com/help/biometrics/) in `/usr/share/polkit-1/actions/`.

In **File → Settings**, enable **Unlock with system authentication** and browser integration. Desktop offers system authentication only when a secret store is reachable through the desktop portal.

## 2. Proxy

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
Description=Native messaging proxy for Zen Flatpak (Bitwarden host only)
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

## 3. Zen

```sh
flatpak override --user --talk-name=org.freedesktop.NativeMessagingProxy app.zen_browser.zen
```

Add this line to `user.js` in your Zen profile, then restart Zen:

```js
user_pref("widget.use-xdg-desktop-portal.native-messaging-proxy", 1);
```

In the Bitwarden extension, open **Settings → Account security** and enable **Unlock with biometrics**. Next, [set up the phone](phone.md#install-pair-remove).

## Unlock after a reboot

By default Desktop needs your master password once after each start. To use your fingerprint straight away, open **File → Settings → Security** in Desktop, leave **Unlock with system authentication** enabled and clear **Require master password or PIN on app restart**.

On [Linux](https://github.com/bitwarden/clients/blob/desktop-v2026.11.2/apps/desktop/desktop_native/biometric/src/linux.rs), clearing it stores the vault's user key in the operating system's secret store. Other unsandboxed programs running as you may be able to retrieve it without a fingerprint. Check the box again to restore the default.

## Why not synchronized unlock

Bitwarden's [synchronized unlock](https://bitwarden.com/help/synchronized-unlock/) worked between Zen and Desktop on a local test server on 2026-12-23. The hosted service had its feature flag off, so the real account did not offer the setting.

## Undo

```sh
systemctl --user disable --now bitwarden-nearby-proxy.service
rm ~/.config/systemd/user/bitwarden-nearby-proxy.service
rm ~/.local/share/dbus-1/services/org.freedesktop.NativeMessagingProxy.service
rm ~/.local/lib/bitwarden-nearby/xdg-native-messaging-proxy
flatpak override --user --no-talk-name=org.freedesktop.NativeMessagingProxy app.zen_browser.zen
flatpak uninstall --user com.bitwarden.desktop
sudo rm /usr/share/polkit-1/actions/com.bitwarden.Bitwarden.policy
```

Remove the `native-messaging-proxy` line from `user.js` and reset that preference in `about:config`.
