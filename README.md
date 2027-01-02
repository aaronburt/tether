<div align="center">

<img src="desktop/app/icons/icon.svg" width="96" alt="">

# Tether

**Your Android phone on your Windows PC, end-to-end encrypted, through a relay you host.**

[![CI](https://github.com/aaronburt/tether/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/aaronburt/tether/actions/workflows/ci.yml)

[Get started](#get-started) · [Features](#features) · [Security](#security) · [Docs](#documentation) · [Releases](https://github.com/aaronburt/tether/releases)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/notifications-dark.png">
  <img src="docs/images/notifications-light.png" width="860" alt="Tether for Windows showing phone notifications grouped by app">
</picture>

</div>

Tether shows your phone's notifications and calls on your PC, finds the phone
when you lose it, and puts its screen on your desktop. Everything travels through
a small server that you run and that cannot read any of it.

## Features

| Feature | What you can do | Status |
| --- | --- | --- |
| **Notifications** | See alerts from the apps you choose. Search, filter, group and mute them, and clear them on both devices | Ready |
| **Replies** | Answer messages from the PC, when the app's notification has a reply button and you allow it | Preview |
| **Calls** | See recent and missed calls, with contact names if you allow it | Ready |
| **Phone status** | See the battery in the tray, set battery and disconnect alerts, and check connection diagnostics | Preview |
| **Privacy mode** | Hide message previews, caller details and the player on this PC | Preview |
| **Media controls** | See artwork and control playback and volume from the sidebar when enabled on Android | Preview |
| **Links and text** | Share a link or text from the phone to a PC, or send one from the PC to the phone | Preview |
| **Files** | Share files from the phone to a PC's Downloads, or send them from the PC to the phone. A dropped connection carries on where it stopped | Preview |
| **Clipboard** | Copy text on one and paste it on the other. From the phone it needs [Shizuku](https://shizuku.rikka.app/) | Preview |
| **Find phone** | Ring the phone, even on silent, and see it on a map | Ready |
| **Incoming calls** | See who is calling and silence or decline the call from the PC | Preview |
| **Do not disturb** | Switch it on and off from the PC | Preview |
| **Screen** | Watch the phone's screen and, if you allow it, tap and swipe from the PC | Ready |
| **Home Assistant** | Use the phone's notifications, calls, battery, location and ringer in automations | Ready |

**Ready** features work on a real phone and PC, though a few newer options, such
as searching and grouping notifications, tapping and swiping from the PC, and
the battery and automatic location in Home Assistant, are still being checked
there. **Preview** features are in the current releases but have not had that
check yet. The [to do list](docs/todo.md) has the details.

Paired PCs receive basic phone status automatically. Pick which apps can send
notifications. Replies, media controls, files from a PC and
the clipboard have their own switches and are off by default.

### Find your phone

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/find-dark.jpg">
  <img src="docs/images/find-light.jpg" width="860" alt="The Find phone page with a map, a marker and a Ring phone button">
</picture>

The phone sends its position only when you ask for it.

### See and control its screen

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/screen-dark.jpg">
  <img src="docs/images/screen-light.jpg" width="860" alt="The Screen page showing the phone's display with Back, Home and Recents buttons">
</picture>

You approve every session on the phone. Control is a separate switch.

### On the phone

| Allow access | See your PCs | Choose your apps |
| --- | --- | --- |
| <img src="docs/images/phone-access.png" width="240" alt="Tether for Android asking for notification access"> | <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/phone-home-dark.png"><img src="docs/images/phone-home.png" width="240" alt="Tether for Android with one connected PC"></picture> | <img src="docs/images/phone-apps.png" width="240" alt="The list of apps to mirror, each with a switch"> |

### Manage devices from the relay

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/relay-dark.png">
  <img src="docs/images/relay-light.png" width="860" alt="The relay's page listing four devices beside a form for adding another">
</picture>

Add, rename and remove PCs on one password-protected page. It shows which devices
are connected, never what they send.

<sub>Pictures use sample data. Map © [OpenStreetMap](https://www.openstreetmap.org/copyright) contributors.</sub>

## How it works

```mermaid
flowchart LR
  Phone[Android phone] <-->|encrypted| Relay[Your relay]
  Relay <-->|encrypted| PC1[Windows PC]
  Relay <-->|encrypted| PC2[Another PC]
  Relay <-->|encrypted| HA[Home Assistant]
```

The phone pairs separately with each PC by scanning a QR code. Only that phone
and that PC hold the keys to what they send each other.

## Get started

You need a server with Docker and a domain name, a Windows PC, and a phone with
Android 10 or later.

1. **Run the relay.** Follow the [relay guide](server/README.md#install), then
   sign in to its `/admin` page.
2. **Install the Windows app.** Download the newest
   [Tether for Windows (native)](https://github.com/aaronburt/tether/releases?q=native-v&expanded=true)
   `.exe`. It is not code signed, so Windows asks you to confirm.
3. **Connect the PC.** Create a setup key on the `/admin` page and paste it into
   the app, which then shows a QR code.
4. **Install the Android app.** Download the newest
   [Tether for Android](https://github.com/aaronburt/tether/releases?q=android-v&expanded=true)
   `.apk`, or add it to [Obtainium](android/README.md#automatic-updates) for updates.
5. **Pair the phone.** Follow the [steps on the phone](android/README.md#set-up)
   to allow access, scan the code and pick your apps.

The [previous Windows app](desktop/README.md) is still released and updated until
the native one [replaces it](docs/native-windows.md) on the PCs that have it.

To add a second PC, repeat steps 2, 3 and 5. For Home Assistant, follow its
[own guide](agent/README.md).

## Security

- **End-to-end encryption.** Each connection is a
  [Noise](https://noiseprotocol.org) session
  (`Noise_IKpsk2_25519_ChaChaPoly_BLAKE2s`) with new session keys.
- **A relay that cannot read.** It forwards encrypted frames and stores none of
  them. It does see device names, when devices connect and how much they send.
- **Keys stay on your devices.** They are kept in Windows Credential Manager, and
  on Android in a file encrypted with an Android Keystore key.
- **Tested on real traffic.** CI pairs an emulated phone with two test PCs and
  checks that a recorder in the middle finds none of the messages readable.

Tether has not had an independent security audit. The
[design](docs/design.md) covers pairing, the protocol and its limits.

## Updating

| Part | How |
| --- | --- |
| Windows app | [Updates itself](windows/native/README.md#update) after you confirm |
| Android app | [Obtainium](android/README.md#automatic-updates) |
| Relay | `docker compose pull && docker compose up -d` ([guide](server/README.md#update)) |

## Documentation

| Guide | Covers |
| --- | --- |
| [Relay](server/README.md) | Installing, adding devices, settings and limits |
| [Windows app](windows/native/README.md) | Installing, updating, building and testing it |
| [Using the Windows app](desktop/README.md#first-use) | Notifications, tray, finding the phone and screen sharing, the same in both Windows apps |
| [Android app](android/README.md) | Setup, permissions and updates |
| [Home Assistant](agent/README.md) | Setup and entities |
| [Design](docs/design.md) | Pairing, encryption and messages |
| [Roadmap](docs/roadmap.md) | What gets built, and in what order |

## Development

Start with [AGENTS.md](AGENTS.md), then the build steps in each guide.

| Folder | Holds |
| --- | --- |
| `core/` | Rust: keys, handshake, messages and pairing strings, shared by every app |
| `server/` | The relay |
| `windows/native/` | The Windows app |
| `desktop/` | The previous Windows app, and the connection library that both use |
| `android/` | The phone app |
| `agent/` | The Home Assistant app |

```
cargo test --locked
```

### Releases

A merge into `main` builds the previous Windows app's `.exe` and `.msi`, the
Android `.apk` and the relay image, and the Windows installer when it changed.
After the tests pass, each is released only if it changed since its last release,
including changes to `core/`. Each has its own `major.minor` number
(`native-v0.3`, `desktop-v0.33`, `android-v0.35`, `relay-v0.21`). The minor number
goes up by one per release; the major number is `VERSION_MAJOR` in
`.github/workflows/ci.yml`.

The end-to-end test and the Windows update test run on the pull request. The
build on `main` runs them again unless they already passed there on exactly the
same files, which is the case when `main` has not moved since those checks. The
nightly run always runs everything.
