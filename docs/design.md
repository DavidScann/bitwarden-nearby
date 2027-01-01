# Threat model and roadmap

This covers the original offline simulation. The working system is described in [phone approval](phone.md).

## Current experiment

The user initiates an unlock on a fictional laptop. A simulated discovery result determines whether a request can start. The desktop already knows one simulated phone's public key. Discovery cannot add a key or open the dummy vault.

1. The desktop generates a 32-byte random challenge and records a deadline using its own monotonic clock. Only one request can be pending.
2. The console shows the same fixed action and host for both devices. Typing `approve` simulates successful verification. The phone signs the simulation version, action, challenge and decision using P-256 ECDSA with SHA-256. The software key is generated anew each run. This demo also signs denials for testing.
3. The desktop rejects unsolicited responses and responses at or beyond the 30-second deadline. A different challenge cannot replace or cancel the pending one. The first matching reply consumes it even if signature verification fails. Only a valid signed approval changes the in-memory state to unlocked.
4. Cancellation and re-locking clear outstanding requests. There is no cached approval. A new attempt needs a fresh challenge. The program has no way to receive or submit a Bitwarden credential.

The time limit is a prototype choice. Tests inject desktop timestamps so expiry is deterministic. The interactive path uses elapsed time and a real input timeout. It does not track Linux suspend or session changes. Signing untrusted data in the same process cannot prove physical presence or informed user consent. This is neither WebAuthn nor a vault key exchange.

## Risks and boundaries

Protect the master password, vault keys, approval key, intent of the user and integrity of the normal lock and fallback paths. The prototype has only a disposable approval key and dummy state. Trust in the local process and its input is assumed.

| Risk | Current behavior | Before any device trial beyond a local simulation |
| --- | --- | --- |
| Spoofed BLE discovery, signal relay, tracking | Discovery is a boolean hint. No radio is used. | Avoid stable public identifiers. Never accept address, RSSI, pairing or presence as consent or proof of distance. |
| Replay, delayed messages, tampering | Random challenge, local expiry, signed decision, one-use state and one trusted public key. | Bind both endpoints, action, account, session and protocol version to the authenticated exchange. Cancel on lock, suspend or disconnect. |
| Fake laptop, unsolicited prompt or approval fatigue | One fixed fictional laptop. The phone does not verify a requester. | Require explicit local initiation, authenticated enrollment and transport, recognizable context on both screens, cancellation and rate limits. |
| Lost phone or compromised key | Discard simulated trust on exit. No enrollment or revocation protocol. | Require per-operation verification and an independent revocation and re-pairing path. Denial must never require successful biometric authentication. |
| Compromised desktop or phone | Either side can be impersonated inside this program. A process with console access can type approval. | Treat endpoint compromise as outside this proof. Never provision a companion with a master password or vault key. |
| Radio outage, invalid reply or cancellation | Fail closed. A bad matching signature can cause denial of service. | Keep native password fallback available in Bitwarden. Never retry silently or fall back to passive unlock. |

## Roadmap and decision points

1. **Test the native option first.** Check the [Zen to Desktop connection](zen.md) first. Then use the [device checklist](integration.md#device-checks-for-a-later-separately-authorized-trial) in an isolated trial. The two-browser route moves initiation to Chromium and broadens the unlock scope. Success means the already locked extension opens after explicit verification on Android and stays locked on refusal. Record any extra QR step and whether fingerprint is actually required. A local PIN prompt alone misses the target.
2. **Android experiment, if still useful.** Keep dummy data. Prototype discovery on EndeavourOS with BlueZ and the expected `hci0` adapter after confirming hardware and permissions. Rust and Kotlin are provisional. Evaluate [Android Keystore](https://developer.android.com/privacy-and-security/keystore) with [BiometricPrompt and an auth-per-use signature operation](https://developer.android.com/identity/sign-in/biometric-auth). Verify strong biometric availability, enrollment changes, hardware protection, key invalidation, background restrictions and rejection on cancellation. Strong biometrics may include modalities other than fingerprint. Test denial as cancellation separately from the biometric-gated approval key.
3. **Integration gate.** A functioning phone signature still leaves the vault locked. Require a documented supported Bitwarden interface or an upstream design with security review before connecting custom approvals. If neither exists, keep the companion a simulation. Do not automate password entry, emulate Bitwarden's native host or alter system authentication.
4. **Galaxy Watch: dropped.** There is no watch to test with. If that changes, a tap or an unlocked watch alone must never replace the fingerprint approval.
5. **Optional walk-away lock.** First evaluate native timeout and lock-on-system-lock behavior. If a supported lock-only interface exists later, test sustained absence, false positives, radio failures, sleep and battery drain with dummy state. Returning to range must never unlock anything.
