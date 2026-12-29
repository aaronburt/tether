# Milestone 4: do not disturb

Done when a paired Windows PC can switch Do not disturb on and off again on the
phone, end-to-end encrypted, through your own relay.

## Scope

| Area | In | Out |
| --- | --- | --- |
| Core and protocol | `"dnd"` feature negotiation, `dnd.set` (Desktop to Phone), `dnd.state` (Phone to Desktop), `DndState`, `Step::SetDnd`, `PhoneChannel::set_dnd`, refusal and crypto tests, fuzz seeds | Scheduled rules, custom Zen policies, per-PC toggle, overriding manual DND on Android 15+ |
| Relay | No changes (forwards opaque encrypted frames) | Inspecting or storing DND state |
| Desktop | **Do not disturb** row and switch in **Settings** showing live state, availability and Android 15+ manual DND notice | Sidebar clutter for a single toggle, tray menu item, scheduling |
| Android | Opt-in **Allow Do not disturb control** card in Home (off by default), `ACCESS_NOTIFICATION_POLICY`, `AutomaticZenRule` on Android 15+ (API 35+), `setInterruptionFilter` on API < 35, live broadcast updates | Screen sharing, file transfer, SMS, Shizuku, media controls |

## Decisions

| Question | Decision |
| --- | --- |
| Feature flag | `"dnd"` negotiated in `hello` and `welcome` on every connection, never carried across reconnects |
| Permission | `android.permission.ACCESS_NOTIFICATION_POLICY` only. Requires the user to grant special access in Android's Do not disturb settings |
| Android 15+ (API 35+) restriction | Apps cannot switch off Do not disturb turned on manually by the user. Tether uses its own `AutomaticZenRule` (`setAutomaticZenRuleState`) when turning DND on, so it can always switch off a session it started. When DND is active without Tether's rule active, the phone reports `on: true, can_turn_off: false` and ignores `dnd.set(false)` |
| Android < 35 (API 29–34) | Uses `setInterruptionFilter(INTERRUPTION_FILTER_PRIORITY)` and `INTERRUPTION_FILTER_ALL` directly when policy access is granted |
| Opt-in switch off | Default `false`. Turning the switch off stops PC control, reports `available: false, on: false, can_turn_off: false`, and deactivates Tether's `AutomaticZenRule` if active |
| Retry queue | `dnd.state` skips the phone's 100-item unacknowledged notification queue and resends after `welcome` on each reconnect. `dnd.set` is not queued or resent |
| Desktop placement | A **Do not disturb** row inside **Settings**, keeping the sidebar clean for notifications, calls and find phone |

## Progress

[todo.md](todo.md#milestone-4-checklist) holds the checklist and the state of
each item.
