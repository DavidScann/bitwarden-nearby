# Quick install

For Arch or EndeavourOS on x86_64, the Zen Flatpak and an Android 12 or newer phone with a fingerprint sensor. Nothing here is maintained, and the builds have not been independently reviewed. For other setups, build from source with the [browser](https://github.com/DavidScann/bitwarden-nearby/blob/main/docs/browser.md) and [phone](https://github.com/DavidScann/bitwarden-nearby/blob/main/docs/phone.md) guides.

Download these from the [releases page](https://github.com/DavidScann/bitwarden-nearby/releases) into one folder, then check and unpack them:

```sh
sha256sum -c SHA256SUMS
tar -xzf nearby-linux-x86_64.tar.gz
cd nearby-linux-x86_64
```

## 1. Bitwarden Desktop and Zen

```sh
sudo pacman -S --needed git meson ninja glib2-devel libdex json-glib android-tools
flatpak install flathub com.bitwarden.desktop
```

Add the Bitwarden extension to Zen, and sign in to it and to Bitwarden Desktop. In **File → Settings**, enable **Unlock with system authentication** and browser integration. Add Bitwarden's Polkit policy by following [their Linux instructions](https://bitwarden.com/help/biometrics/).

Zen's Flatpak needs a bridge to reach Desktop. It lets Zen start any native messaging host listed in `~/.mozilla/native-messaging-hosts`. Build it and install the two service files from the download:

```sh
git clone https://github.com/flatpak/xdg-native-messaging-proxy
git -C xdg-native-messaging-proxy checkout 6f23def6ceea1338697dab9cc31f91722c24a4f7
meson setup xdg-native-messaging-proxy/build xdg-native-messaging-proxy
meson compile -C xdg-native-messaging-proxy/build
install -D xdg-native-messaging-proxy/build/src/xdg-native-messaging-proxy \
    ~/.local/lib/bitwarden-nearby/xdg-native-messaging-proxy

install -Dm644 bridge/bitwarden-nearby-proxy.service \
    ~/.config/systemd/user/bitwarden-nearby-proxy.service
mkdir -p ~/.local/share/dbus-1/services
sed "s|@HOME@|$HOME|" bridge/org.freedesktop.NativeMessagingProxy.service \
    > ~/.local/share/dbus-1/services/org.freedesktop.NativeMessagingProxy.service
systemctl --user daemon-reload
systemctl --user enable --now bitwarden-nearby-proxy.service
flatpak override --user --talk-name=org.freedesktop.NativeMessagingProxy app.zen_browser.zen
```

In Zen, open `about:config`, set `widget.use-xdg-desktop-portal.native-messaging-proxy` to the number `1` and restart Zen. In the Bitwarden extension, enable **Settings → Account security → Unlock with biometrics**. Turn off **Unlock with PIN** there and in Desktop if you want only fingerprint or master password.

Lock the extension and choose **Unlock with biometrics**. It should ask for your Linux password. Do not continue until that works.

## 2. PC service

For Bluetooth, pair the phone and PC in their Bluetooth settings, then:

```sh
sudo ./install.sh install "$USER"
```

For Wi-Fi instead, with your own subnet:

```sh
sudo ./install.sh install "$USER" wifi 192.168.1.0/24
```

## 3. Phone

Enable **USB debugging** in Android's developer options, connect the phone, then:

```sh
adb install ../nearby-approve.apk
sudo /usr/local/lib/bitwarden-nearby/nearbyd pair "$USER"
```

The second command prints a link and waits three minutes. In another terminal, open it on the unlocked phone. Keep both sets of quotes:

```sh
adb shell "am start -a android.intent.action.VIEW -d 'PASTE_THE_LINK_HERE'"
```

On the phone, follow the prompts and use your fingerprint. Allow notifications. Turn USB debugging off again when you are done.

Lock the extension and choose **Unlock with biometrics**. Your phone now asks for your fingerprint.

## Remove

```sh
sudo ./install.sh remove
adb uninstall local.nearby.approve
```

To remove the bridge, see [Undo the bridge](https://github.com/DavidScann/bitwarden-nearby/blob/main/docs/browser.md#undo-the-bridge).
