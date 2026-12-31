# Tether for Windows, the previous app

The [native Windows app](../windows/native/README.md) is the one to install now.
It has the same screens and uses less memory. This one keeps working and updating
until the native app [replaces it](../docs/native-windows.md).

## Install

Download the `.exe` or `.msi` from the newest `desktop-v` entry under
the repository's Releases and run it. Use one of the two, not both. Neither is
code signed, so Windows asks you to confirm.

## Updates

The app looks for a new release when it starts and every six hours. It tells you
when there is one, and installs it when you press "Update and restart". It
installs only a package signed with the project's update key, and only as the
version that key signed it for.

An install made before the update key existed cannot update itself. Install one
newer release by hand.

## Update signing

Releases can update themselves once these exist in the repository. Make the key
once, keep a copy somewhere safe and never commit it: installed apps accept
updates from this key only.

```
npx @tauri-apps/cli@2.13.1 signer generate -w tether-update.key
gh secret set TAURI_SIGNING_PRIVATE_KEY < tether-update.key
gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD
gh variable set TAURI_UPDATER_PUBKEY < tether-update.key.pub
```

Choose a password when the first command asks. In PowerShell, use
`Get-Content tether-update.key | gh secret set TAURI_SIGNING_PRIVATE_KEY` and the
same form for the public key.

The signature protects updates. It is not Windows code signing, so a first
install still asks you to confirm.

## First use

Set up your [relay](../server/README.md) first, create a setup key for this PC on
its `/admin` page, then paste the key into the app. Closing the window leaves Tether in the tray.

Keys are kept in Windows Credential Manager.

## Phone status

With both apps updated, the top of the expanded sidebar shows the connected phone's
name, battery percentage, charging state and network type. A dash means the
battery reading is unavailable. Collapse the sidebar to keep just the avatar
and percentage, then hover over the avatar for the full details.

The readings update automatically. If the phone disconnects or uses an older
app, the sidebar shows the connection state alone.

## Notifications and calls

- Press **Ctrl+F** to search the current list. Filter by app in Notifications
  or by call type in Calls. Clear the filters to see everything again.
- **Group** collects alerts from the same app. Click the app heading to fold
  or expand its alerts. The three-line button makes the list more compact.
- Hover over an alert or tab to its **×** to dismiss it on both devices.
  **Clear group** clears that app's matching alerts. **Clear all** changes
  to **Clear results** when you search or filter. It includes folded groups.
  Android can only dismiss clearable alerts that still match the selected ones.
- Right-click an alert or open **…** to mute its app's Windows pop-ups or
  hide that app here. Hidden alerts stay on the phone even when you clear
  the list. **Settings → Apps on this PC** restores a muted or hidden app.
  These rules use the app name supplied by Android, so apps with identical
  names share a rule. Only the names and choices are saved for these rules.
- **Refresh notifications** requests the current alerts from the phone.
  The time in the header records the last successful refresh in this session.
  If the phone cannot answer, the PC keeps its current list. Check the
  connection details under **Settings → Relay**.
- Sidebar badges count unseen alerts and new missed calls in this session.
  Tether remembers your sidebar, grouping and compact display choices.
  On normal exit it saves the window size, position and maximized state.

## Replying

Turn on **Allow replies from PCs** in Tether on Android. Hover over a
notification that can be answered, click the reply arrow, type and press
**Enter**. **Escape** closes the box.

Tether keeps your text and says so if a reply couldn't be sent, for example
because the notification has gone from the phone. If it couldn't confirm the
result, check the phone before sending again. Privacy mode hides the reply
button.

## Phone alerts and privacy

Hover over Tether in the Windows tray or open its menu to see the phone's
battery level and charging state. Under **Settings → Phone alerts**, choose
any of the following. All are off by default.

- A low battery pop-up at 15% and charging pop-ups at 80% and 100%.
  Tether watches for the readings to cross a threshold while connected.
- A disconnect pop-up after 1, 2, 5, 10 or 30 minutes. Reconnecting cancels
  the pending alert. Muting or pausing pop-ups also silences phone alerts.

Click **Privacy mode** in the sidebar to hide message previews, caller names,
numbers and the media player on this PC. The setting survives restarts.
Search is cleared and paused. App names and times stay visible. This applies
to new Windows pop-ups. Earlier pop-ups remain in Windows notification history.
If you share your phone screen, its contents remain visible.

## Connection diagnostics

Open **Settings → Connection diagnostics** for the round-trip time to the
relay, current encrypted connection duration and last successful notification
sync. The refresh button checks notification access by requesting current
notifications. Optional phone controls are listed when off or unavailable.

## Media controls

Turn on **Allow media controls** in Tether on Android. When a player is active,
the sidebar shows its title, artist and artwork if available. Use the buttons
to play, pause, skip tracks or change the player's output volume. Unsupported
actions are disabled. Play or pause remains available in the collapsed sidebar.
Both apps need a version with media support.

## Incoming calls

With **Allow call control** on in the Android app, a ringing phone shows a
banner in the window and a Windows pop-up. **Silence** stops the ringing sound
and vibration, and **Decline** ends the call.

## Tray shortcuts

Right-click the tray icon to ring or stop the phone and control the phone's
Do not disturb when Android permits it. **Mute for 1 hour** pauses this PC's
notification pop-ups until the hour ends, you resume them or you quit Tether.
**Mute pop-ups** stays on across restarts. Both keep the list up to date.

## Find phone

**Find phone** in the sidebar rings the phone and shows where it is, once the
matching switch is on in the Android app. The map comes from
[OpenStreetMap](https://www.openstreetmap.org/copyright) and is downloaded while
the page is open.

## Links and text

**Links and text** lists what you share from the phone and sends to it once
**Receive links and text** is on there. The list is kept in memory only.

## Recent photos

**Photos** in the sidebar shows the phone's latest 48 pictures once **Share
recent photos** is on in the Android app. Opening one fetches the full picture,
and **Save** puts it in your Downloads folder. Previews stay in memory, and
privacy mode hides them.

## Screen sharing

Enable **Allow screen sharing** on the phone. Choose **Screen → Start** on the
PC and approve the request on the phone each time. **Stop** ends the session.

- Press **F11** or use the full screen button. **Esc** returns to the window.
  The pin keeps Tether above other windows. Leaving Screen or ending the
  stream releases both window modes.
- Use **−** and **+**, **Ctrl+−** and **Ctrl++**, or **Ctrl+wheel** over the
  image to zoom up to 400%. Click the percentage or press **Ctrl+0** to fit.
  Rotating the phone resets the view to fit.
- **View only** lets you drag a zoomed image around on this PC. For remote
  input, turn on **Allow screen control** and grant Tether Accessibility
  access on the phone.
- **Control on** sends taps, swipes, wheel scrolling and the three navigation
  buttons to the phone. After zooming in, choose **Pan** to move the view
  locally. **Pan only** suspends remote input until you turn Pan off or
  return to fit.

## Test without a phone

With Python Playwright and Chromium installed, run `python desktop/tests/inbox.py`
and `python desktop/tests/screen.py` from the repository root. They exercise
the light and dark layouts with sample data, generated frames and simulated
window controls. On Windows, `cargo test --locked -p tether-desktop` checks app rules
and dismissal selection.

`tether-test` can stand in for the phone. Copy the
pairing code the app would show as a QR code from a test pairing:

```
cargo run -p tether-link --bin tether-test -- pair <setup key> pairing.json
cargo run -p tether-link --bin tether-test -- listen pairing.json received
```

and in a second terminal:

```
cargo run -p tether-link --bin tether-test -- phone <pairing code> phone.json "hello"
```

The files hold secret keys. They are for testing only.

To try the installed app, set it up, read its QR code with any QR reader and run
the `phone` command above with that text. A notification should appear on the PC.
Unpair in the app afterwards, so your real phone can pair.
