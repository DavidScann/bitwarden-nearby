# Phone approval

Use a fingerprint on the paired Android phone or enter the Bitwarden master password in Bitwarden. An unavailable phone, refusal, timeout or helper error leaves the vault locked.

```
Zen → Bitwarden Desktop → Polkit → rule for one action → nearbyd ask → nearbyd serve ⇄ Bluetooth ⇄ phone
```

## Pieces

| Piece | Role |
| --- | --- |
| [Polkit rule](../packaging/10-bitwarden-nearby.rules) | Handles only `com.bitwarden.Bitwarden.unlock` for one Linux user. Requires an active local session and a successful helper exit. All other actions and users keep their existing policy. |
| [nearbyd](../nearbyd/src) | The helper and a service under its own systemd account. Holds the computer's key and the paired phone's public keys, which your own programs cannot read or replace. |
| [Android app](../android) | Connects to a computer chosen from Android's paired Bluetooth devices, shows requests and signs approvals. No Internet, Bluetooth scan or location permission. |

PAM is not involved, so sudo, login and other admin prompts are unaffected.

## Fingerprint and master password only

- In Zen, open the Bitwarden extension → **Settings → Account security**. Enable **Unlock with biometrics** and disable **Unlock with PIN**. In Desktop, open **File → Settings → Security**, enable **Unlock with system authentication** and disable **Unlock with PIN**. Bitwarden controls these settings separately in each client.
- Install Nearby Approve 0.3.0 or newer over the existing app. Both enrollment and approval use the [fingerprint sensor](../android/app/src/main/kotlin/local/nearby/approve/Fingerprint.kt) with a Keystore signature operation. Android's [strong biometric category](https://developer.android.com/reference/android/hardware/biometrics/BiometricManager.Authenticators#BIOMETRIC_STRONG) can include face recognition. Nearby uses the deprecated FingerprintManager API because it specifically requests fingerprint. If that API is unavailable or fails, use the master password. There is no retry with face or a device credential.
- For an existing Bluetooth installation, run `sudo packaging/install.sh rule "$USER"` to update the rule alone. [Polkit](https://polkit.pages.freedesktop.org/polkit/polkit.8.html) returns a denial for the configured user if the helper fails. Bitwarden may show an authentication error. Dismiss it and select the master password in Bitwarden. Removing the rule restores the host's default system password policy.
- This controls the normal unlock prompts. Allowing [first unlock after reboot](zen.md#unlock-after-a-reboot) stores a key in the OS secret store. Programs running as your user may still be able to access that key. To avoid persistent storage, require a master password on app restart.

## Protocol

The [BlueZ profile](../nearbyd/src/bluetooth.rs) registers a Bluetooth Classic RFCOMM server with the [system Bluetooth service](https://bluez.readthedocs.io/en/latest/profile-api/). BlueZ chooses a channel, requires pairing and authorization, and passes the connected socket over D-Bus. [Android](../android/app/src/main/kotlin/local/nearby/approve/Line.kt) opens a secure [RFCOMM connection](https://developer.android.com/develop/connectivity/bluetooth/connect-bluetooth-devices) using the same service UUID. No TCP listener or LAN fallback is used.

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
- **Bluetooth protects the radio link.** The application signs its messages but does not add a second layer of encryption. Bluetooth pairing, a device name and a radio connection do not establish identity for the approval protocol or prove distance. The app checks the enrolled computer key, and the service still requires a signed approval.
- **Bluetooth must be on at both ends.** If it disconnects, the current request is dropped. After reconnecting, start a new unlock. Android needs the [Nearby devices permission](https://developer.android.com/develop/connectivity/bluetooth/bt-permissions) to use a paired device.
- **A program running as you can raise a request.** It gains nothing from an approval, but the phone cannot tell who asked. Approve only what you just started.
- A compromised root account or phone is out of scope.

## Upgrade from Wi-Fi

1. Pair the phone and computer in Bluetooth settings. Confirm the matching code on both devices.
2. Build the service and update it in place. On machines that used the old installer with firewalld, supply the **original** subnet as the last argument to remove the old port 47823 rule. Omit that argument if you never installed the rule. The upgrade preserves the existing keys.

   ```sh
   cargo build --release --locked -p nearbyd
   sudo packaging/install.sh install "$USER" 192.168.0.0/24
   ```

3. Update the Android app in place with the same signing key. **Do not uninstall it or clear its data.** Open Nearby Approve → **Choose Bluetooth computer**, allow **Nearby devices**, and choose the paired computer. The app verifies the computer against its saved key. No new pairing link is needed.
4. Look for **Connected via Bluetooth** in the app. On Linux, check `sudo /usr/local/lib/bitwarden-nearby/nearbyd status`. If the connection fails, check `journalctl -b -u nearbyd.service` and confirm that the paired computer has authorized the Bluetooth service. You can change the selected device without deleting keys.

### Keep media audio on the phone

On a Pixel, open [Settings → Connected devices](https://support.google.com/pixelphone/answer/7334382?hl=en), tap the gear beside the computer and turn off **Media audio**. **Phone calls** has its own switch. Neither is needed for Nearby. Leave the devices paired.

On a dual-boot computer the phone may show the name from the other operating system. Compare the last four digits of the Bluetooth address shown by `bluetoothctl show` with those in the device picker. The phone can share its audio preference across boots for that pairing.

## Install, pair, remove

The PC needs BlueZ, systemd, libdbus and pkg-config. Pair the devices in Bluetooth settings before starting. Build the app with JDK 17 using `./gradlew assembleRelease` in `android`. Install the signed APK and keep its signing key for subsequent updates.

```sh
cargo build --release --locked -p nearbyd
sudo packaging/install.sh install "$USER"
sudo /usr/local/lib/bitwarden-nearby/nearbyd pair "$USER"
```

Open the pairing link on the phone. Choose the paired computer, approve the fingerprint prompt and allow notifications. Treat the link as a password until it expires. The Bluetooth version uses a v2 link without any network address. To revoke approval, run `sudo /usr/local/lib/bitwarden-nearby/nearbyd unpair` and unpair inside Nearby Approve. To uninstall the PC service and delete its keys, run `sudo packaging/install.sh remove`.

## Verification

Run `node tests/polkit.test.cjs` and `cargo test --workspace --locked` from the repository root, then `./gradlew testReleaseUnitTest` from `android`. The protocol tests use local socket pairs. A live Bluetooth check requires a physical adapter and paired phone. Verify that turning off Wi-Fi still allows a fingerprint approval and that turning off Bluetooth leaves the vault locked without a Linux password prompt. Repeat with a refusal and a timeout. Verify that the master password option remains available.

### Bluetooth version, 2027-01-01

The Pixel 9 Pro XL kept its approval keys through an in-place update to 0.2.0. The PC registered the RFCOMM profile, authenticated the phone and stayed connected when Media audio was turned off. The user confirmed a fingerprint unlocked the Zen extension. The old TCP listener and the runtime and permanent firewalld exceptions were gone. A first unlock after a full PC reboot is still untested.

### Previous Wi-Fi version, 2026-12-23

| Check | Result |
| --- | --- |
| Service over real sockets: replay, forged and altered approvals, wrong keys, pairing, rate limit, caller checks | 9 tests pass |
| Android 14 emulator with a simulated fingerprint: pair, approve while asleep and locked, wrong finger, late approval, refuse, reconnect | Passed |
| Installed service without a paired phone | Polkit still requires the password |
| Pixel 6a on Android 17: pair, then approve a Polkit check with a real fingerprint | Passed. The first prompt timed out, and the retry was approved after 3.3 seconds. |
| Pixel 9 Pro XL on Android 17: pair with a fingerprint, connect, wake from locked and show the prompt | Passed. It replaced the Pixel 6a. |
| Approving an unlock with the Pixel 9 Pro XL | Pending. The test prompts were not answered. |
| Other admin prompts with the phone paired | Still require the password |
| Unlocking everyday Zen with the phone | Passed, confirmed by the user |
