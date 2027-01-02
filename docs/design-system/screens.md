# Screens

## Moving between them

```mermaid
flowchart LR
  subgraph Windows
    Setup -->|setup key| Pair[Pair your phone]
    Setup -->|without a relay, confirm| Pair
    Settings -->|without a relay, confirm| Pair
    Pair -->|phone scans| List[Notifications]
    List <--> Calls
    List <--> Find[Find phone]
    List <--> Screen
    List <--> Settings[Settings at the foot of the sidebar]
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

The pictures below are from the Windows checks, with a pretend phone and made-up
data. The pairing code is a placeholder.

| Screen | For |
| --- | --- |
| Setup | Paste a setup key from the relay's page, once, or connect without a relay (testing) after a warning |
| Pair your phone | Show the code for the phone to scan. Without a relay, also whether it works away from home, and **Stop testing** |
| Notifications | Search, filter, group and clear alerts, manage individual apps and refresh from the phone |
| Links, text and files | Send a link, text or files to the phone, read what it sent and follow the progress of each file |
| Calls | Recent calls from the phone, newest first, searchable by name or number and filterable by type |
| Photos | A grid of previews of the phone's latest pictures. One opens in the same view with Back and Save |
| Find phone | Ring the phone, and ask for its position on an OpenStreetMap map |
| Screen | View the phone screen after approval on the phone. Mute the phone's sound, pin the window, enter full screen, zoom or pan locally. The mode indicator shows when phone control is active, and the bar under the picture says whether typing goes to the phone. |
| Settings | Check connection diagnostics and notification access, choose phone alerts, check for updates, mute pop-ups, restore hidden or muted apps, control Do not disturb, sync the clipboard, toggle Start with Windows, unpair, turn connecting without a relay on or off under Testing, see the relay's state (with a warning for `ws://`) and the version (opened from the foot of the sidebar or the phone avatar) |
| Credits | Opened from About, at the end of Settings. The projects whose code the app uses, each with its licence and a link |

### Setup
![Setup](screens/windows/setup.png)

### Pair your phone
![Pair your phone](screens/windows/pairing.png)

### Notifications
![Notifications](screens/windows/notifications.png)

### Notifications in light mode
![Notifications in light mode](screens/windows/notifications-light.png)

### Reply
![Reply](screens/windows/reply.png)

### Incoming call
![Incoming call](screens/windows/incoming-call.png)

### Calls
![Calls](screens/windows/calls.png)

### Find phone
![Find phone](screens/windows/find-phone.png)

### Screen
![Screen](screens/windows/screen.png)

### Links, text and files
![Links, text and files](screens/windows/links-and-text.png)

### Photos
![Photos](screens/windows/photos.png)

### Settings
![Settings](screens/windows/settings.png)

### Settings, further down
![Settings, further down](screens/windows/settings-more.png)

### Connect without a relay (testing)
![The warning before connecting without a relay](screens/windows/direct-warning.png)

### Unpair
![Unpair](screens/windows/unpair.png)

### Collapsed sidebar
![Collapsed sidebar](screens/windows/sidebar-collapsed.png)

### Small window
![Small window](screens/windows/small-window.png)

### Small window with the sidebar open
![Small window with the sidebar open](screens/windows/small-window-sidebar.png)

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
