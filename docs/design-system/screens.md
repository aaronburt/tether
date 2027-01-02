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
    Settings <--> Credits
    Calls <--> Settings
    Settings -->|Unpair, confirm| Setup
  end
  subgraph Android
    Access -->|access granted| Home
    Home -->|scan| Scan --> Home
    Home <--> Apps[Apps to mirror]
    Home <--> PhoneCredits[Credits] <--> Licence
    Home <--> Debug
    Home <--> Dangerous
    Home -->|Unpair| Sheet[Unpair sheet] --> Home
  end
```

## Windows

The pictures below are rendered at 960 by 540 in Chromium on Linux with made-up
data, so the pairing code and photos are placeholders.

| Screen | For |
| --- | --- |
| Setup | Paste a setup key from the relay's page, once |
| Pair your phone | Show the code for the phone to scan |
| Notifications | Search, filter, group and clear alerts, manage individual apps and refresh from the phone |
| Links and text | Send a link or text to the phone, and read what it sent. In the native app it is **Links, text and files**, which also sends files and shows the progress of each one |
| Calls | Recent calls from the phone, newest first, searchable by name or number and filterable by type |
| Photos | A grid of previews of the phone's latest pictures. One opens in the same view with Back and Save |
| Find phone | Ring the phone, and ask for its position on an OpenStreetMap map |
| Screen | View the phone screen after approval on the phone. Mute the phone's sound, pin the window, enter full screen, zoom or pan locally. The mode indicator shows when phone control is active, and the bar below says whether typing goes to the phone. |
| Settings | Check connection diagnostics and notification access, choose phone alerts, check for updates, mute pop-ups, restore hidden or muted apps, control Do not disturb, sync the clipboard, toggle Start with Windows, unpair, see the relay's state (with a warning for `ws://`) and the version (opened from Settings or the phone avatar) |
| Credits | In the native app, opened from the end of Settings. The projects whose code, fonts and icons it uses, each with its licence and a link |

### Setup
![Setup](screens/windows/setup.png)

### Pair your phone
![Pair your phone](screens/windows/pairing.png)

### Notifications
![Notifications](screens/windows/notifications.png)

### Notifications in light mode
![Notifications in light mode](screens/windows/notifications-light.png)

### No notifications yet
![No notifications yet](screens/windows/empty.png)

### Calls
![Calls](screens/windows/calls.png)

### Find phone
![Find phone](screens/windows/find-phone.png)

### Screen
![Screen](screens/windows/screen.png)

### Links and text
![Links and text](screens/windows/links-and-text.png)

### Photos
![Photos](screens/windows/photos.png)

### Offline
![Offline](screens/windows/offline.png)

### Settings
![Settings](screens/windows/settings.png)

### Unpair
![Unpair](screens/windows/unpair.png)

### Update available
![Update available](screens/windows/update.png)

### Collapsed sidebar
![Collapsed sidebar](screens/windows/collapsed.png)

## Android

Pictures from the device tests on a small emulator screen.

| Screen | For |
| --- | --- |
| Allow access | Explain why and open Android's notification access setting |
| Scan | Read the code on the PC |
| Home | See each PC's link, pair, send a test, switch ringing, location, replies, media controls and call log on or off, reach the app choice |
| Apps to mirror | Choose apps, or all of them |
| Credits | The projects whose code the app uses. One opens its licence and a link to its page |
| Debug | Send test notifications of each kind to the connected PCs, and clear them |
| Dangerous | Settings that use Shizuku, each with a warning before it turns on: sensitive notifications on Android 15 and later, and sharing the clipboard |
| Unpair sheet | Confirm removing a PC |

| Allow access | Home | Home, dark | Apps to mirror | Debug |
| --- | --- | --- | --- | --- |
| ![Allow access](screens/android/access.png) | ![Home](screens/android/home.png) | ![Home in dark mode](screens/android/home-dark.png) | ![Apps to mirror](screens/android/apps.png) | ![Debug](screens/android/debug.png) |

There are no pictures yet of the scan screen, the unpair sheet or "All apps"
switched on.
