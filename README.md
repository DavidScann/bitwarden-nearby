# Bitwarden Nearby for Linux

> **Unmaintained.** Shared as is, with no updates, support or security fixes. It handles vault unlocking and has not had an independent security review, so read the code before you use it.

Unlock the Bitwarden extension in your browser with a fingerprint on your Android phone, over Bluetooth or your Wi-Fi network.

1. In your browser, lock the Bitwarden vault and choose **Unlock with biometrics**.
2. The paired phone shows "Unlock Bitwarden on your-pc?".
3. Touch the fingerprint sensor and the extension unlocks.

If the phone is offline, you decline or the request times out, system authentication fails and no Linux password prompt appears. Use your **Bitwarden master password** in the extension instead. To keep only these two choices, turn off **Unlock with PIN** in both Desktop and the extension.

Leave **Bitwarden Desktop** running in the background. By default it needs your master password once each time it starts. See [Unlock after a reboot](docs/browser.md#unlock-after-a-reboot).

I've made this for myself and myself only, tailored for my setup: EndeavourOS (Arch), Zen Browser/Firefox, and Android. You are free to fork and do whatever you want with my project. This project is unaffiliated with Bitwarden.

## Requirements

- Linux with Polkit and systemd
- Bitwarden Desktop, with its extension in a Firefox or Chromium based browser
- Android 12 or newer with a fingerprint sensor
- Bluetooth on both devices, or both on the same network

Only my own setup has been tried: the Zen Flatpak, Bitwarden Desktop 2026.11.2 from Flathub and a Pixel 9 Pro XL, mostly over Bluetooth. Over Wi-Fi, pairing, approving and refusing were checked once.

## Setup

On Arch with the Zen Flatpak, follow the [quick install](docs/install.md) using the [release downloads](https://github.com/DavidScann/bitwarden-nearby/releases). To build from source:

1. [Connect your browser to Bitwarden Desktop](docs/browser.md).
2. [Install the PC service and Android app, then pair](docs/phone.md#install-pair-remove).

[Phone approval](docs/phone.md) also covers how it works, the protocol and its limits.

## Layout

| Path | Contents |
| --- | --- |
| [nearbyd](nearbyd) | PC service and Polkit helper (Rust) |
| [android](android) | Nearby Approve app (Kotlin) |
| [packaging](packaging) | Installer, systemd unit and Polkit rule |
| [tests](tests) | Polkit rule tests |

## Test

```sh
node tests/polkit.test.cjs
cargo fmt --all --check
cargo clippy --workspace --locked --all-targets -- -D warnings
cargo test --workspace --locked
(cd android && ./gradlew testReleaseUnitTest lintRelease assembleRelease)
```
