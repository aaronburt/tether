# Tether

End-to-end encrypted link between an Android phone and your desktops.

Milestone 1 is in progress. Nothing here is ready for use yet.

To work on the code, start with [AGENTS.md](AGENTS.md). The plans are in
[docs](docs/roadmap.md).

## Layout

| Folder | Holds |
| --- | --- |
| `core/` | Rust: keys, handshake (`Noise_IKpsk2_25519_ChaChaPoly_BLAKE2s`), messages, pairing strings |
| `server/` | The relay. [Install guide](server/README.md) |
| `desktop/` | The Windows app and its connection library. [Guide](desktop/README.md) |
| `android/` | The phone app. [Guide](android/README.md) |
| `agent/` | The Home Assistant app. [Guide](agent/README.md) |

## Releases

A merge into `main` builds the Windows `.exe` and `.msi`, the Android `.apk` and
the relay image. After the tests pass, each is released only if it changed since
its last release, including changes to `core/`. Each has its own `major.minor`
number (`desktop-v0.3`, `android-v0.5`, `relay-v0.2`). The minor number goes up by one per
release; the major number is `VERSION_MAJOR` in `.github/workflows/ci.yml`.

## Updating

| Part | How |
| --- | --- |
| Windows app | [Updates itself](desktop/README.md#updates) after you confirm |
| Android app | [Obtainium](android/README.md#automatic-updates) |
| Relay | `docker compose pull && docker compose up -d` ([guide](server/README.md#update)) |

## Test

```
cargo test
```
