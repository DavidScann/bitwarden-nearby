# Testing synchronized unlock with Zen

Keep the existing Zen Flatpak (`app.zen_browser.zen`) and its already signed-in extension on EndeavourOS. Chromium is a secondary browser for initiating **Unlock with Passkey**. A nearby Android phone would perform verification, then Bitwarden Desktop would share the unlocked state with Zen. This changes where the user starts the request and would unlock **every connected client for this account**.

[Bitwarden documents chained connections](https://bitwarden.com/help/synchronized-unlock/) on one computer with clients at version 2026.11.1 or newer. It names Chrome, Edge and Firefox for Desktop sync. Neither this exact combination of browsers nor propagation between two extensions through Desktop is confirmed. Firefox also lacks web-app sync in that matrix. Opening the web vault in Zen would not establish the proposed route.

## Local findings on 2026-12-22

| Check | Result |
| --- | --- |
| Zen | Flatpak 1.26b, a [Firefox-based browser](https://docs.zen-browser.app/user-manual/extensions). The installed Bitwarden 2026.11.2 extension bundle checks `isChromium()` in `isPrfUnlockAvailable` before offering unlock. It uses `com.8bit.bitwarden` for native messaging. |
| Desktop | No installation detected through pacman, Flatpak or PATH. Both local pacman repository listings offered 2026.3.1, below the sync requirement. Cached Flathub metadata listed 2026.11.1. |
| Zen connection | Zen's packaged native messaging code checks for a proxy or portal when configured to use them. The session bus exposed neither the WebExtensions portal nor the native messaging proxy. No Bitwarden host manifest was found in the checked paths. |
| Chromium | System Chromium 159.0.8154.107 reported both `hybridTransport` and `extension:prf` in a temporary headless profile. No Bitwarden package was found in the usual Chromium extension directories. |
| Android | No phone or real passkey tested. Linux lists `hci0`. Adapter presence says nothing about verification or proximity. |

Run `bash scripts/check-desktop.sh` from a normal graphical session to repeat the package, D-Bus and manifest checks. An inaccessible bus gives **unknown**. The script checks a few standard paths, skips browser profiles, never launches a messaging host and cannot detect every portable installation. It reports Zen's direct access to the two Firefox user manifest paths separately from whether the files exist. A manifest alone cannot prove communication.

[Mozilla's portal design](https://firefox-source-docs.mozilla.org/toolkit/components/extensions/webextensions/native-messaging-portal-design.html) explains the sandbox constraint. The [Flatpak native messaging proxy](https://github.com/flatpak/xdg-native-messaging-proxy) is another possible transport. [Bitwarden's Flathub manifest](https://github.com/flathub/com.bitwarden.desktop/blob/master/com.bitwarden.desktop.yaml) lists Chromium and Firefox host paths but omits Zen's Flatpak data directory. Treat the Zen connection as a likely blocker. Installing Desktop alone may leave it unresolved.

## Desktop trial on 2026-12-22

**Blocked before sign-in.** The Flathub installation reported Desktop 2026.11.2. It ran in a temporary home and virtual X display with network, keyring and Polkit access disabled. It reached the login screen and started its native messaging service. The temporary home contained test directories for the browser packages below.

| Browser location in the test home | Desktop created `com.8bit.bitwarden.json` | Visible inside Zen Flatpak 1.26b |
| --- | --- | --- |
| `.mozilla/native-messaging-hosts` | Yes | No |
| `.var/app/org.mozilla.firefox/.mozilla/native-messaging-hosts` | Yes | No |
| `.config/chromium/NativeMessagingHosts` | Yes | No |
| Zen's own app data | No | A control file in Zen's profile directory was visible |

Both Firefox manifests listed the installed Bitwarden extension ID. The Chromium manifest listed the official Chromium extension origin. A shell inside the installed Zen Flatpak checked the files directly. It could reach the file chooser portal but found no WebExtensions interface or running native messaging proxy. The regular user's Flatpak file-access check also reported both Firefox paths hidden.

This established a sandbox visibility problem. No signed-in extension handshake, lock propagation or phone operation was attempted.

## Proxy trial

The proxy needs both a host service and [permission to contact it over D-Bus](https://docs.flatpak.org/en/latest/sandbox-permissions.html#d-bus-access). The installed Zen Flatpak has no explicit session bus grant for `org.freedesktop.NativeMessagingProxy`. The [proxy maintainers](https://github.com/flatpak/xdg-native-messaging-proxy#readme) warn that granting access can expose other native messaging hosts. Installing the service alone would leave the permission issue unresolved.

On 2026-12-22 we built [xdg-native-messaging-proxy 0.1.0](https://github.com/flatpak/xdg-native-messaging-proxy/tree/6f23def6ceea1338697dab9cc31f91722c24a4f7) locally. Each trial used a private D-Bus session, temporary home, network-isolated Flatpaks and a single manifest directory selected via `XNMP_HOST_LOCATIONS`. No Flatpak overrides were saved. Desktop could not register autostart on the private bus.

| Test | Result |
| --- | --- |
| Ask for `com.8bit.bitwarden` with `gdbus` inside the Zen sandbox, no proxy permission | `ServiceUnknown` |
| Repeat with the one-run Flatpak option `--talk-name=org.freedesktop.NativeMessagingProxy` | Returned the real Desktop 2026.11.2 manifest with the Bitwarden Firefox extension ID |
| Zen 1.26b with that option, default preferences and a disposable extension | No echo and no proxy request observed |
| Repeat with `widget.use-xdg-desktop-portal.native-messaging-proxy` set to integer `1` in a fresh test profile | Zen fetched the test manifest, started the echo host, received a reply and acknowledged it |

The browser test uses its own extension ID and a dedicated echo host. It never launches Bitwarden's host. Zen logged `Invalid process ID: 0` during shutdown after the round trip succeeded. No trial process remained. A successful echo establishes the transport only.

### Repeat the isolated echo test

Use the system Zen Flatpak, Bash, Python 3, Flatpak, D-Bus and GLib's `gdbus`. For a local source build, use Meson, Ninja, a C compiler and development files for GLib, libdex and JSON-GLib. With the proxy source checked out at the revision above, run these commands from this repository, substituting the source path.

```sh
meson setup target/proxy /path/to/xdg-native-messaging-proxy
meson compile -C target/proxy
bash tests/zen/run.sh target/proxy/src/xdg-native-messaging-proxy
```

The [test runner](../tests/zen/run.sh) starts the proxy on a private bus and launches headless Zen with a disposable profile. It installs a temporary test extension through Marionette inside the isolated network namespace. The host records success only after receiving the extension's acknowledgement. The runner removes its scratch directory on exit.

**Isolation caveat.** Desktop requested autostart and background permission through the host session portal on first launch. Both trial entries were removed and checked. Use a separate graphical test session with its own portal for future Desktop launches. A temporary home and virtual display alone still share the session bus.

## Synchronized unlock trial

**Works between Zen Flatpak and Desktop on a local test server.** On 2026-12-23 the official Bitwarden extension 2026.11.2 in Zen Flatpak 1.26b and Bitwarden Desktop 2026.11.2 (Flathub) signed in to one empty disposable account. The server was Vaultwarden 1.38.0 on loopback with the `innovation-sprint-shared-unlock-part-2` feature flag on. Both ran on a private D-Bus and virtual display with a temporary home. Zen used the proxy permission and preference from the trial above.

| Step, with **Synchronize unlock with desktop** on in Zen | Zen | Desktop |
| --- | --- | --- |
| Lock Desktop | Locked | Locked |
| Unlock Desktop with the master password | Unlocked | Unlocked |
| Lock Zen | Extension reloaded and its tab closed; locked when reopened | Locked |
| Enter a wrong password in Desktop | Still locked | Still locked |
| Unlock Zen with the master password | Unlocked | Unlocked |
| Control: turn the setting off, then lock Desktop | Still unlocked | Locked |

Each step ran once. Chromium, a passkey, a phone and Bitwarden's hosted service were not part of this trial.

**Open blocker: the hosted feature flag.** The extension shares unlock state with no other client while that flag is off. On 2026-12-23 the public `/config` endpoints of `api.bitwarden.com` and `api.bitwarden.eu` (server 2026.11.4) both reported it as `false` for anonymous requests. The everyday signed-in extension in Zen confirmed it the same day: Settings → Account security offered **Unlock with biometrics** and **Unlock with PIN** but no **Synchronize unlock with desktop**. The synchronized route is unavailable on the real account until Bitwarden enables the flag.

Test setup notes:

- Desktop's native host exited before connecting because it did not recognize the temporary home. It read `/etc/passwd` and then tried only the cache path `com.bitwarden.desktop/s.bw`. The trial linked that path to Desktop's live socket. A normal home should not need this, but that is untested.
- Desktop ignored the test CA in the NSS databases. The trial pinned the one test server key with `--ignore-certificate-errors-spki-list`. Never use that switch for a real account.
- Locking closes the extension's own tabs. Keep another tab open or Zen may exit.

## System authentication route

**Works with the hosted feature flag off.** On 2026-12-23 the disposable account was tested again with the flag removed from the local server, matching the real account. Both clients were locked. **Unlock with biometrics** in Zen raised the desktop's Polkit prompt, the user entered the Linux password, and Zen unlocked in the same second that the KDE agent logged the authorization. This ran once. Cancelling and a wrong password were not tested.

Requirements found along the way:

- Bitwarden's Polkit policy must be installed on the host. The Flatpak cannot install it. The text comes from Desktop's own bundle and uses `auth_self` for the active session.
- Desktop shows **Unlock with system authentication** only when a secret store is reachable through the desktop portal.
- Ticking **Unlock with biometrics** in the extension saves a preference and does not check that Desktop is present.
- With **Require master password or PIN on app restart** on, which is the default, Desktop needs one normal unlock after each restart.

### Unlock after a reboot

To allow fingerprint unlock immediately after restarting Desktop, unlock the desktop app and open **File → Settings → Security**. Leave **Unlock with system authentication** enabled and clear **Require master password or PIN on app restart**. Some configurations omit “or PIN” from the label. The separate **Unlock with PIN** checkbox determines whether a PIN is set. Reopen Settings to confirm the box stays clear. Keep Desktop running when using Zen.

On [Linux in Desktop 2026.11.2](https://github.com/bitwarden/clients/blob/desktop-v2026.11.2/apps/desktop/desktop_native/biometric/src/linux.rs), clearing the box stores the vault's user key in the operating system's secret store. Other unsandboxed programs running as you may be able to retrieve it without a fingerprint. Check the box again to restore the default. This setting applies to a locked, signed-in account. Signing out still requires a new login.

### Installed on the everyday system on 2026-12-23

| Piece | Location |
| --- | --- |
| Bitwarden Desktop 2026.11.2 | Flathub, user installation. It registered its own autostart entry. |
| Polkit policy | `/usr/share/polkit-1/actions/com.bitwarden.Bitwarden.policy` |
| Proxy binary | `~/.local/lib/bitwarden-nearby/xdg-native-messaging-proxy` |
| Proxy service | `~/.config/systemd/user/bitwarden-nearby-proxy.service`, plus a D-Bus activation file in `~/.local/share/dbus-1/services` |
| Zen permission | Flatpak user override `--talk-name=org.freedesktop.NativeMessagingProxy` |
| Zen preference | One line at the end of `user.js` in the active profile |

The service limits the proxy to `~/.mozilla/native-messaging-hosts`, so any other host manifest placed there would also become reachable from Zen. In the real home, Desktop's native host connected and Zen's sandbox reached the proxy. The user then confirmed the unlock on the real account with the Linux password.

To undo it:

```sh
systemctl --user disable --now bitwarden-nearby-proxy.service
rm ~/.config/systemd/user/bitwarden-nearby-proxy.service
rm ~/.local/share/dbus-1/services/org.freedesktop.NativeMessagingProxy.service
rm ~/.local/lib/bitwarden-nearby/xdg-native-messaging-proxy
flatpak override --user --no-talk-name=org.freedesktop.NativeMessagingProxy app.zen_browser.zen
flatpak uninstall --user com.bitwarden.desktop
sudo rm /usr/share/polkit-1/actions/com.bitwarden.Bitwarden.policy
```

Then remove the added `native-messaging-proxy` line from the profile's `user.js` and reset that preference in `about:config`. Backups end in `.before-bitwarden-nearby`.

## Test the connections in order

The next trial adds the Chromium extension. It needs a disposable account in a separate graphical test session. Use the one-run proxy permission and test-profile preference above. Limit the proxy to the directory containing only Desktop's own Firefox manifest. Keep the regular Zen profile, live vault, PAM, Polkit and system authentication unchanged.

1. **Zen and Desktop.** Passed on the local test server, see above. Repeat against the hosted service once its feature flag is on. Use compatible versions of the official clients. Sign in to the same test account separately. In Zen check Settings → Account security → Synchronize unlock with desktop. If available, connect to the running Desktop client. Lock both, unlock Desktop with the test account's master password and observe Zen. Lock Zen and verify Desktop locks. Stop here if either direction fails. Record missing settings, permission prompts or errors without including user data.
2. **Chromium and Desktop.** Connect the Chromium extension to that same Desktop session. With all three locked, unlock Chromium using the test account's master password. Check Desktop and Zen separately. Re-lock from Zen and verify all three lock. Check the Desktop-controlled timeout. A pass here establishes propagation independently of Android.
3. **Phone.** Only after both links work, check the [Bitwarden passkey requirements](https://bitwarden.com/help/login-with-passkeys/) on the disposable account. Passkeys can also sign in and bypass two-step login. Use a test provider, confirm **Use for vault encryption**, and keep master-password fallback. On Linux pop out the locked Chromium extension. Choose **Unlock with Passkey** and select the phone explicitly.
4. **Repeat and refuse.** Start locked each time. Record QR use, where verification happened, whether fingerprint was required or a PIN was allowed, and the state of all three clients. Repeat after re-locking. Cancel on the phone, dismiss the browser prompt and try with the phone unavailable in separate runs. All clients must stay locked on each refusal. Verify password fallback separately. A synced desktop credential, a fresh sign-in or an already unlocked client invalidates the phone test.
5. **Clean up.** Remove the disposable account's test passkey in Bitwarden and its provider, disconnect the test clients and discard the isolated test profiles. Avoid sharing passkey identifiers, QR codes or vault data.

## Isolated phone check

This optional test can investigate Chromium independently of Desktop. It uses a separate **localhost** credential. It cannot establish Bitwarden compatibility, authorize anything or verify the identity of the phone. A browser or provider may restrict localhost. A negative result here alone cannot rule out a Bitwarden passkey.

From the repository root, serve only the static test directory on loopback.

```sh
python3 -m http.server 8765 --bind 127.0.0.1 --directory probe
```

Open [localhost in a fresh Chromium profile](http://localhost:8765/). The initial screen only queries [client capabilities](https://developer.mozilla.org/en-US/docs/Web/API/PublicKeyCredential/getClientCapabilities_static). **Create test passkey** will create a persistent credential, potentially synced by the provider. Use a disposable provider profile. Choose Android at all three prompts. Record how each request was approved. If the browser only offers a local credential, cancel.

The page requests a discoverable cross-platform passkey with user verification. It requests two [PRF evaluations](https://www.w3.org/TR/webauthn-3/#prf-extension) for that credential with a common random input and fresh challenges. It checks the presence and verification flags, rejects a reported platform authenticator and compares the 32-byte outputs in memory. Hybrid is a browser hint. The page cannot prove transport, distinguish fingerprint from PIN or verify signed assertions as a relying party would. It never sends the results to the server or writes them to browser storage.

Clear the session, delete the **Nearby test** passkey for **localhost** from the provider, close the tab and stop the server with Ctrl+C. Clearing the page alone does not delete the passkey.

### Automated check

With Python Playwright and system Chromium installed, run `python3 tests/test_probe.py -v`. The suite intercepts page requests in memory and uses Chromium's virtual WebAuthn authenticator with hybrid transport. It needs no server, Bitwarden account, Bluetooth or phone. These tests exercise the browser check only.
