# Tether

End-to-end encrypted link between an Android phone and your desktops.

Milestone 1 is in progress. Nothing here is ready for use yet.

## Layout

| Folder | Holds |
| --- | --- |
| `core/` | Rust: keys, handshake (`Noise_IKpsk2_25519_ChaChaPoly_BLAKE2s`), messages, pairing strings |
| `server/` | The relay. [Install guide](server/README.md) |
| `desktop/` | The Windows app and its connection library. [Guide](desktop/README.md) |
| `android/` | The phone app. [Guide](android/README.md) |

## Releases

A merge into `main` builds the Windows `.exe` and `.msi` and the Android `.apk`.
After the tests pass, an app is released only if it changed since its last
release, including changes to `core/`. Each app has its own `major.minor`
number (`desktop-v0.3`, `android-v0.5`). The minor number goes up by one per
release; the major number is `VERSION_MAJOR` in `.github/workflows/ci.yml`.

## Test

```
cargo test
```
