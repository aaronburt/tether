# Components

## Logo and icons

The logo is two dots joined by a hanging cord: white dots, a `#FF7A45` cord, on a
`#17324D` rounded square. The source is
[icon.svg](../../desktop/app/icons/icon.svg).

| Use | Form |
| --- | --- |
| Windows app, tray | `icon.png` and `icon.ico` from the SVG |
| Android launcher | Adaptive icon: `icon_foreground.xml` on `#17324D`, also used as the themed icon |
| Android status bar | `status.xml`, the same shape in one colour |

The Windows interface uses outline icons drawn in `index.html`: bell, call (and
direction icons for incoming, outgoing, missed, blocked and voicemail), phone,
pin, screen, gear, close and list controls, at 12 to 18px, in the colour of their text.

## The cord

| Where | Drawing |
| --- | --- |
| Android first screen | A long curved line ending in a dot |
| Android PC row, connected | An orange curve between two dots |
| Android PC row, anything else | A broken line in the secondary text colour |

The Windows app shows the same state with the dot on the phone avatar.

Once the phone has sent its wallpaper colours, the avatar is filled with a
gradient of them and the phone glyph turns light or dark to stay readable. Until
then it keeps the action colour.

## Windows

| Component | Look | States |
| --- | --- | --- |
| Primary button | Action fill, 36px minimum, 4px corners, weight 600 | Disabled at 60% opacity, with the label saying what is happening, such as "Connecting" or "Checking" |
| Danger button | `#B23A17` fill, white text | As above, "Unpairing" |
| Quiet button | No fill | |
| Navigation item | Four section icons below the phone and three utility icons below the player. Each has a tooltip and an accessible name. | The selected section is tinted orange. Badges show unread notifications, missed calls, live sharing and privacy mode. Icons stack vertically when collapsed. |
| Focus | 2px orange outline, 2px out | Buttons, text fields and switches |
| Connection block | 34px round avatar, 13px dot, phone name and connection detail. A second row shows battery percentage, power state and network type | Without live status, show connection state and detail. Clicking the avatar opens or leaves Settings. The block gets the selected fill while Settings is open |
| Battery | The fill follows the percentage. A dash indicates an unavailable reading | Charging and full use the charging colour. Otherwise 20% or less uses the warning colour. The power label spells out the state |
| Media player | Sidebar panel with 36px artwork or music icon, track and artist, volume and transport buttons | Shows a playing or paused session. Unsupported actions are disabled. Collapsing leaves play or pause. Privacy mode hides the panel |
| Privacy mode | Sidebar button with a crossed eye and an On badge | Masks notification content and callers on this PC, clears and pauses search |
| Connection diagnostics | Three columns for latency, uptime and last sync with access details and refresh below | Missing live measurements show a dash |
| Phone alerts | Three battery checkboxes and a disconnect delay selector | Off by default. A hint explains muted pop-ups |
| Notification row | 36px app icon or initial (24px in compact mode), title, app chip, time and selectable text | Hover or focus reveals app options and dismiss. Group headings show the shared icon, name, count, expander and clear action |
| Call row | 40px circular direction badge (tinted `--danger` for missed); name or number (or "Unknown number"), direction chip (tinted `--danger` for missed), time, optional duration, secondary number when a name is shown | Hover fill; text can be selected; duration omitted when `0` |
| Screen viewer | In-memory JPEG image with fit, zoom, full screen and always-on-top controls. The header shows mode, FPS, resolution and Stop while live | **View only** and **Pan only** move the zoomed image locally. **Control on** enables phone gestures and Back, Home and Recents |
| Settings row | Side fill, 8px corners, text at left, action at right (Relay row warns on `ws://`; Pop-ups row toggles Mute pop-ups; Do not disturb row shows live phone state and disables when offline, unavailable, or turned on manually on the phone; Startup row toggles Start with Windows; About row includes Check for updates with inline status) | |
| Toggle switch | 40px by 22px pill checkbox (`switch` attribute with `role="switch"` fallback); secondary border and knob when off, action fill when on | Disabled at 60% opacity while saving; no slide motion when reduced motion is requested |
| Confirm dialog | Title, one sentence, actions at the right on a side-colour strip | Cancel has focus |
| Banner | Full width, centred | Incoming call is navy with a white Silence button and a red Decline button; update is navy with a white button; problem is red with a close button |

The window lists the newest 200 notifications and the newest 50 calls and keeps
them only while the app runs.

## Android

| Component | Look |
| --- | --- |
| Filled button | Action fill, full width, bold label |
| Outlined button | 1dp outline, full width. Disabled while a test is sending |
| PC row | Cord, name, state, outlined Unpair, divider below |
| Card | Side fill, 8dp corners |
| "All apps" card | Header colour, with a switch that turns `Brand` orange when on |
| App row | App's own icon, name, Material switch. All switches are on and disabled while "All apps" is on |
| Unpair sheet | Bottom sheet with title, consequence, red button, "Keep paired" |

## Notifications outside the apps

| Where | Look |
| --- | --- |
| Windows toast | Title "App: title", or the app name alone; the text; the app's icon; no sound (suppressed for muted or hidden apps and during temporary or global mute) |
| Android ongoing notice | "Tether is linked to your desktops", minimum importance, on the "Connection" channel |
