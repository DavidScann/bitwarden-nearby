# Bitwarden Nearby for Linux

> **Unmaintained.** Shared as is, with no updates, support or security fixes. It handles vault unlocking and has not had an independent security review, so read the code before you use it.

Unlock the Bitwarden extension in your browser with a fingerprint on your Android phone over Bluetooth.

1. In Zen, lock the vault and choose **Unlock with biometrics**.
2. The paired phone shows "Unlock Bitwarden on your-pc?".
3. Touch the fingerprint sensor and Zen unlocks.

If the phone is offline, you decline or the request times out, system authentication fails and no Linux password prompt appears. Use your **Bitwarden master password** in Zen instead. To keep only these two choices, turn off **Unlock with PIN** in both Desktop and the extension.

Leave **Bitwarden Desktop** running in the background. By default it needs your master password once each time it starts. See [Unlock after a reboot](docs/zen.md#unlock-after-a-reboot).

I've made this for myself and myself only, tailored for my setup: EndeavourOS (Arch), Zen Browser/Firefox, and Android. You are free to fork and do whatever you want with my project. This project is unaffiliated with Bitwarden.

## Setup

1. [Connect Zen to Bitwarden Desktop](docs/zen.md).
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
