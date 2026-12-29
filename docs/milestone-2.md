# Milestone 2: call log

Done when recent calls from the phone appear on a Windows PC, end-to-end
encrypted, through your own relay.

## Scope

| Area | In | Out |
| --- | --- | --- |
| Core and protocol | `"calls"` feature negotiation, `call.logged` (Phone to Desktop only), `CallKind`, `CallEntry`, `PhoneChannel::set_calls`, worst-case escaping test, fuzz seed | Call history deletions, batch sync frames, desktop-to-phone calls |
| Relay | No changes (forwards opaque encrypted frames) | Storing or inspecting call records |
| Desktop | Separate **Calls** section in the sidebar showing direction, contact name or number, time and duration; latest 50 kept in memory only | Disk persistence, extra missed-call pop-ups, placing calls or calling back |
| Android | Global opt-in **Share call log** switch (off by default), `READ_CALL_LOG` and optional `READ_CONTACTS`, `ContentObserver` on `CallLog.Calls.CONTENT_URI`, restricted-settings hint | `READ_PHONE_STATE`, per-PC toggle, SMS, location, do not disturb, screen sharing, files |

## Decisions

| Question | Decision |
| --- | --- |
| Which calls are synced | Latest 50 calls on connect, plus live updates when new calls are added |
| Which call types are included | Incoming, outgoing, missed, rejected, blocked and voicemail, with unknown types mapped to `other` |
| Contact names | Request `READ_CONTACTS` alongside `READ_CALL_LOG`. If `READ_CONTACTS` is denied, omit names and send numbers only |
| Restricted settings / denied permission | Notifications keep working. If `READ_CALL_LOG` is denied, keep the switch off and show a hint with **Open app info**. Catch `SecurityException` and clear cached calls if access is revoked later |
| Message shape | One `call.logged` message per encrypted frame (`id`, `key` from `CallLog._ID` ≤ 512 B, `number` ≤ 64 B, `name` ≤ 128 B, `kind`, `time` Unix ms, `duration` seconds), avoiding Noise's 65 KiB escaping limit |
| Retry queue | `call.logged` skips the phone's 100-item unacknowledged queue so calls cannot crowd out notifications; reconnecting resends the latest 50 |
| Multiple PCs | Global switch on the phone, sent to every paired PC that advertises `"calls"` |
| Desktop storage | In memory only (capped at 50, deduped by `key`, sorted newest-first by `time`) |
| Missed-call pop-up | None beyond the phone's mirrored missed-call notification |

## Progress

[todo.md](todo.md#milestone-2-checklist) holds the checklist and the state of
each item.
