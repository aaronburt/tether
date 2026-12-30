# Typography

The Windows app bundles Inter for text and Red Hat Mono for times, numbers and
addresses, in [fonts](../../desktop/app/ui/fonts) with their licences. It
downloads no font at run time. Scripts Inter's bundled files lack fall back to
Segoe UI. Android uses the system default, Roboto on most phones.

## Windows

The base is 14px with a 20px line height. Emphasis is weight 600.

| Use | Size | Weight |
| --- | --- | --- |
| Page title, dialog and setup titles | 20px | 600 |
| Empty-state heading, diagnostics value | 16px | 600 |
| Body, notification title, settings row title | 14px | 400, 600 for titles |
| Navigation, buttons, detail text in rows | 13px | 600 for navigation and buttons, 400 for detail |
| Chips, connection detail, phone readings | 12px | 500 |
| Times, numbers, sync status, relay address | 12px Red Hat Mono | 400 |

## Android

Sizes are in `sp`, so they follow the user's text size. Text with no size set
takes Material 3's `bodyLarge`, 16sp.

| Use | Size | Weight |
| --- | --- | --- |
| Headline on the first screen | 36sp, line height 40sp | Bold |
| App name in the header | 32sp | Bold |
| Back arrow and the chevron on "Apps to mirror" | 24sp and 28sp | Regular |
| Scan screen title | 24sp | Bold |
| Screen title, sheet title | 22sp | Bold |
| First screen lead | 17sp | Regular |
| Card title, PC name | 17sp | Bold |
| App name in the list, body | 16sp | Regular |
| Detail and status under a title | 13sp | Regular |
| Button labels | Material 3 `labelLarge`, 14sp | Medium, Bold on the filled button |
