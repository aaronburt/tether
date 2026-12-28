# Tether for Android

## Install

Every pull request and merge builds an APK. Open the latest run under the
repository's Actions tab, download `tether-apk` and install it. These are debug
builds: each run signs with a new key, so remove the old app before installing a
newer one.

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
