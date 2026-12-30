# Design system

How Tether looks and behaves on Windows and Android. The values here are the ones
in the code, so change both together.

| File | Covers |
| --- | --- |
| [colour.md](colour.md) | Palette, roles, contrast and the reasons recorded for the choices |
| [typography.md](typography.md) | Fonts, sizes and weights |
| [layout.md](layout.md) | Window and screen structure, spacing, corners, shadows |
| [components.md](components.md) | Buttons, rows, dialogs, switches, icons, the logo and the cord |
| [screens.md](screens.md) | What every screen is for, how to move between them, and pictures |

## Principles

- Each app has its own platform's shape. The Windows app is a desktop app, a
  16:9 window with a sidebar, not a stretched phone app.
- The Windows app follows the owner's designs, which use the Windows 11 shape:
  a labelled navigation pane, cards and one blue accent.
- Say plainly what is happening and what the user can do about it.
- Show only what works in the current milestone.
- Follow the system's light or dark setting.

## Wording

| Do | Example |
| --- | --- |
| Name the state, then what it means | "Offline. It misses anything sent until it is back." |
| Say what a destructive action stops | "Notifications stop arriving. To pair again, your phone has to scan a new code." |
| Label buttons with the action | "Unpair", "Forget anyway", "Keep paired" |
| Say "PC" and "phone" | "Pair another PC" |

Use sentence case everywhere.

## Source files

| App | Where the values live |
| --- | --- |
| Windows | [style.css](../../desktop/app/ui/style.css), [fonts.css](../../desktop/app/ui/fonts.css), [index.html](../../desktop/app/ui/index.html), [app.js](../../desktop/app/ui/app.js), [tauri.conf.json](../../desktop/app/tauri.conf.json) |
| Android | [Theme.kt](../../android/app/src/main/kotlin/dev/tether/app/Theme.kt), [Parts.kt](../../android/app/src/main/kotlin/dev/tether/app/Parts.kt), the `*Screen.kt` files beside them, [scan.xml](../../android/app/src/main/res/layout/scan.xml) |
