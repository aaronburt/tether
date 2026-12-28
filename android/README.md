# Tether for Android

## Install

Download `tether-<version>.apk` from the newest `Tether for Android` entry under
the repository's Releases, and install it. A newer release installs over an
older one.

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
4. On the Apps tab, pick apps or switch on "All apps except Tether".

Ongoing notifications, such as media players, are skipped.

## Build

Needs the Android SDK (`ANDROID_HOME`) with platform 37.2 and NDK 29.0.14206865,
plus `rustup target add aarch64-linux-android x86_64-linux-android` and
`cargo install cargo-ndk`.

```
cd android && ./gradlew assembleDebug
```
