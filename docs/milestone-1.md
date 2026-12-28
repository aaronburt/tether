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

## Progress

[todo.md](todo.md) holds the checklist, the completion gate and the state of
each item.
