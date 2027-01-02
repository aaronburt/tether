# Using the Windows app

What each part of [Tether for Windows](../windows/native/README.md) does once it is
installed and paired. Typing on the phone, its sound, files, the clipboard and
sign-in codes are in the [app's own guide](../windows/native/README.md).

Closing the window leaves Tether in the tray. Keys are kept in Windows Credential
Manager.

## Phone status

The top of the expanded sidebar shows the connected phone's name, battery
percentage, charging state and network type. A dash means the battery reading is
unavailable. With the sidebar collapsed, hover over the avatar for the details.

The readings update automatically. If the phone disconnects, the sidebar shows
the connection state alone.

## Notifications and calls

- Press **Ctrl+F** to search the current list. Filter by app in Notifications
  or by call type in Calls. Clear the filters to see everything again.
- **View** has two choices. **Group by app** collects alerts from the same app
  under a heading that you can fold. **Compact rows** makes the list shorter.
- Hover over an alert or tab to its **×** to dismiss it on both devices. Each app's
  heading can clear that app's alerts. **Clear all** changes to **Clear results**
  when you search or filter. It includes folded groups. Android can only dismiss
  clearable alerts that still match the selected ones.
- Right-click an alert or open **…** to mute its app's Windows pop-ups or
  hide that app here. Hidden alerts stay on the phone even when you clear
  the list. **Settings → Muted and hidden apps** restores one. These rules use the
  app name supplied by Android, so apps with identical names share a rule. Only the
  names and choices are saved for these rules.
- **Refresh notifications** requests the current alerts from the phone. If the phone
  cannot answer, the PC keeps its current list. Check the connection details under
  **Settings → Relay**, which also shows the last sync.
- Sidebar badges count unseen alerts and new missed calls in this session.

Tether remembers the sidebar, both **View** choices and the size, position and
maximized state of the window.

## Replying

Turn on **Allow replies from PCs** in Tether on Android. Hover over a
notification that can be answered, click the reply arrow, type and press
**Enter**. **Escape** closes the box.

Tether keeps your text and says so if a reply couldn't be sent, for example
because the notification has gone from the phone. If it couldn't confirm the
result, check the phone before sending again. Privacy mode hides the reply
button.

## Phone alerts and privacy

Hover over Tether in the Windows tray or open its menu to see the phone's
battery level and charging state. Under **Settings**, choose any of the following.
All are off by default.

- A low battery pop-up at 15% and charging pop-ups at 80% and 100%.
  Tether watches for the readings to cross a threshold while connected.
- A disconnect pop-up after 1, 2, 5, 10 or 30 minutes. Reconnecting cancels
  the pending alert. Muting or pausing pop-ups also silences phone alerts.

**Privacy mode**, above Settings in the sidebar, hides message previews, caller
names, numbers and the media player on this PC. The setting survives restarts.
Search is cleared and paused. App names and times stay visible. This applies to
new Windows pop-ups. Earlier pop-ups remain in Windows notification history. If
you share your phone screen, its contents remain visible.

## Connection diagnostics

**Settings** shows the round-trip time to the relay, how long the current encrypted
connection has lasted and the last successful notification sync. Its refresh button
checks notification access by requesting current notifications. Optional phone
controls are listed when off or unavailable.

## Connect without a relay (testing)

This is still being tested. Your phone connects straight to this PC, end-to-end
encrypted as always, and no relay is needed. It works only while the PC is awake and
Tether is running.

1. Turn it on under **Settings → Testing**, or with **Connect without a relay** on
   the first screen. Read the warning and choose **Turn on**.
2. Windows asks for an administrator's approval, to let your phone through its
   firewall.
3. Scan the new code with the newest Tether on your phone. Android 17 asks to find
   nearby devices; allow it, or the phone cannot connect at home.

To connect from outside your home, the router has to open a port. Tether asks it
through UPnP, which you may have to turn on in the router's settings. The app says
what came of it:

| It says | Means |
| --- | --- |
| **Your router opened the way in** | It should work anywhere. Turn off Wi-Fi on the phone to check |
| **Only works at home** | The reason is below it, such as a router that didn't answer |
| **This PC has no network** | Nothing can connect until it is back |

If your home's address changes, the app says that your phone doesn't know it. Unpair
on both and scan the new code.

**Turn off** closes the port and brings your relay pairing back. The firewall rule
"Tether direct connection (testing)" stays and lets nothing in while Tether does not
listen. You can delete it in Windows Defender Firewall, also after you uninstall
Tether.

## Media controls

Turn on **Allow media controls** in Tether on Android. When a player is active,
the sidebar shows its title, artist and artwork if available. Use the buttons
to play, pause or skip tracks. Unsupported actions are disabled. Play or pause
remains available in the collapsed sidebar.

The slider sets the phone's volume and follows changes made on the phone. With an
older phone app, or a player that can only go up and down, two buttons take its
place. While the phone's sound plays on this PC, the slider sets **Volume on this
PC** instead and the phone stays quiet. Tether remembers that volume.

## Incoming calls

With **Allow call control** on in the Android app, a ringing phone shows a
banner in the window and a Windows pop-up. **Silence** stops the ringing sound
and vibration, and **Decline** ends the call.

## Tray shortcuts

Right-click the tray icon to ring or stop the phone and control the phone's
Do not disturb when Android permits it. **Mute for 1 hour** pauses this PC's
notification pop-ups until the hour ends, you resume them or you quit Tether.
**Mute pop-ups** stays on across restarts. Both keep the list up to date.

## Find phone

**Find phone** in the sidebar rings the phone and shows where it is, once the
matching switch is on in the Android app. The map comes from
[OpenStreetMap](https://www.openstreetmap.org/copyright) and is downloaded while
the page is open.

## Links and text

**Links, text and files** lists what you share from the phone and sends to it once
**Receive links and text** is on there. The list is kept in memory only.

## Recent photos

**Photos** in the sidebar shows the phone's latest 48 pictures once **Share
recent photos** is on in the Android app. Opening one fetches the full picture,
and **Save** puts it in your Downloads folder. Previews stay in memory, and
privacy mode hides them.

## Screen sharing

Enable **Allow screen sharing** on the phone. Choose **Screen → Start** on the
PC and approve the request on the phone each time. **Stop** ends the session.

- Press **F11** or use the full screen button. **Esc** returns to the window.
  The pin keeps Tether above other windows. Leaving Screen or ending the
  stream releases both window modes.
- Use **−** and **+**, **Ctrl+−** and **Ctrl++**, or **Ctrl+wheel** over the
  image to zoom up to 400%. Click the percentage or press **Ctrl+0** to fit.
  Rotating the phone resets the view to fit.
- **View only** lets you drag a zoomed image around on this PC. For remote
  input, turn on **Allow screen control** and grant Tether Accessibility
  access on the phone.
- **Control on** sends taps, swipes, wheel scrolling and the three navigation
  buttons to the phone. After zooming in, choose **Pan** to move the view
  locally. **Pan only** suspends remote input until you turn Pan off or
  return to fit.
