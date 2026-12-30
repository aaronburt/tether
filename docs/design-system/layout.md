# Layout

## Windows window

The window first opens at 960 by 540, which is 16:9, and cannot shrink below 760 by 480.
It remembers its size, position and maximized state on exit.

```
+-----------------+------------------------------------------+
| (o) Phone       | page title                         48px  |
| Section icons   +------------------------------------------+
|                 |                                          |
|                 | content, scrolls                         |
|                 |                                          |
| Media player    |                                          |
| Utility icons   |                                          |
+-----------------+------------------------------------------+
  192px sidebar     the rest
```

Banners for an incoming call, an update or a problem sit above both columns. The setup screen has
no sidebar: a single card, 460px wide, centred on the chrome colour.

| Thing | Value |
| --- | --- |
| Sidebar width | 192px expanded, 60px collapsed |
| Phone status | Above the expanded icon strip. The phone name uses one line with an ellipsis. When collapsed, the avatar and battery percentage stay visible, with full details on hover |
| Navigation item | 17px icon in a 36px square button with 8px corners |
| Top bar | 48px high, 16px side padding, shadow `0 1px 2px` at 15% black |
| Notification row | 10px by 16px padding, 12px between icon and text. Compact mode uses 4px by 16px and a 10px gap |
| Search toolbar | 32px controls, 6px corners, 8px gap, 12px by 16px padding |
| Settings | 20px side padding, 16px inside each row |
| Card | 32px padding, shadow `0 8px 24px` at 25% black |
| Dialog | 420px wide, shadow `0 16px 40px` at 40% black, backdrop 70% black |
| Pairing code | 256px, or 48% of the window height if smaller, on a white tile with 12px padding |
| Corners | 4px for buttons, fields and navigation; 8px for cards, rows, dialogs and the code tile |

## Android screens

One column, portrait phone first. The app draws edge to edge and keeps content
clear of the status and navigation bars.

| Thing | Value |
| --- | --- |
| Header band | 24dp padding, reaches behind the status bar |
| Home content | 20dp sides, 16dp top and bottom, 12dp between blocks, scrolls |
| "Apps to mirror" card | Pinned to the bottom of Home, at least 72dp high |
| First screen | 28dp padding, 16dp between blocks, buttons pinned to the bottom |
| App list row | At least 64dp high, 40dp icon, 14dp gap, divider under each |
| Filled button | Full width, at least 52dp high |
| Outlined button | Full width, at least 48dp high |
| Corners | 8dp, except the Unpair button in a PC row, which is 4dp |
| Scan frame | 260dp square |
