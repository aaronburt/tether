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

The Windows interface uses outline icons drawn in `index.html`: bell, phone, gear
and close, at 14 to 18px, in the colour of their text.

## The cord

| Where | Drawing |
| --- | --- |
| Android first screen | A long curved line ending in a dot |
| Android PC row, connected | An orange curve between two dots |
| Android PC row, anything else | A broken line in the secondary text colour |

The Windows app shows the same state with the dot on the phone avatar.

## Windows

| Component | Look | States |
| --- | --- | --- |
| Primary button | Action fill, 36px minimum, 4px corners, weight 600 | Disabled at 60% opacity, with the label saying what is happening, such as "Connecting" |
| Danger button | `#B23A17` fill, white text | As above, "Unpairing" |
| Quiet button | No fill | |
| Navigation item | Icon and label in secondary text | Hover fill; current item gets the selected fill and full text colour |
| Focus | 2px orange outline, 2px out | Buttons and text fields |
| Connection block | 34px round avatar, 13px dot, state and up to two lines of detail | Opens Settings |
| Notification row | 40px app icon, or initial in a tinted circle; title, app chip, time, text | Hover fill; text can be selected; no gap when there is no title |
| Settings row | Side fill, 8px corners, text at left, action at right | |
| Confirm dialog | Title, one sentence, actions at the right on a side-colour strip | Cancel has focus |
| Banner | Full width, centred | Update is navy with a white button; problem is red with a close button |

The window lists the newest 200 notifications and keeps them only while the app
runs.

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
| Windows toast | Title "App: title", or the app name alone; the text; the app's icon; no sound |
| Android ongoing notice | "Tether is linked to your desktops", minimum importance, on the "Connection" channel |
