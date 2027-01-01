# Phone approval

Use a fingerprint on the paired Android phone or enter the Bitwarden master password in Bitwarden. An unavailable phone, refusal, timeout or helper error leaves the vault locked.

```
Browser → Bitwarden Desktop → Polkit → rule for one action → nearbyd ask → nearbyd serve ⇄ Bluetooth or Wi-Fi ⇄ phone
```

## Pieces

| Piece | Role |
| --- | --- |
| [Polkit rule](../packaging/10-bitwarden-nearby.rules) | Handles only `com.bitwarden.Bitwarden.unlock` for one Linux user. Requires an active local session and a successful helper exit. All other actions and users keep their existing policy. |
| [nearbyd](../nearbyd/src) | The helper and a service under its own systemd account. Holds the computer's key and the paired phone's public keys, which your own programs cannot read or replace. |
| [Android app](../android) | Connects to the paired computer, shows requests and signs approvals. No Bluetooth scan or location permission. It holds the Internet permission for Wi-Fi mode and opens no network connection in Bluetooth mode. |

PAM is not involved, so sudo, login and other admin prompts are unaffected.

## Fingerprint and master password only

- In your browser, open the Bitwarden extension → **Settings → Account security**. Enable **Unlock with biometrics** and disable **Unlock with PIN**. In Desktop, open **File → Settings → Security**, enable **Unlock with system authentication** and disable **Unlock with PIN**. Bitwarden controls these settings separately in each client.
- Both enrollment and approval use the [fingerprint sensor](../android/app/src/main/kotlin/local/nearby/approve/Fingerprint.kt) with a Keystore signature operation. Android's [strong biometric category](https://developer.android.com/reference/android/hardware/biometrics/BiometricManager.Authenticators#BIOMETRIC_STRONG) can include face recognition. Nearby uses the deprecated FingerprintManager API because it specifically requests fingerprint. If that API is unavailable or fails, use the master password. There is no retry with face or a device credential.
- To update only the rule, run `sudo packaging/install.sh rule "$USER"` to update the rule alone. [Polkit](https://polkit.pages.freedesktop.org/polkit/polkit.8.html) returns a denial for the configured user if the helper fails. Bitwarden may show an authentication error. Dismiss it and select the master password in Bitwarden. Removing the rule restores the host's default system password policy.
- This controls the normal unlock prompts. Allowing [first unlock after reboot](browser.md#unlock-after-a-reboot) stores a key in the OS secret store. Programs running as your user may still be able to access that key. To avoid persistent storage, require a master password on app restart.

## Protocol

The computer is installed for one transport.

- **Bluetooth** (default). The [BlueZ profile](../nearbyd/src/bluetooth.rs) registers a Bluetooth Classic RFCOMM server with the [system Bluetooth service](https://bluez.readthedocs.io/en/latest/profile-api/), which requires pairing and authorization. No TCP listener is opened.
- **Wi-Fi.** The service listens on TCP port 47823, and systemd and firewalld limit it to your subnet. The phone connects only over Wi-Fi, never mobile data.

The two devices exchange JSON lines. Every signed message starts with a purpose tag and has length-prefixed fields. [Rust](../nearbyd/tests/vectors.rs) and [Kotlin](../android/app/src/test/kotlin/local/nearby/approve/ProtocolTest.kt) check the same test vector.

1. **Pair.** Root starts pairing and gets a link holding the computer's public key and a one-time secret, valid for three minutes. The phone creates two P-256 keys in its keystore and proves it has both, along with the secret. This needs a fingerprint.
2. **Connect.** Phone and computer sign each other's fresh nonces. The phone's link key does this without a fingerprint and cannot approve anything.
3. **Request.** The computer signs a random ID, its name, the user and the action, bound to this connection.
4. **Approve.** The approval key signs the same details. The app requests a fingerprint for each signature, and the Keystore requires strong biometric authorization on every use. Enrollment changes can invalidate the key.

Polkit stops helpers after 10 seconds, so the service answers within 8.5. It gives up after 2.5 seconds if the phone does not confirm receipt. A request stays on the phone for 30 seconds. Approving it late counts for the next unlock attempt only, inside those 30 seconds. After four requests without an approval in two minutes, the phone is left alone.

## Limits

- **One phone at a time.** Pairing another phone replaces the current one.
- **Trying again within 30 seconds does not wake the phone again.** It reuses the request already on the phone.
- **Do Not Disturb silences requests.** Opening the app shows a waiting request. **Allow during Do Not Disturb** in the app opens the Android setting that lets them through.
- **Polkit waits during a request.** Other permission checks on the computer can pause for up to 8.5 seconds.
- **Messages are signed, not encrypted.** Over Bluetooth the radio link is encrypted. Over Wi-Fi, others on the network can read who is asking to unlock and when, though not forge or replay an approval. No vault data or password is sent. A pairing, device name or address does not establish identity or prove distance. The app checks the enrolled computer key, and the service still requires a signed approval.
- **A dropped connection drops the request.** After reconnecting, start a new unlock. Bluetooth mode needs Android's [Nearby devices permission](https://developer.android.com/develop/connectivity/bluetooth/bt-permissions).
- **Wi-Fi needs both devices on the same network.** Guest and public networks often block devices from reaching each other. Anyone on your subnet can connect to the port and use up its 16 slots.
- **A program running as you can raise a request.** It gains nothing from an approval, but the phone cannot tell who asked. Approve only what you just started.
- A compromised root account or phone is out of scope.

## Install, pair, remove

Set up [your browser and Bitwarden Desktop](browser.md) first. The PC needs systemd, libdbus and pkg-config, plus BlueZ for Bluetooth. For Bluetooth, pair the devices in Bluetooth settings before starting. Build the app with JDK 17 using `./gradlew assembleRelease` in `android`. Install the signed APK. It is signed with this machine's `~/.android/debug.keystore`. Back that file up, because Android only updates the app in place with the same key, and reinstalling means pairing again.

```sh
cargo build --release --locked -p nearbyd
sudo packaging/install.sh install "$USER"
sudo /usr/local/lib/bitwarden-nearby/nearbyd pair "$USER"
```

For Wi-Fi, give your own subnet to the install command instead:

```sh
sudo packaging/install.sh install "$USER" wifi 192.168.1.0/24
```

The link then holds the computer's address and `.local` name. If it picked the wrong address, for example a VPN's, run `pair "$USER" ADDRESS`. Without firewalld, allow TCP port 47823 from the subnet yourself. Run `install` again to switch transports, then pair again.

Open the pairing link on the phone, for example with `adb shell "am start -a android.intent.action.VIEW -d 'LINK'"` over USB debugging. With Bluetooth, choose the paired computer. Approve the fingerprint prompt and allow notifications. Treat the link as a password until it expires. To revoke approval, run `sudo /usr/local/lib/bitwarden-nearby/nearbyd unpair` and unpair inside Nearby Approve. To uninstall the PC service and delete its keys, run `sudo packaging/install.sh remove`.

## Keep media audio on the phone

On a Pixel, open [Settings → Connected devices](https://support.google.com/pixelphone/answer/7334382?hl=en), tap the gear beside the computer and turn off **Media audio**. **Phone calls** has its own switch. Neither is needed for Nearby. Leave the devices paired.

On a dual-boot computer the phone may show the name from the other operating system. Compare the last four digits of the Bluetooth address shown by `bluetoothctl show` with those in the device picker. The phone can share its audio preference across boots for that pairing.

## Verification

Run `node tests/polkit.test.cjs` and `cargo test --workspace --locked` from the repository root, then `./gradlew testReleaseUnitTest` from `android`. The protocol tests use local sockets. A live check needs a phone. Verify that turning off the chosen transport leaves the vault locked without a Linux password prompt. Repeat with a refusal and a timeout. Verify that the master password option remains available.
