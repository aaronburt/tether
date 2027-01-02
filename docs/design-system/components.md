# Components

## Logo and icons

The logo is two dots joined by a hanging cord: white dots, a `#FF7A45` cord, on a
`#17324D` rounded square. The source is
[icon.svg](../../windows/native/app/icons/icon.svg).

| Use | Form |
| --- | --- |
| Windows app, tray | `icon.png` and `icon.ico` from the SVG |
| Android launcher | Adaptive icon: `icon_foreground.xml` on `#17324D`, also used as the themed icon |
| Android status bar | `status.xml`, the same shape in one colour |

The Windows interface uses the symbol font that comes with Windows, in the colour
of the text beside it. The app bundles no fonts.

## The cord

| Where | Drawing |
| --- | --- |
| Android first screen | A long curved line ending in a dot |
| Android PC row, connected | An orange curve between two dots |
| Android PC row, anything else | A broken line in the secondary text colour |

The Windows app shows the same state with the dot on the phone avatar.

Once the phone has sent its wallpaper colours, the avatar takes the middle one and
the phone glyph turns light or dark to stay readable. Until then it keeps the
accent colour.

## Windows

Buttons, switches, checkboxes, lists, expanders, menus, tooltips, the title bar
and the dialog are WinUI's own, with its hover, pressed, focus and disabled looks.

| Component | Look | States |
| --- | --- | --- |
| Accent button | The one main action of a page, such as Ring phone, Start, Send to phone or Continue | When disabled, the label says what is happening, such as "Connecting" |
| Standard button | Every other action with a label, such as Clear all, Refresh, Stop or Unpair | "Unpairing", "Checking" |
| Symbol button | 32px, no edge until hover. Each has a tooltip and an accessible name | A fill and the accent colour mark one that is on |
| Title bar | Sidebar button, logo and name | The sidebar button is hidden during setup |
| Search | Field in the page title's row on Notifications and Calls | Ctrl+F goes to it. Disabled in privacy mode |
| Navigation item | Symbol and label in a list below the phone, Privacy mode and Settings at the foot | Selected: fill and accent bar. Badges count unread notifications, missed calls and unread shared items, and mark a live screen. With icons only, a badge sits on the icon |
| Phone | 40px round avatar with a status dot, phone name and "Connected", then battery, power and network | Without live status, show connection state and detail. Clicking it opens or leaves Settings |
| Battery | The fill follows the percentage. A dash indicates an unavailable reading | Charging and full colour the icon green. Otherwise 20% or less uses the warning colour |
| Media player | Card with artwork or a music symbol, track and artist, transport buttons and a volume slider. Two volume buttons replace the slider when the phone can't take an exact level. While the phone's sound plays here, a caption says so, the speaker symbol mutes and the slider sets this PC's volume, dimmed while muted | Unsupported actions are disabled. With icons only, it leaves play or pause. Privacy mode hides it |
| Bigger player | Opened by the artwork, which shows an expand symbol on hover. A card of at most 640px over the dimmed window: 216px cover, title, artist and app, a position slider with the time passed and the length, transport buttons with play or pause in the accent colour, and the volume | "Live stream" replaces the slider for a stream, a plain bar when the player can't jump, and nothing when no length is shared. The cross, Esc or a click beside it closes it |
| Privacy mode | Sidebar row with a crossed eye, above Settings. When on: accent colour symbol, fill and "On" | Masks notification content and callers on this PC, clears and pauses search |
| App group | 20px logo or initial, name, count and a chevron above its cards | Hover or focus reveals options and "Clear on PC and phone" |
| Notification card | Title and time, then the selectable text. Without a title, the text starts the card. Ungrouped cards show the app above | Hover or focus puts reply, options and dismiss where the time is |
| View menu | Group by app, Compact rows | A tick marks each that is on |
| Call row | 36px initial or person symbol, name or number, kind with its symbol, time, optional duration. A heading starts each day | A missed caller's name is red. Duration omitted when `0` |
| Call filter | Tabs: All, Missed, Incoming, Outgoing, Rejected | |
| Shared row | Symbol for link, text or file, then the text or name and its state | Moving files show a progress bar. Actions are symbols at the right |
| Screen viewer | The picture over a bar: Back, Home and Recents, the typing hint, zoom, pan, mute, always on top and full screen. The page title's row shows the mode, frames per second, size and Stop | **View only** and **Pan only** move the zoomed image locally. **Control on** enables phone gestures and Back, Home and Recents. **Typing on** or **Click to type** says whether the keyboard goes to the phone |
| Map | OpenStreetMap tiles, darkened in dark mode, with the place at the bottom left, zoom and centre at the top right and the attribution at the bottom right | |
| Settings row | Symbol, title and detail, control at the right. Switches have On or Off written beside them | Relay, battery alerts, and muted and hidden apps unfold. The relay warns on `ws://`. Do not disturb is disabled when offline, unavailable or turned on on the phone |
| Confirm dialog | Title, one sentence, two buttons | Cancel is the default |
| Banner | Symbol, heading, text and actions in one 48px row above the page title | Incoming call, ringing and update are grey. A problem is red, with a close button. An update can be put off until the next start and stays in Settings |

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
