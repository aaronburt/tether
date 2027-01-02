# Layout

## Windows window

The window first opens at 960 by 540, which is 16:9, and cannot shrink below 760 by 480.
It remembers its size, position and maximized state on exit.

```
+---------------------+--------------------------------------+
| (o) Phone           | (icon) page title   actions     56px |
| battery    network  +--------------------------------------+
| Notifications       |                                      |
| Calls ...           | cards, up to 896px wide, scroll      |
|                     |                                      |
| Media player        |                                      |
| Utility icons       |                                      |
+---------------------+--------------------------------------+
  256px sidebar         the rest
```

Banners for an incoming call, an update or a problem sit above both columns. The setup screen has
no sidebar: a single card, 448px wide, centred on the window.

| Thing | Value |
| --- | --- |
| Sidebar width | 256px; 216px in windows narrower than 900px; 61px collapsed |
| Short windows | At 640px high or less the header is 48px and the sidebar tightens, so every button fits at 480px |
| Navigation item | 36px high (32px in short windows), 20px icon and label. The selected one has a fill and a 4px accent bar |
| Top bar | 56px high, 24px side padding, divider below |
| Cards | 8px corners, 1px edge, 16px padding. Page padding 24px, 16px in narrow windows |
| Buttons and fields | 36px high, 4px corners |
| Dialog | 420px wide, shadow `0 16px 40px` at 40% black, backdrop 60% black |
| Pairing code | 256px, or 44% of the window height if smaller, on a white tile with 12px padding |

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
