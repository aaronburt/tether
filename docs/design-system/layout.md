# Layout

## Windows window

The window first opens at 1120 by 630, which is 16:9, or smaller if the screen has
less room. It cannot shrink below 760 by 512. It remembers its size, position and
maximized state on exit.

```
+------------------------------------------------------------+
| (=) (logo) Tether                                      _ x | 48px
+-------------------+----------------------------------------+
| (o) Phone         | Page title        [ Search ]  actions  | 68px
|     Connected     |                                        |
|     battery, wifi | cards, scroll                          |
| Notifications     |                                        |
| Calls ...         |                                        |
|                   |                                        |
| Media player      |                                        |
| ----------------- |                                        |
| Privacy mode      |                                        |
| Settings          |                                        |
+-------------------+----------------------------------------+
  280px sidebar       the rest
```

Banners for an incoming call, a ringing phone, an update or a problem sit above the
page title. The setup screen has no sidebar: one 400px column, centred.

| Thing | Value |
| --- | --- |
| Sidebar | 280px. In windows narrower than 1008px, or when collapsed, it is 48px with icons only. In a narrow window the title bar's button opens it over the content until you choose a page, click outside or press Esc |
| Navigation item | 36px high, 16px symbol and label. The selected one has a fill and a 3px accent bar |
| Privacy mode and Settings | Always the last two items of the sidebar, in that order, below a divider |
| Search | In the page title's row on Notifications and Calls. 240px wide, down to 96px on Notifications when there is less room. At least 24px after the title |
| Content area | Its own layer with a rounded top left corner. 24px side and bottom padding |
| Cards | 4px corners, 1px edge, 16px side padding, 4px between cards of a group |
| Map and live screen | 8px corners, fills the content area |
| Settings page | Up to 1000px wide, rows at least 68px high |
| Buttons and fields | 32px high, 4px corners |
| Photos | Square tiles of at least 144px, 8px apart |
| Pairing code | 256px, or 44% of the window height if smaller, on a white tile with 16px padding, with the text at its right |

## Android screens

One column, portrait phone first. The app draws edge to edge and keeps content
clear of the status and navigation bars.

| Thing | Value |
| --- | --- |
| Header band | 24dp padding, reaches behind the status bar |
| Home content | 20dp sides, 16dp top and bottom, 12dp between blocks, scrolls |
| "Apps to mirror" card | Pinned to the bottom of Home, at least 72dp high |
| First screen | 28dp padding, 16dp between blocks, buttons pinned to the bottom |
| "Credits" card | In the Home list just before "Debug", at least 72dp high |
| "Debug" card | In the Home list just before "Dangerous", at least 72dp high |
| "Dangerous" card | Last in the Home list, at least 72dp high, title in the error colour |
| App list row | At least 64dp high, 40dp icon, 14dp gap, divider under each |
| Filled button | Full width, at least 52dp high |
| Outlined button | Full width, at least 48dp high |
| Corners | 8dp, except the Unpair button in a PC row, which is 4dp |
| Scan frame | 260dp square |
