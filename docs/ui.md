# Interface

Each app has its own platform's shape. The Windows app must look like a desktop
app, not a stretched phone app: a 16:9 window with a sidebar. The layout takes
after Discord's, but not its colours.

## Colours

| Role | Light | Dark |
| --- | --- | --- |
| Window chrome | `#EEF1F4` | `#1C232B` |
| Sidebar | `#F4F6F8` | `#202932` |
| Panel | `#E6EBF0` | `#1A222A` |
| Background | `#FFFFFF` | `#242C35` |
| Text | `#17212B` | `#EDF1F5` |
| Secondary text | `#576573` | `#A6B3C0` |
| Action | `#17324D` | `#FF8A57` |
| Accent (the cord) | `#E5622E` | `#FF8A57` |
| Destructive | `#B23A17` | `#B23A17` |

Both apps follow the system's light or dark setting. The icon source is
[desktop/app/icons/icon.svg](../desktop/app/icons/icon.svg), shared by both apps.

## Windows

- A sidebar with Notifications (Pair your phone until one is paired) and
  Settings. At its foot, a phone avatar with a status dot, the connection state
  and a line of detail. The avatar opens Settings.
- First run: one card asking for the relay's setup string.
- Pairing: a large QR code and one sentence on what to do.
- Notifications: newest first. Each row has the app's icon, or its initial on a
  tint, then the title, app name, time and text. No empty space is left when
  there is no title.
- Settings: the phone with Unpair, the relay and its state, and the version.
- Unpair asks for confirmation.
- Closing the window leaves the app in the tray.

## Android

- Before anything else, one screen that explains and asks for notification
  access.
- Home: the paired PCs, each with a cord drawn linked or broken, its state and
  Unpair. Then "Pair another PC", "Send test notification" and, at the bottom,
  "Apps to mirror" with a summary of the choice.
- Apps to mirror: an "All apps" switch above the list of apps.
- Unpair asks for confirmation in a bottom sheet.

## Wording

Say plainly what is happening and what the user can do about it, for example
"Offline. It misses anything sent until it is back."
