# Colour

## The choices and why

| Choice | Reason |
| --- | --- |
| Windows: neutral greys with one blue accent, light and dark | The owner's designs of 2026-12-30 |
| Android: navy action colour in light mode, orange in dark mode | No reason was recorded |
| Orange as the cord on Android and in the logo | The cord is the product's idea: a line between phone and PC, whole when linked and broken when not |

## Windows

| Role | Light | Dark | Name |
| --- | --- | --- | --- |
| Window and sidebar | `#F3F3F3` | `#202020` | `--bg`, `--side` |
| Card | `#FFFFFF` | `#2B2B2B` | `--card` |
| Raised button | `#FFFFFF` | `#323232` | `--raised` |
| Text field | `#FFFFFF` | `#272727` | `--field` |
| Selected item, chip | `#EAEAEA` | `#383838` | `--sel` |
| Divider and card edge | `#E5E5E5` | `#353535` | `--line` |
| Field bottom edge, switch outline | `#868686` | `#9E9E9E` | `--outline` |
| Text | `#1A1A1A` | `#FFFFFF` | `--ink` |
| Secondary text | `#5D5D5D` | `#C5C5C5` | `--soft` |
| Accent | `#005FB8` | `#60CDFF` | `--act` |
| Text on accent | `#FFFFFF` | `#001B2E` | `--onact` |
| Blue container and text | `#E8F1FA`, `#004687` | `#263B57`, `#B8D4F7` | `--blue`, `--onblue` |
| Orange container and text | `#FCE8DC`, `#7A3400` | `#5C2A08`, `#FFE0D1` | `--orange`, `--onorange` |
| Danger container and text | `#FDE7E9`, `#93000A` | `#5A1D22`, `#FFDAD6` | `--danger`, `--ondanger` |
| Warning text | `#8A5A00` | `#F3D779` | `--warning` |
| Charging battery | `#15803D` | `#22C55E` | `--charging` |

## Android

| Role | Light | Dark | Name |
| --- | --- | --- | --- |
| Background | `#FFFFFF` | `#242C35` | `background`, `surface` |
| Text | `#17212B` | `#EDF1F5` | `onBackground`, `onSurface` |
| Secondary text | `#576573` | `#A6B3C0` | `onSurfaceVariant`, `outline` |
| Side surface | `#F4F6F8` | `#202932` | `side` |
| Action | `#17324D` | `#FF8A57` | `primary` |
| Text on action | `#FFFFFF` | `#17212B` | `onPrimary` |
| Destructive fill, with white text | `#B23A17` | `#B23A17` | `Danger` |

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

`#FF7A45` is the logo's cord, a linked cord and the "All apps" switch on Android
(`Brand`). `#E5622E` is the cord on Android's first screen, and `#FF8A57` is the
Android dark-mode action colour. The Windows app uses no orange accent.

## Status dot (Windows)

| State | Colour |
| --- | --- |
| Connected | `#22C55E` |
| Connecting or waiting for the phone | `#E8B93C` |
| Offline or refused | `#8C9AA8` |

The state is always written beside the dot, so colour is never the only signal.

## Initials

A circle behind an app's initial uses the blue, orange or grey container. The
app's name picks it, so an app keeps its colour.

## Contrast

Windows ratios computed with the WCAG formula. Normal text needs 4.5.

| Pair | Ratio |
| --- | --- |
| Text on card, light and dark | 17.4 and 14.2 |
| Secondary text on card, light and dark | 6.6 and 8.2 |
| Secondary text on window, light and dark | 5.9 and 9.4 |
| Text on accent, light and dark | 6.3 and 9.8 |
| Text on danger container, light and dark | 7.9 and 9.9 |
