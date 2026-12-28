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

## Test

```
cargo test
```
