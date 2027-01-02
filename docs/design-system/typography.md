# Typography

Both apps use the system's font. On Windows that is Segoe UI Variable, or Segoe UI
on Windows 10. On Android it is Roboto on most phones.

## Windows

The sizes are WinUI's type ramp. Emphasis is semibold.

| Use | Size and line height | Weight |
| --- | --- | --- |
| Page title, setup and pairing titles | 28px, 36px | Semibold |
| Empty-state heading | 20px, 28px | Semibold |
| Section heading, notification title, app and caller names | 14px, 20px | Semibold |
| Body, settings titles, navigation, buttons | 14px, 20px | Regular |
| Times, detail under a title, phone readings | 12px, 16px | Regular |
| Badges | 11px | Regular |

Symbols come from Segoe Fluent Icons, or Segoe MDL2 Assets on Windows 10, at 16px,
20px in settings and 12px beside captions. [glyphs.rs](../../windows/native/app/src/glyphs.rs)
names each one.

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
