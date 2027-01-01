# Bitwarden Nearby

Unlock the Bitwarden extension in Zen with a fingerprint on your Android phone over Bluetooth. Wi-Fi is not required.

Leave **Bitwarden Desktop** running in the background. By default, [Bitwarden on Linux](https://bitwarden.com/help/biometrics/) requires one unlock in Desktop with your master password or PIN each time Desktop starts. To use a fingerprint for that first unlock too, see [Unlock after a reboot](docs/zen.md#unlock-after-a-reboot).

1. In Zen, lock the vault and choose **Unlock with biometrics**.
2. The paired phone shows "Unlock Bitwarden on your-pc?".
3. Touch the fingerprint sensor and Zen unlocks.

If the phone is offline, you decline or the request times out, system authentication fails. Use your **Bitwarden master password** in Zen. The Nearby rule prevents a Linux password prompt for this account's Bitwarden unlock action. To keep only these two choices, turn off **Unlock with PIN** in both Desktop and the extension. See [Fingerprint and master password only](docs/phone.md#fingerprint-and-master-password-only).

**Status:** in use on EndeavourOS with the Zen Flatpak, Bitwarden Desktop 2026.11.2 and a Pixel 6a since 2026-12-23. A Pixel 9 Pro XL has since replaced the Pixel 6a. If you're upgrading from Wi-Fi, [keep your existing approval keys](docs/phone.md#upgrade-from-wi-fi).

| Read | For |
| --- | --- |
| [Phone approval](docs/phone.md) | How it works, limits, install, pair and remove |
| [Zen setup](docs/zen.md) | Connecting the Zen Flatpak to Bitwarden Desktop, what was installed and how to undo it |
| [Integration research](docs/integration.md) | Other routes and why they were not used |
| [Threat model](docs/design.md) | The original simulation, its risks and the roadmap |

Bitwarden's own synchronized unlock worked on a local test server, but its setting is missing from the real account, so this uses the biometric unlock route instead.

## Try the offline Rust simulation

The simulator has no browser integration, radio access, networking, system authentication or persistent key storage. Never type a password into it.

Use a Rust toolchain supporting edition 2024. From this directory, run the scripted demo or start a single interactive request.

```sh
cargo run --locked -- demo
cargo run --locked
```

Cargo may download dependencies on the first build. Add `--offline` before the argument separator if they are already cached.

In the interactive run, starting the program represents clicking unlock in the browser. The simulated phone is already discoverable. Type `approve` to stand in for a successful fingerprint check, or `deny` to refuse. Enter alone, an unknown response, end of input or a 30-second timeout leaves the vault locked. A successful run changes only in-memory dummy state, then exits. The process exit code reports CLI execution, never authorization.

The scripted demo runs instantly with a simulated clock.

| Event | Expected dummy state |
| --- | --- |
| Phone denies | Locked |
| Approval arrives exactly at the deadline | Locked |
| Fresh approval arrives immediately | Unlocked |
| Same approval arrives after re-lock | Locked |

## Verify

```sh
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```

[Approval logic](src/approval.rs) and [tests](src/approval/tests.rs) cover the single-use request, signature checks and expiry. The phone and desktop live in one process. The signature is real, the fingerprint check and discovery are simulated, and the dummy vault contains no encrypted data. See the [threat model and roadmap](docs/design.md) for the limits of this experiment.
