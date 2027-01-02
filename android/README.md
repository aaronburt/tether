# Tether for Android

## Install

Download `tether-<version>.apk` from the newest `Tether for Android` entry under
the repository's Releases, and install it. A newer release installs over an
older one, and Android refuses an update signed with a different key.

## Automatic updates

Use [Obtainium](https://github.com/ImranR98/Obtainium). Add an app with these
settings:

| Setting | Value |
| --- | --- |
| App source URL | `https://github.com/aaronburt/tether` |
| Filter release titles by regex | `^Tether for Android` |
| Version regex | `android-v(.+)` |
| Match group | `$1` |

The title filter matters: the Windows app and the relay are released from the
same repository.

Pull requests also build a debug APK (`tether-apk` on the Actions run). Each of
those is signed with a new key, so remove the installed app before using one.

## Release signing

Android releases are only published once these two repository secrets exist.
Make the key once and keep a copy somewhere safe: an app signed with a different
key cannot update an installed one.

```
keytool -genkeypair -keystore tether.keystore -storetype PKCS12 -alias tether -keyalg RSA -keysize 4096 -validity 10000 -dname CN=Tether
base64 -w0 tether.keystore | gh secret set ANDROID_KEYSTORE_BASE64
gh secret set ANDROID_KEYSTORE_PASSWORD
```

In PowerShell, replace the second line with
`[Convert]::ToBase64String([IO.File]::ReadAllBytes("$PWD\tether.keystore")) | gh secret set ANDROID_KEYSTORE_BASE64`.

## Set up

1. Allow notification access. On Android 13 and later, Android may first need
   "Allow restricted settings" from the menu on the app's info page.
2. Let Tether ignore battery optimisation, so the link survives with the screen off.
3. Scan the code your desktop shows.
   If the relay or PC has an address in your local network, Android 17 and later
   asks to find nearby devices. Allow it, or Tether cannot connect to it. The code
   can also come from a PC
   [without a relay](../docs/using-windows.md#connect-without-a-relay-testing).
4. Open "Apps to mirror" and pick apps, or switch on "All apps". Nothing is
   forwarded until you do.
5. Press "Send test notification" on the main screen. It goes through the relay
   to each connected desktop.

Ongoing notifications, such as media players, are skipped. So is work in
progress, such as a backup or download with an unfinished progress bar; what the
app posts when it finishes is sent. Silent notifications
wait 5 seconds and are sent only if they are still there, so brief ones such as
Home Assistant's "Updating sensors" stay on the phone. Notifications that make a
sound or vibrate are sent at once.

The PC shows each app's icon. It needs a Windows app that is new enough to ask
for icons; an older one still receives the notifications.

## Phone status

While connected, Tether automatically shares the device name, battery level,
charging state and network type with each paired PC that supports the status
panel. The name comes from Android's device settings and falls back to the
phone model. Tether uses Android's battery and network updates without any
new permissions. Wi-Fi names, carriers and network addresses stay on the phone.

## Replies

**Allow replies from PCs** is off by default. Turn it on to let paired PCs
answer notifications that have their own reply button, such as most messaging
apps. Tether types the text into that button for you, using notification
access and no new permission.

## Sensitive notifications

Android 15 and later hide sign-in codes and some other text from apps that read
notifications, so your PCs see a placeholder. **Show sensitive notifications**
lets the real text through. It is off by default and warns before it turns on,
because the text then reaches every paired PC and service. The switch is only
shown on Android 15 and later.

It needs [Shizuku](https://shizuku.rikka.app/):

1. Install Shizuku and start it, following its setup guide. Without root, this
   uses wireless debugging.
2. Open **Dangerous** at the end of the main screen, turn on
   **Show sensitive notifications** and allow Tether in Shizuku's
   prompt.

Shizuku only has to run while you change the switch. The setting stays after
Shizuku stops and after a restart. With a computer and `adb` you can do the same
without Shizuku, then turn notification access for Tether off and on again:

```
adb shell cmd appops set dev.tether.app RECEIVE_SENSITIVE_NOTIFICATIONS allow
```

## Media controls

**Allow media controls** is off by default. Turn it on to share playback
details and artwork from any player with all compatible paired PCs. This
uses notification access and works independently of **Apps to mirror**.
Media notifications stay out of the mirrored notification list.

Tether uses Android's highest-priority playing session and falls back to a
paused player. Each PC can use supported playback controls and adjust the
player's volume, including a remote output when supported. While the phone's
sound plays on a PC, no PC can change the phone's own volume. Turn off the
switch to remove the player and stop accepting commands.

## Recent photos

**Share recent photos** is off by default and applies to every paired PC. Android
asks for photo access when you turn it on. On Android 14 and later you can allow
all photos or only the ones you pick. A PC can then see previews of your latest
48 pictures and fetch the ones you open there. Videos are not shared.

## Incoming calls

**Allow call control** is off by default. Turning it on asks for the Phone
permissions, and for call log and contacts access so the PC can show the number
and name. Each paired PC can then silence or decline a ringing call.

For a call from an app such as WhatsApp, the PC shows the name from the app's call
notification if the app is picked under **Apps to mirror**, and "Unknown caller"
otherwise. Android does not let Tether decline these calls, so the PC shows no
**Decline** button for them.

## Ring the phone and find it

Both switches are on the main screen, off by default, and apply to every paired
PC.

- **Ring this phone** lets a PC play the alarm sound at full alarm volume. Stop
  it from the PC or the notification; it also stops after a minute.
- **Share location** sends the phone's position only when a PC asks. Android
  asks for location access and then for **Allow all the time**.

## Screen control

**Allow screen control** lets a PC that is watching the shared screen tap, swipe
and use Back, Home and Recents. It is off by default and needs Tether's
Accessibility access. On Android 13 and later, the
[Windows app](../windows/native/README.md#type-on-the-phone) can also type into the
text box that has the focus. Tether ignores all of it while one of its own screens
is visible, and it never reads the screen or the text box.

## Phone sound

**Share phone sound** plays the phone's music, videos and games on the PC too,
while its screen is shared. It is off by default and needs the
[native Windows app](../windows/native/README.md#hear-the-phone). Android asks for
permission to record audio, because that covers the sound of other apps. Tether
never uses the microphone.

The phone mutes its own media volume once the PC starts to play, so you don't hear
both, and turns it back on when sharing ends. Press volume up on the phone to hear
it too. If Tether is closed while sharing, the volume comes back when it next starts.
Calls, alarms and notification sounds are left out and still play on the phone.
Apps can refuse to be captured, and those stay silent on the PC.

### Play sound on a PC without the screen

Add the **Play sound on** tile to Quick Settings, where it sits above Android's media
player. To add it, open **Choose where sound plays** in Tether and tap **Add to Quick
Settings**, or on Android 12 and older edit the tiles yourself. Tap the tile and pick
**This phone** or a connected PC. It shows where sound plays.

Each time you pick a PC, Android asks to share your screen, because it has no
question for sound alone. Tether sends only the sound. You can lock the phone while it
plays. Picking **This phone**, or losing the PC for 15 seconds, brings the sound back.
The PC needs the newest [native Windows app](../windows/native/README.md#hear-the-phone).

## Links and text

To send from the phone, choose **Share** in any app, then **Tether**, then the PC.
To receive from your PCs, turn on **Receive links and text**. It is off by
default. What arrives is a notification with **Copy**, and **Open** for a web
address.

## Clipboard

Text you copy on one device can be pasted on the other. The PC needs the
[native Windows app](../windows/native/README.md#sync-the-clipboard) with **Sync
clipboard** on. Both switches here are off by default and apply to every paired PC.

- **Receive clipboard** lets text you copy on a PC replace what is on this phone's
  clipboard. Android 13 and later show it in their own small preview.
- **Share clipboard**, in **Dangerous** at the end of the main screen, sends text
  you copy on the phone. Android lets only the app on screen read the clipboard, so
  this needs [Shizuku](https://shizuku.rikka.app/), which has to keep running.
  Without root, start Shizuku again after each restart of the phone. Sharing then
  carries on by itself.

Tether skips what an app marks as sensitive, as most password managers do. An app
that does not mark its passwords gives them away to your PCs, so leave
**Share clipboard** off if you copy from one. Pictures, files and text over 45 KB
are not sent.

Android 12 and later say "Shell pasted from your clipboard" each time you copy
while sharing is on. To hide it for all apps, turn off **Show clipboard access**
in Android's privacy settings.

## Files

To send from the phone, choose **Share** on one or more files in any app, then
**Tether**, then the PC. They land in the PC's Downloads. The PC needs the
[native Windows app](../windows/native/README.md).

To receive from your PCs, turn on **Receive files**. It is off by default. Files
are saved in Downloads and a notification opens each one.

A notification shows the progress and has **Cancel**. If the connection drops,
the file carries on where it stopped. Stopping Tether on either side ends it.

## Test notifications

**Debug**, near the end of the main screen, sends test notifications to your
connected PCs: a message you can answer, a sign-in code, long text, no title,
emoji and other scripts, ten at once, changing text, one that is taken back, a
silent one, and a brief and an unfinished one that should stay on the phone. Each
is a real Android notification, so it takes the same path as any app's and also
shows on the phone. They are sent whatever is chosen under **Apps to mirror**. No
other notification from Tether itself is.

## Credits

**Credits**, near the end of the main screen, lists the projects whose code the app
uses. Tap one for its licence and a link to its page.

## Build

Needs the Android SDK (`ANDROID_HOME`) with platform 37.2 and NDK 29.0.14206865,
plus `rustup target add aarch64-linux-android x86_64-linux-android` and
`cargo install cargo-ndk`.

```
cd android && ./gradlew assembleDebug
```
