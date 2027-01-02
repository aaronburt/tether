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

The Windows interface uses Material Symbols (Outlined, filled for the selected
section), copied into `index.html` as SVG symbols at 18 to 22px in the colour of
their text. The app loads no icon font.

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
| Primary button | Accent fill, 36px, 4px corners | Disabled at half opacity, with the label saying what is happening, such as "Connecting" or "Checking" |
| Secondary button | Raised fill with an edge | Hover fill |
| Danger button | Danger container | As above, "Unpairing" |
| Navigation item | Icon and label in a list below the phone; privacy, Settings and collapse as icons at the foot. Each has a tooltip and an accessible name | Selected: fill, accent bar, filled icon. Pills count unread notifications, missed calls and unread shared items, and mark a live screen. Collapsed, only icons show |
| Focus | 2px accent outline on buttons and switches; an accent bottom edge on fields | |
| Connection block | 40px round avatar with a status dot, phone name and connection detail, then battery, power and network in one bordered row | Without live status, show connection state and detail. Clicking the avatar opens or leaves Settings, and it gains a ring while Settings is open |
| Battery | The fill follows the percentage. A dash indicates an unavailable reading | Charging and full colour the icon green. Otherwise 20% or less uses the warning colour |
| Media player | Card with artwork or a music icon, track and artist, volume and transport buttons | Unsupported actions are disabled. Collapsing leaves play or pause. Privacy mode hides it |
| Privacy mode | Sidebar button with a crossed eye and an On badge | Masks notification content and callers on this PC, clears and pauses search |
| Notification card | 36px app icon or initial (24px when compact), title, app chip, time and selectable text. Without a title, the app name is the title. Cards from one app group under a header with count, expander, options and Clear group | Hover or focus reveals reply, options and dismiss over the top right corner |
| View menu | Three dots beside Group, holding Compact notifications | A tick marks it on |
| Call card | 40px direction badge (danger container for missed), name or number, direction chip, time, optional duration | Duration omitted when `0` |
| Screen viewer | In-memory JPEG with fit, zoom, mute, full screen and always-on-top controls. The header shows mode, FPS, resolution and Stop while live | **View only** and **Pan only** move the zoomed image locally. **Control on** enables phone gestures and Back, Home and Recents. **Typing on** or **Click to type** beside them says whether the keyboard goes to the phone |
| Map | OpenStreetMap tiles, darkened by a filter in dark mode, with a card of actions, zoom buttons and attribution | |
| Settings card | Leading icon, title and detail, control at the right. Relay, diagnostics and notification access share one card | Relay warns on `ws://`. Do not disturb is disabled when offline, unavailable or turned on on the phone |
| Toggle switch | 40px by 20px pill checkbox (`switch` attribute with `role="switch"` fallback) | Disabled at half opacity while saving; no motion when reduced motion is requested |
| Confirm dialog | Title, one sentence, actions at the right below a divider | Cancel has focus |
| Banner | Full width, centred | Incoming call and update use the blue container, with Decline in the danger container; problem uses the danger container with a close button |

The window lists the newest 200 notifications and the newest 50 calls and keeps
them only while the app runs.

## Android

| Component | Look |
| --- | --- |
| Filled button | Action fill, full width, bold label |
| Outlined button | 1dp outline, full width. Disabled while a test is sending |
| PC row | Cord, name, state, outlined Unpair, divider below |
| Card | Side fill, 8dp corners |
| Test notification card | Title, what should happen, and a bold "Send" in the action colour that reads "Sent" for 2 seconds |
| "All apps" card | Header colour, with a switch that turns `Brand` orange when on |
| App row | App's own icon, name, Material switch. All switches are on and disabled while "All apps" is on |
| Unpair sheet | Bottom sheet with title, consequence, red button, "Keep paired" |

## Notifications outside the apps

| Where | Look |
| --- | --- |
| Windows toast | Title "App: title", or the app name alone; the text; the app's icon; no sound (suppressed for muted or hidden apps and during temporary or global mute) |
| Android ongoing notice | "Tether is linked to your desktops", minimum importance, on the "Connection" channel |
