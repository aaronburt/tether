# Colour

## The choices and why

| Choice | Reason |
| --- | --- |
| Windows: the system's Mica background, WinUI's own greys and the user's accent colour, light and dark | The mockup the owner approved on 2027-01-02 |
| Android: navy action colour in light mode, orange in dark mode | No reason was recorded |
| Orange as the cord on Android and in the logo | The cord is the product's idea: a line between phone and PC, whole when linked and broken when not |

## Windows

Values with a percentage are see-through, so the window's Mica background shows
in them. They are WinUI's own, from its light and dark themes.

| Role | Light | Dark | Name |
| --- | --- | --- | --- |
| Behind a map or phone screen | `#F3F3F3` | `#202020` | `bg` |
| Content area beside the sidebar | white 50% | `#3A3A3A` 30% | `layer` |
| Card | white 70% | white 5% | `card` |
| Flyout on a map, open sidebar over the content | `#F9F9F9` | `#2C2C2C` | `flyout` |
| Selected item, initials | black 4% | white 6% | `sel` |
| Card edge | black 6% | black 10% | `stroke` |
| Divider | black 6% | white 8% | `divider` |
| Text | black 89% | `#FFFFFF` | `ink` |
| Secondary text | black 62% | white 77% | `soft` |
| Accent | The user's Windows accent, `#005FB8` by default | The same, `#60CDFF` by default | `ThemeBrush::Accent` |
| Text on accent | `#FFFFFF` | `#000000` | `on_act` |
| Blue container and text | `#E8F1FA`, `#004687` | `#263B57`, `#B8D4F7` | `blue`, `on_blue` |
| Orange container and text | `#FCE8DC`, `#7A3400` | `#5C2A08`, `#FFE0D1` | `orange`, `on_orange` |
| Banner | `#F7F7F7` | `#2E2E2E` | `notice` |
| Problem banner and its icon, missed call | `#FDE7E9`, `#C42B1C` | `#442726`, `#FF99A4` | `danger`, `on_danger` |
| Warning text | `#9D5D00` | `#FCE100` | `warning` |
| Charging battery, connected | `#0F7B0F` | `#6CCB5F` | `success` |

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
Android dark-mode action colour. The Windows app uses orange only
behind some initials.

## Status dot (Windows)

| State | Colour |
| --- | --- |
| Connected | `#0F7B0F`, dark `#6CCB5F` |
| Connecting or waiting for the phone | `#E8B93C` |
| Offline or refused | `#8C9AA8` |

The state is always written beside the dot, so colour is never the only signal.

## Initials

A circle behind an app's initial uses the blue, orange or grey container. The
app's name picks it, so an app keeps its colour.

## Contrast

Windows ratios computed with the WCAG formula over the plain window colour. Mica
shifts them a little with the wallpaper. Normal text needs 4.5.

| Pair | Light | Dark |
| --- | --- | --- |
| Text on card | 17.0 | 12.7 |
| Secondary text on card | 6.2 | 8.3 |
| Secondary text in the sidebar | 6.0 | 10.2 |
| Text on the default accent | 6.3 | 11.7 |
| Missed caller on content area | 5.4 | 7.3 |
| Warning text on card | 5.2 | 9.6 |
