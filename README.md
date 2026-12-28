# Tether

End-to-end encrypted link between an Android phone and your desktops.

Milestone 1 is in progress. Nothing here is ready for use yet.

## Layout

| Folder | Holds |
| --- | --- |
| `core/` | Rust: keys, handshake (`Noise_IKpsk2_25519_ChaChaPoly_BLAKE2s`), messages, pairing strings |
| `server/` | The relay. [Install guide](server/README.md) |
| `desktop/` | The Windows app and its connection library. [Guide](desktop/README.md) |
| `android/` | For now, a throwaway app that checks the core runs on a phone |

The Android app is still the check app.

## Test

```
cargo test
```

## Build the Android check app

Needs the Android SDK (`ANDROID_HOME`) with platform 37 and NDK 29.0.14206865,
plus `rustup target add aarch64-linux-android x86_64-linux-android` and
`cargo install cargo-ndk`.

```
cd android && ./gradlew assembleDebug
```

The app shows **PASS** if Kotlin reached the Rust core and an encrypted round
trip worked on the phone. It asks for no permissions.
