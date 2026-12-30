# Screens

## Moving between them

```mermaid
flowchart LR
  subgraph Windows
    Setup -->|setup key| Pair[Pair your phone]
    Pair -->|phone scans| List[Notifications]
    List <--> Calls
    List <--> Find[Find phone]
    List <--> Screen
    List <--> Settings[Settings via sidebar or avatar]
    Calls <--> Settings
    Settings -->|Unpair, confirm| Setup
  end
  subgraph Android
    Access -->|access granted| Home
    Home -->|scan| Scan --> Home
    Home <--> Apps[Apps to mirror]
    Home -->|Unpair| Sheet[Unpair sheet] --> Home
  end
```

## Windows

The pictures below show the earlier sidebar and controls rendered at 960 by 540 in Chromium on Linux
with made-up data, so the font is not Segoe UI and the pairing code is a
placeholder.

| Screen | For |
| --- | --- |
| Setup | Paste a setup key from the relay's page, once |
| Pair your phone | Show the code for the phone to scan |
| Notifications | Search, filter, group and clear alerts, manage individual apps and refresh from the phone |
| Calls | Recent calls from the phone, newest first, searchable by name or number and filterable by type |
| Photos | A grid of previews of the phone's latest pictures. One opens in the same view with Back and Save (no picture yet) |
| Find phone | Ring the phone, and ask for its position on an OpenStreetMap map (no picture yet) |
| Screen | View the phone screen after approval on the phone. Pin the window, enter full screen, zoom or pan locally. The mode indicator shows when phone control is active. |
| Settings | Check connection diagnostics and notification access, choose phone alerts, check for updates, mute pop-ups, restore hidden or muted apps, control Do not disturb, toggle Start with Windows, unpair, see the relay's state (with a warning for `ws://`) and the version (opened from Settings or the phone avatar) |

### Setup
![Setup](screens/windows/setup.png)

### Pair your phone
![Pairing](screens/windows/pairing.png)

### Notifications
![Notifications](screens/windows/notifications.png)
![Notifications in dark mode](screens/windows/notifications-dark.png)

### No notifications yet
![Empty](screens/windows/empty.png)

### Offline
![Offline](screens/windows/offline.png)

### Settings
![Settings](screens/windows/settings.png)

### Unpair
![Unpair dialog](screens/windows/unpair.png)

### Update available
![Update banner](screens/windows/update.png)

## Android

Pictures from the device tests on a small emulator screen.

| Screen | For |
| --- | --- |
| Allow access | Explain why and open Android's notification access setting |
| Scan | Read the code on the PC |
| Home | See each PC's link, pair, send a test, switch ringing, location, replies, media controls and call log on or off, reach the app choice |
| Apps to mirror | Choose apps, or all of them |
| Unpair sheet | Confirm removing a PC |

| Allow access | Home | Home, dark | Apps to mirror |
| --- | --- | --- | --- |
| ![Allow access](screens/android/access.png) | ![Home](screens/android/home.png) | ![Home in dark mode](screens/android/home-dark.png) | ![Apps to mirror](screens/android/apps.png) |

There are no pictures yet of the scan screen, the unpair sheet or "All apps"
switched on.
