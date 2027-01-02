# To do

The one place that records the state of each item. Change it in the same pull
request as the work that changes a state.

Last updated 2027-01-02.

| State | Means |
| --- | --- |
| Done | Checked the way the item is worded |
| Partly | Some of it has been checked or built |
| Not checked | Built, waiting to be tried |
| Open | Not built yet |
| Blocked | Waiting for the owner to do something |
| Undecided | Waiting for the owner to choose |

Only a check on real hardware makes a hardware item Done. CI covers parts of
several items on an emulator and with test clients, which does not replace one.

## Links and text

| Item | State | Notes |
| --- | --- | --- |
| Send a link or text from the phone's Share menu to a PC, and from the PC to a notification on the phone | Partly | Core, link and app tests cover refusals; the emulator test covers both directions |
| Try it with a real phone and Windows PC: Share from a browser, Open and Copy on the phone, Open in browser and Copy on the PC | Open | Requires real hardware |

## Without a relay (testing)

Design is in [design.md](design.md#without-a-relay-testing).

| Item | State | Notes |
| --- | --- | --- |
| The phone connects straight to the Windows app, always encrypted | Partly | Built. Core and link tests cover refusals. The emulator test connects the Android app to a desktop test client, and the Windows tour turns the mode on, pairs a pretend phone, restarts and turns it off |
| The app opens the port on the router, and says so when it can't | Partly | Built. Tested with a pretend router. The owner's router did not answer UPnP on 2027-01-02 |
| On a real phone and PC: at home, then with Wi-Fi off, after a restart of each and after the PC slept | Open | Requires real hardware and UPnP turned on in the router |
| On Android 17, the phone asks for **Nearby devices** and connects at home | Open | The emulator in CI is older and does not ask |
| Decide whether this leaves testing | Undecided | |

## Clipboard sync

| Item | State | Notes |
| --- | --- | --- |
| Text copied on the PC can be pasted on the phone, while **Sync clipboard** and **Receive clipboard** are on | Partly | Built. Core, link and engine tests cover refusals. CI copies on a real Windows clipboard with a pretend phone, and the emulator test gets text from two desktop test clients |
| Text copied on the phone can be pasted on the PC, while **Share clipboard** is on and Shizuku runs | Partly | Built. The emulator test reads the clipboard with the rights Shizuku gives. One CI run with the real Shizuku app on 2027-01-02 also covered stopping and restarting Shizuku and copying with the screen off |
| What is marked private stays on its device, on both sides | Partly | Tested with the marks themselves. Not tried with a password manager |
| On a real phone and PC, copy both ways with the phone locked, after a restart, and with a password manager | Open | Requires real hardware |

## Milestone 6 checklist

Design is in [design.md](design.md#file-transfer).

| Item | State | Notes |
| --- | --- | --- |
| A large file survives a dropped connection, both ways | Partly | Core and link tests cut a real relay connection twice in each direction. The emulator test does it with the Android app and two desktop test clients |
| **Receive files** off, no space, cancelling, a wrong digest and chunks out of order leave no file behind | Partly | Core, link and Android tests |
| Choose or drop files in the native Windows app, see progress, and open the folder of one that arrived | Partly | Built. CI receives a file and sends one through the file dialog on Windows. Dropping files is not tested |
| Send files from File Explorer with **Send to**, also while Tether is closed or the phone is away | Partly | Built. CI hands files to a Send to shortcut on Windows the way File Explorer does, with Tether closed and open, and 100 at once. Not tried on a real PC |
| Share one or several files from a real phone to a real PC, and send some back, over Wi-Fi and mobile data and with the phone's screen off | Open | Requires real hardware |

## Typing on the phone from the PC

| Item | State | Notes |
| --- | --- | --- |
| In the native Windows app, the keyboard types on the phone while screen control is on | Partly | Built. Core and link tests cover refusals, the emulator test types into other apps' text boxes, and CI presses real keys in the Windows app against a pretend phone |
| Try it with a real phone and PC: a chat, a search, a password, emoji from **Win+.** and **Ctrl+V** | Open | Requires real hardware with Android 13 or later |

## Phone sound on the PC

| Item | State | Notes |
| --- | --- | --- |
| While the screen is shared, the native Windows app plays the phone's sound, with **Share phone sound** on the phone and a mute button on the PC | Partly | Built. Core and link tests cover refusals. The emulator test captures a tone from another app and sends it to a desktop test client. CI decodes a recording on Windows and presses the mute button, but has no speaker to play on |
| A Quick Settings tile on the phone plays its sound on a PC without the screen, and back on the phone | Partly | Built. Core and link tests cover refusals. The emulator test presses the tile, picks the PC, drops the connection and picks the phone again. The Windows tour presses the mute button. Needs a try on a real phone, also while it is locked |
| The phone is quiet while the PC plays its sound, and gets its volume back afterwards | Partly | Built. The emulator test checks it for a PC that plays sound and one that doesn't, after a restart of the app and for a phone that was already muted. Needs a try on a real phone |
| Try it with a real phone and PC: music, a video and a game, whether sound fits the picture, changing headphones, mute, a slow link and a turned phone | Partly | The owner heard YouTube from a real phone on the PC, 2027-01-02. The rest is open |

## Desktop sidebar

| Item | State | Notes |
| --- | --- | --- |
| Compact sidebar with section and utility icons | Partly | CI pictures both themes and sidebar widths on Windows. Not signed off by name on a real PC |
| Live phone name, battery level, charging state and network type | Partly | Protocol and sidebar tests cover updates and disconnects. Check charging, renaming and switching between Wi-Fi and mobile data on a real phone and Windows PC. |
| Tray phone battery and charging status, battery alerts and delayed disconnect alerts | Partly | Automated tests cover thresholds, cancellation and mute settings. Verify the tray and pop-ups on Windows. |
| Privacy mode in the sidebar | Partly | Tested preview and caller masking. Verify Windows pop-ups and restart persistence on a PC. |
| Connection diagnostics | Partly | Owner confirmed use away from home and reconnecting on 2026-12-30. Tested relay round trips, sync and access states. Check permission changes on hardware. |
| Volume slider for the phone, and for this PC while the phone's sound plays here | Partly | Built. Tests cover older versions on either side, and the emulator test checks that a PC can't bring back the sound of a quiet phone. Needs a try on a real phone |
| Optional media player and controls | Partly | Protocol and UI tests cover playback, unsupported actions and stale sessions. Verify artwork, volume, player switching and revocation with real Android players. |

## Native Windows app

What happens to PCs that still have the previous app is in
[native-windows.md](native-windows.md).

| Item | State | Notes |
| --- | --- | --- |
| Every screen of the Windows app 0.33, in WinUI 3 | Partly | CI pictures each screen in dark and light. Tried on the owner's PC with a real phone on 2026-12-30: search, refresh, menus, calls, ring, locate, live screen, control, zoom, photos, text, privacy and the tray. The owner runs the released 0.1 and says it works as expected, 2026-12-30 |
| The WinUI look from the approved mockup on every screen | Partly | Built. CI pictures each screen in dark and light. Not tried on a real PC, and Windows 10 has not been tried |
| Incoming calls and replies in the native app on a real phone and PC | Done | Verified by owner on real hardware with 0.1, 2026-12-30 |
| Pop-ups, saving a photo, unpairing, **Clear all** and **Start with Windows** in the native app on a real phone and PC | Not checked | The owner's general word on 0.1 did not name these |
| Installs, upgrades with its pairing kept and uninstalls without touching the previous app | Partly | CI does this on Windows beside the previous app. The owner installed 0.1 beside it. Upgrading and uninstalling not tried on a real PC |
| Called Tether, and the only Windows app | Partly | From 0.3. CI updates the released 0.2 and checks that no old name is left and that neither app touches the other. Not tried on a real PC |
| Move PCs that still have the previous app | Blocked | It keeps working but gets no more updates. The owner chose on 2027-01-02 to [move them by hand](../windows/native/README.md#move-from-the-previous-app), and does that |
| Updates itself, only when signed | Partly | Built. CI refuses an altered and a replayed update and installs a genuine one. On the owner's PC an update stopped with "Tether is still in use" on 2026-12-30. The next release replaces the files even when Windows holds the folder. Try again with the update after it |

## Notification controls

| Item | State | Notes |
| --- | --- | --- |
| Clear mirrored notifications on the PC and phone together | Done | Verified by owner on a Windows PC and paired phone |
| Individual and grouped dismissal, search, app and call filters, sync problems, compact layout, sidebar badges and per-app rules | Partly | Owner confirmed notifications work on 2026-12-30. Search, filters, grouping, per-app rules and badges have not been signed off by name. |
| Windows tray shortcuts and remembered window geometry | Not checked | Verify ring, Do not disturb, pause and resume, window placement and startup in the tray on Windows. |
| Silent notifications that disappear within 5 seconds, such as Home Assistant's "Updating sensors", stay on the phone | Partly | Built. The emulator test covers a brief background service and a silent notification that stays. Not tried with Home Assistant on a real phone |
| Work in progress, such as Samsung Cloud's "Auto back up", stays on the phone however long it lasts | Partly | Built. Emulator tests cover flags, progress bars, categories and a service whose flag is cleared. Not tried with Samsung Cloud on a real phone |
| **Debug** menu on the phone sends test notifications of each kind to the PCs | Partly | Built. Emulator tests cover each kind, the reply and two test desktops. Not tried with a real phone and PC |
| Reloading the desktop restores active mirrored notifications | Done | Verified by owner on a Windows PC and paired phone |

## Credits

| Item | State | Notes |
| --- | --- | --- |
| **Credits** in the settings of both apps names the projects whose code they use, with licences and links | Partly | Built. CI opens it in both apps and fails when a library has no entry. Not tried on a real phone and PC |

## Sensitive notifications

| Item | State | Notes |
| --- | --- | --- |
| **Show sensitive notifications**, in the **Dangerous** menu, uses Shizuku so two-factor codes are mirrored, off until confirmed | Partly | Built. CI grants and removes the access with the same command and checks what the listener receives on an emulator; it does not run Shizuku |
| On a real phone, turn it on and off through Shizuku and receive a real sign-in code on a PC | Open | Requires real hardware |
| Copy a sign-in code from the list in the native Windows app | Partly | Built. Tests cover which text counts as a code. CI presses the button and reads the clipboard. Not tried in the list with a real code. Windows 11 adds its own button to pop-ups, seen on the owner's PC on 2026-12-30 |

## Recent photos

| Item | State | Notes |
| --- | --- | --- |
| The PC lists the phone's recent pictures and opens and saves one, only while **Share recent photos** is on | Partly | Built. CI tests the protocol and, on an emulator, fetches one picture to two desktop test clients. Check on a real phone and Windows PC, including HEIC pictures and Android's "selected photos" choice |

## Incoming calls

| Item | State | Notes |
| --- | --- | --- |
| Decline or silence a ringing call from the PC, off until **Allow call control** is on | Partly | Built. CI rings the emulator and two test desktops silence one call and decline another |
| On a real phone and Windows PC, the banner and pop-up name the caller, **Silence** stops the sound and vibration and **Decline** ends the call | Partly | The owner took a real call with the native app 0.1, 2026-12-30. **Silence** and **Decline** were not named one by one |
| A call from an app such as WhatsApp shows the caller's name, if the app is picked under **Apps to mirror**, and no **Decline** | Partly | Built. CI rings the emulator with a call from a second app. Check with a real WhatsApp call |

## Replies from the PC

| Item | State | Notes |
| --- | --- | --- |
| `notification.replyable`, `.reply` and `.replied` messages, `"reply"` negotiation, **Allow replies from PCs** switch and reply box on Windows | Partly | Core, link, sidebar and Android reply-action tests. No end-to-end run with another app's notification |
| On a real phone and PC, a reply reaches the other person in a messaging app and by text message, and a dismissed notification shows the failure | Partly | The owner replied to a real message with the native app 0.1, 2026-12-30. Text messages and the failure were not named |

## Home Assistant agent

| Item | State | Notes |
| --- | --- | --- |
| The agent pairs from a setup key and publishes the phone over MQTT | Done | CI tests it against a relay and the phone's core; verified by owner on real hardware, 2026-12-30 |
| **Auto pull location** keeps the Location tracker current on a schedule | Partly | Built. CI tests it against a relay and the phone's core; not yet tried with a real phone |
| **Battery** and **Charging** entities | Partly | Built. CI tests them against a relay and the phone's core; not yet tried with a real phone |
| On Home Assistant OS with Mosquitto, the app installs, pairs with a real phone and its entities work | Done | Verified by owner on real hardware, 2026-12-30 |

## Managing devices from the web

| Item | State | Notes |
| --- | --- | --- |
| Only the relay's password-protected `/admin` page adds, names and removes devices; desktops and services claim a one-time setup key, with tests and [design.md](design.md) update | Partly | Built and tested |
| The owner adds a PC and Home Assistant with setup keys and removes them without SSH | Open | Requires the owner's relay, PC and Home Assistant |

## Milestone 5 checklist

See [milestone-5.md](milestone-5.md) for scope, relay limits, Android 15+/16
lifecycle and optional dual-gated screen control rules.

| Item | State | Notes |
| --- | --- | --- |
| `screen.*` messages, `"screen"` / `"screen-control"` negotiation, `PhoneChannel::set_screen` / `send_screen_frame`, tests, fuzz seeds and [design.md](design.md) update | Done | CI passes; screen sharing verified by owner on 2026-12-30 |
| Desktop link bounded reassembly buffer, `tether-test` support and **Screen** view with read-only and control-enabled modes | Done | CI passes; screen sharing verified by owner on 2026-12-30 |
| Android `ScreenShareService` (`FOREGROUND_SERVICE_MEDIA_PROJECTION`), per-session consent, minimal `ScreenControlService` (`canPerformGestures="true"`, no `canRetrieveWindowContent`) and opt-in switches | Done | CI passes; screen sharing verified by owner on 2026-12-30 |
| Desktop viewer zoom, pan, control mode, full screen and always on top | Partly | Tests cover the zoom, and CI enters and leaves full screen on Windows. Verify gesture alignment with a paired Windows PC and phone. |
| On a real phone (Android 15+/16) and Windows PC, screen sharing runs smoothly over the relay and stops cleanly on revocation, Stop or link drop | Done | Verified by owner on real hardware, 2026-12-30 |
| The phone's screen as H.264 video in the native Windows app, with pictures as the fallback, and [design.md](design.md#screen-video) update | Partly | Built. CI decodes on Windows, and an emulator shares its screen to one PC with video and one without. Real phone encoders, smoothness over a real link and data use not checked |
| Sharing carries on after the phone is turned on Android 14 and later | Partly | The emulator test turns the screen twice while sharing. Not tried on a real phone |
| On a real phone and PC, optional **Allow screen control** works only while sharing is live and stops immediately when either switch or Accessibility access is turned off | Open | Requires real hardware |

## Milestone 4 checklist

See [milestone-4.md](milestone-4.md) for scope and Android 15+ design decisions.

| Item | State | Notes |
| --- | --- | --- |
| `dnd.set` and `dnd.state` messages, `"dnd"` feature negotiation, `PhoneChannel::set_dnd`, tests, fuzz seeds and [design.md](design.md) update | Partly | Built in `core/`; waiting for CI |
| Desktop link negotiates `"dnd"`, forwards `dnd.set` and exposes `dnd.state` in **Settings** | Partly | Built in `desktop/link/` and the Windows app; waiting for CI |
| Android requests `ACCESS_NOTIFICATION_POLICY` behind an opt-in **Allow Do not disturb control** card (off by default) using `AutomaticZenRule` on API 35+ and `setInterruptionFilter` on API < 35 | Partly | Built in `android/`; waiting for CI |
| End-to-end test verifies `"dnd"` negotiation, refusal cases and relay plaintext absence | Partly | Added to `EndToEndTest.kt` and `scripts/device-test.sh`; waiting for CI |
| On a real phone (including Android 15+) and Windows PC, turning DND on and off works, and manual DND on Android 15+ cannot be turned off from the PC | Open | Requires real hardware |
| Switching **Allow Do not disturb control** off stops PC control and deactivates Tether's rule if active | Open | Requires real hardware |

## Milestone 3 checklist

Milestone 3 is complete (signed off by the owner on 2026-12-29). Started on
the owner's request before milestone 2 was checked on real hardware. Design is
in [design.md](design.md#ringing-and-location).

| Item | State | Notes |
| --- | --- | --- |
| Messages, negotiation and refusal cases in the core and desktop link | Done | Unit, phone and link tests; fuzz seeds added |
| End to end: a test desktop rings and locates an emulator, and the listener reads none of it | Done | Verified in CI by `scripts/device-test.sh` |
| **Ring this phone** rings a real phone, also on silent, and stops from the PC and the notification | Done | Verified by owner on real hardware |
| **Share location** shows a real phone on the map in the Windows app, also with the screen off | Done | Verified by owner on real hardware |
| Switching either off stops the PC from using it | Done | Verified by owner on real hardware |

## Milestone 1 checklist

Milestone 1 is complete (signed off by the owner on 2026-12-28).

| Item | State | Notes |
| --- | --- | --- |
| A fresh server can run the relay by following the installation guide | Done | Signed off by owner |
| The desktop sets itself up from a setup key | Partly | Replaces the setup string, which was checked on the owner's Windows PC |
| The phone pairs by scanning the desktop's QR code | Done | Owner's phone |
| The shared Rust core works from Kotlin on a real phone | Done | Pairing and notifications work on the owner's phone |
| Every [cryptographic test](design.md#tests) passes | Done | The tests pass in CI and cargo-fuzz targets build on PRs and run nightly |
| A notification from a chosen app appears on two Windows desktops, and one from an unchosen app does not | Done | Signed off by owner |
| The link recovers after a Wi-Fi to mobile data switch and after a relay restart | Done | Signed off by owner |
| Notifications still arrive after the phone screen has been off for several hours | Done | Signed off by owner |

## Milestone 1 completion gate

| Item | State | Notes |
| --- | --- | --- |
| Every checklist item above is Done | Done | |
| The owner has reviewed the handshake and pairing design | Done | Reviewed 2026-12-28 against the implementation; see [design.md](design.md) |
| No code, permission or screen for a later milestone is in the apps | Done | Audited 2026-12-28; none found |

## Milestone 2 checklist

Milestone 2 is complete (signed off by the owner on 2026-12-29).
See [milestone-2.md](milestone-2.md) for scope and decisions.

| Item | State | Notes |
| --- | --- | --- |
| `call.logged` message, `"calls"` feature negotiation, `PhoneChannel::set_calls`, tests, fuzz seed and [design.md](design.md) update | Done | Unit, crypto and phone tests pass and the fuzz seed is added |
| Windows app negotiates `"calls"` and shows the latest 50 calls in a **Calls** section (in memory only) | Done | Verified by owner on Windows |
| Android requests `READ_CALL_LOG` and optional `READ_CONTACTS` behind a global **Share call log** switch and watches `CallLog.Calls.CONTENT_URI` | Done | Verified by owner on a real phone |
| End-to-end test delivers a call log entry from the emulator to the desktop client | Done | Verified in CI on the emulator with two desktop test clients and a recorder |
| On a real phone and PC, recent calls (with contact names and numbers-only fallback) appear and live updates arrive | Done | Verified by owner on real hardware |
| Denying `READ_CALL_LOG` keeps notifications working and shows the restricted-settings hint | Done | Verified by owner on a real phone |
| No code, permission or screen for milestone 4 or later is in the apps | Done | Audited 2026-12-29 (milestone 3 ringing and location started early on owner request); none found |

## Updates

| Item | State | Notes |
| --- | --- | --- |
| Set the Windows update signing key | Done | Configured in GitHub Actions |
| A signed Windows release is published | Done | `desktop-v0.5` and the `desktop-updates` feed are published |
| An installed Windows app updates itself | Done | Verified by owner |
| Obtainium updates the Android app | Done | Verified by owner |
| `docker compose pull` updates the relay | Done | Verified by owner |

## Other

| Item | State | Notes |
| --- | --- | --- |
| Add fuzz targets for oversized and random input | Done | Four cargo-fuzz targets under `fuzz/` build on PRs and run nightly |
| App icons show in the Windows list and pop-up | Done | Verified by owner |
| The phone avatar on Windows takes the phone wallpaper's colours | Done | Verified by owner on a real phone and PC |
| Skip the container, APK and end-to-end jobs when a change cannot affect them | Done | PRs run only jobs affected by the changed paths; main and nightly run everything |
