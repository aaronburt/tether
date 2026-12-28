# Milestone 1: connection, encryption, basic notifications

Done when a notification on the phone appears on a Windows PC, end-to-end
encrypted, through your own relay.

## Scope

| Area | In | Out |
| --- | --- | --- |
| Relay | Docker Compose, register and join a channel, forward live, limits, install guide | Message store, bundled HTTPS proxy, a QR code from the relay |
| Pairing | Desktop QR code, lock to the first phone, unpair, several desktops per phone | Moving a pairing to a new phone |
| Notifications | App name, app icon, title, text, time, removal when cleared on the phone, choice of apps with an all-apps switch, a test notification button | Images, replying, action buttons, clearing from the desktop |
| Desktop | Windows app, tray icon, Windows notifications, list, connection status | Linux, macOS |
| Android | Notification listener, foreground service, onboarding | SMS, call log, location, do not disturb, screen sharing, files |
| Updates | Signed self-update on Windows, Obtainium on Android, `docker compose pull` for the relay | |

## Decisions

| Question | Decision |
| --- | --- |
| Which apps are mirrored | The apps you choose, or all except Tether with one switch. Ongoing ones such as media players are skipped |
| Must two desktops work | Yes |
| Setup from the relay | A copy-and-paste string only |
| Moving to a new or reinstalled phone | Unpair on the desktop, then scan a new QR code |
| Notifications while a desktop is offline | Dropped, apart from any still waiting for acknowledgement |
| Unpairing a lost phone | Unpair on the desktop, which revokes the channel on the relay |
| Who reviews the pairing and encryption design | The repository owner |

## Checklist

Tick an item only when it has been checked the way it is worded. CI covers parts
of several items on an emulator and with test clients, which does not replace a
check on real hardware.

- [ ] A fresh server can run the relay by following the installation guide
- [ ] The desktop sets itself up from the setup string
- [ ] The phone pairs by scanning the desktop's QR code
- [ ] The shared Rust core works from Kotlin on a real phone
- [ ] Every [cryptographic test](design.md#tests) passes
- [ ] A notification from a chosen app appears on two Windows desktops, and one from an unchosen app does not
- [ ] The link recovers after a Wi-Fi to mobile data switch and after a relay restart
- [ ] Notifications still arrive after the phone screen has been off for several hours

## Release gate

- [ ] Every item above passes
- [ ] The owner has reviewed the handshake and pairing design
- [ ] No code, permission or screen for a later milestone is in the release

## Open gaps

- Oversized and random input is covered by property tests. There are no fuzz
  targets yet.
