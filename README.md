# Bitwarden Nearby

Can a nearby Android phone approve an unlock of an already signed-in Bitwarden browser extension on EndeavourOS?

**First candidate to test — Bitwarden's own [Unlock with Passkey](https://bitwarden.com/help/login-with-passkeys/).** A Chromium extension can unlock a locked vault with an encryption-enabled passkey. Whether the phone can perform that operation across devices and ask for a fingerprint on this setup is unverified. I found no supported way to feed a custom phone approval into the stock extension. See [integration findings and device checks](docs/integration.md).

This repository contains an independent **offline simulation**. Running it never unlocks Bitwarden. It has no browser integration, radio access, networking, system authentication or persistent key storage. Keep using the master password in Bitwarden as usual. Never type it into this program.

## Try it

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
