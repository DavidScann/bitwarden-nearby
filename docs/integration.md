# Which unlock paths can work?

Reviewed official documentation and upstream source on 2026-12-22. These findings describe documented behavior and the upstream main branch. See the [Zen trial record](zen.md) for the local package checks. Android provider and phone capabilities remain unverified.

## Start with the locked extension

A [login](https://bitwarden.com/help/understand-log-in-vs-unlock/) establishes access and downloads the encrypted vault. A lock leaves the account signed in and the encrypted vault local. Unlocking requires access to its decryption key. A standalone approval cannot supply that key. A timeout configured to log out would change the task.

| Route | What it can do |
| --- | --- |
| [Log in with device](https://bitwarden.com/help/log-in-with-device/) | A signed-in app can approve a new login. The matching fingerprint phrase is a comparison string. This flow starts on the login screen and does not handle a locked session. |
| [Unlock with Passkey](https://bitwarden.com/help/login-with-passkeys/) | Bitwarden supports unlock from the lock screen in Chromium extensions and the web app. A passkey configured for vault encryption can provide decryption capability. No Desktop or third-party approval bridge is required. |
| [Synchronized unlock](https://bitwarden.com/help/synchronized-unlock/) | Signed-in clients on the same computer can share lock state. Desktop system authentication becomes available to a connected extension. The Android Bitwarden app does not participate. |
| [Master password or PIN](https://bitwarden.com/help/unlock-with-pin/) | Keep the existing master password fallback in Bitwarden. A configured PIN is a separate local convenience option without phone approval. |

## Why the passkey route comes first

Bitwarden requires both the browser and the authenticator to support WebAuthn's PRF (pseudorandom function) extension for vault decryption. The particular passkey must have encryption enabled. A successful login, a passkey used only as a second factor, or a working QR scan does not establish this. Bitwarden directs Linux users to pop out the extension before trying a passkey. Account policies such as required SSO can limit eligibility.

[Google documents cross-device authentication in Chrome](https://developers.google.com/identity/passkeys/supported-environments) and a [QR and Bluetooth flow](https://developers.google.com/identity/passkeys/use-cases) with verification on the phone. Bluetooth helps check proximity. The authenticator performs user verification and the passkey operation. A provider may instead use a locally synced credential or offer a screen-lock PIN. These sources do not guarantee end-to-end PRF support, an automatic prompt, or fingerprint-only verification on this phone.

**Conclusion.** There is a supported Bitwarden feature worth testing without changing Linux authentication. No reviewed interface accepts the custom signature from this project as authorization to open the stock vault. A generic companion app cannot substitute for a WebAuthn authenticator. If the native feature meets the need, there is little reason to deploy a custom service.

## What Linux system authentication does

1. [Bitwarden's synchronized unlock guide](https://bitwarden.com/help/synchronized-unlock/) covers clients from 2026.11.1. The desktop app must be running and separately signed into the same account. The extension setting is **Synchronize unlock with desktop**. The browser may require permission for native communication. The guide lists Chrome, Edge and Firefox for desktop integration, excludes Linux Snap browsers and replaces the older extension biometric toggle. Verify the installed versions before assuming the UI matches.
2. [Bitwarden's biometrics guide](https://bitwarden.com/help/biometrics/) describes **Unlock with system authentication** in Desktop, a Linux Polkit agent and package-specific prerequisites. Its normal Linux flow requires a first conventional unlock after restart. The [desktop guide](https://bitwarden.com/help/getting-started-desktop/) also calls out Secret Service. The [packaging matrix](https://bitwarden.com/help/desktop-app-feature-support/) matters on EndeavourOS. No specific distribution package is assumed.
3. [Desktop's Linux implementation](https://github.com/bitwarden/clients/blob/main/apps/desktop/desktop_native/biometric/src/linux.rs) asks the system Polkit authority for permission to perform `com.bitwarden.Bitwarden.unlock`, allowing user interaction. The [shipped policy](https://github.com/bitwarden/clients/blob/main/apps/desktop/resources/com.bitwarden.desktop.policy) defaults to `auth_self` for active sessions and `no` for inactive and other sessions. The [Polkit manual](https://polkit.pages.freedesktop.org/polkit/polkit.8.html) explains that the session agent authenticates the session owner under that policy, using the system's native authentication mechanisms.
4. Polkit returns an authorization decision. Bitwarden itself manages the user key. The upstream code prefers an in-memory key and describes a separate opt-in persistent Secret Service path with weaker protection against same-user processes. Do not assume that option ships in a particular release. This project leaves restart behavior, key storage and policy untouched.

The action ID scopes what Desktop requests. It supplies no documented phone enrollment or approval interface. Upstream explicitly assumes the policy check actually verifies the user. Replacing that check with automatic success would undermine the design. There is no Polkit rule, PAM modification, substitute native host, password injection or privileged helper in this project.

Synchronized unlock can unlock other connected clients for that account too. Desktop controls the connected timeout when linked, including the option to lock on system lock. Check that wider scope before treating it as an extension-only feature.

## Device checks for a later, separately authorized trial

Use an isolated profile and disposable test account. No account was created or changed for this prototype.

- Record the exact Linux browser and extension versions, package type, Android version and passkey provider. Check the extension's locked state separately from a fresh login.
- For Chromium, check that a test passkey shows encryption enabled. Pop out the extension, lock it and look for **Unlock with Passkey**. Select the phone explicitly. Record whether QR is required, whether the phone is actually prompted, which verification methods are offered and whether the locked vault opens without another secret.
- Repeat after re-locking. Cancel, leave the phone unavailable and turn down the request. Confirm the test vault stays locked, the built-in master password still works and no connected client unexpectedly unlocks. Distinguish a locally synced passkey from verification on the phone.
- Separately, if Desktop is already configured in the test environment, verify the standard Linux prompt, cancellation, restart behavior and lock propagation. Stop if system changes would be required. A successful desktop prompt proves only the stock Linux path.
