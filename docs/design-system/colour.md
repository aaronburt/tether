# Colour

## The choices and why

| Choice | Reason |
| --- | --- |
| A layout like Discord's, without its colours | Decided by the owner. A version in Discord's greys and blurple was tried and rejected |
| Orange as the accent, drawn as a cord | The cord is the product's idea: a line between phone and PC, whole when linked and broken when not |
| Navy as the action colour in light mode, orange in dark mode | No reason was recorded |
| Blue-grey neutrals | No reason was recorded |
| Five pastel tints behind app initials | They tell apps apart when there is no icon. Why these five was not recorded |

## Shared palette

| Role | Light | Dark | Windows | Android |
| --- | --- | --- | --- | --- |
| Background | `#FFFFFF` | `#242C35` | `--bg` | `background`, `surface` |
| Text | `#17212B` | `#EDF1F5` | `--ink` | `onBackground`, `onSurface` |
| Secondary text | `#576573` | `#A6B3C0` | `--soft` | `onSurfaceVariant`, `outline` |
| Side surface | `#F4F6F8` | `#202932` | `--side` | `side` |
| Action | `#17324D` | `#FF8A57` | `--act` | `primary` |
| Text on action | `#FFFFFF` | `#17212B` | `--onact` | `onPrimary` |
| Destructive fill, with white text | `#B23A17` | `#B23A17` | `.danger` | `Danger` |

## Windows only

| Role | Light | Dark | Name |
| --- | --- | --- | --- |
| Window chrome, setup background | `#EEF1F4` | `#1C232B` | `--chrome` |
| Sidebar foot | `#E6EBF0` | `#1A222A` | `--panel` |
| Selected item, app name chip | `#DDE4EB` | `#303B47` | `--sel` |
| Hover | `#F4F6F8` | `#2C3540` | `--hover` |
| Text field | `#EEF1F4` | `#1C232B` | `--field` |
| Focus ring | `#E5622E` | `#FF8A57` | `--cord` |
| Warning text | `#8A5A00` | `#F3D779` | `--warning` |
| Charging or full battery | `#15704C` | `#75DBAA` | `--charging` |

## Android only

| Role | Light | Dark | Name |
| --- | --- | --- | --- |
| Header band and "All apps" card | `#12263A` | `#1A3048` | `deck` |
| Text on it | `#F4F6F8` | `#EDF1F5` | `onDeck` |
| Secondary text on it | `#A9BCCF` | `#A9BCCF` | `dim` |
| Dividers | `#DFE4E9` | `#384450` | `outlineVariant` |
| Error text | `#B23A17` | `#FF8A7A` | `error` |
| Scan screen background | `#08121E` | `#08121E` | `scan.xml` |

Theme roles not listed in `Theme.kt` keep Material 3's defaults.

## The orange

Three oranges are in use.

| Value | Where |
| --- | --- |
| `#FF7A45` | The logo's cord, a linked cord and the "All apps" switch on Android (`Brand`) |
| `#E5622E` | Windows light-mode focus ring and connected dot (also in dark mode), the cord on Android's first screen |
| `#FF8A57` | Dark-mode action colour, and the Windows dark-mode focus ring |

## Status dot (Windows)

| State | Colour |
| --- | --- |
| Connected | `#E5622E` |
| Connecting or waiting for the phone | `#E8B93C` |
| Offline or refused | `#8C9AA8` |

The state is always written beside the dot, so colour is never the only signal.

## Initial tints

`#A8E0C8`, `#FFC9A8`, `#B9D4FF`, `#F3D779`, `#D9C6F5`, with `#12263A` text. The
app's name picks the tint, so an app keeps its colour.

## Contrast

Ratios computed with the WCAG formula. Normal text needs 4.5 and graphics need 3.

| Pair | Ratio |
| --- | --- |
| Text on background, light and dark | 16.3 and 12.4 |
| Secondary text on background, light and dark | 6.0 and 6.6 |
| Secondary text on the light sidebar foot | 5.0 |
| Text on action, light and dark | 13.1 and 7.0 |
| White on destructive | 6.0 |
| Dim text on the light header band | 7.9 |
| Warning text on white | 5.9 |
| Orange `#E5622E` on white | 3.4, so use it for graphics and not for text |
