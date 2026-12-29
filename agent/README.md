# Tether for Home Assistant

A Home Assistant app that pairs with your phone the same way a PC does, and
shows the phone as a device. It needs Home Assistant OS and the Mosquitto
broker app with the MQTT integration.

## Set up

1. In Home Assistant, open **Settings > Apps > App store**, choose
   **Repositories** and add `https://github.com/aaronburt/tether`.
2. Install **Tether**.
3. Under **Configuration**, enter a Mosquitto username and password.
4. Start it, open its web page and paste your relay's setup string, the one
   printed by `tether-relay setup`.
5. In the Tether app on your phone, scan the QR code. The phone lists it as
   **Home Assistant**.

## What you get

A device named **Tether phone**.

| Entity | What it does | Needs on the phone |
| --- | --- | --- |
| Notification | An event for each notification posted or removed | The apps you chose to share |
| Call | An event for each new call | **Share call log** |
| Connected | Whether the phone is reachable | |
| Ring phone, Stop ringing, Ringing | Rings the phone | **Ring this phone** |
| Locate, Location | Asks for one position and shows it on the map | **Share location** |
| Do not disturb | Switches it on and off | **Allow Do not disturb control** |

The switches on the phone apply to every paired device, PCs included. Home
Assistant records events and positions in its history, and anyone who can use
your Home Assistant or publish to your MQTT broker can ring the phone, locate
it and read its notifications.

Screen sharing is not available in Home Assistant.

## What the phone shares

The page shows whether ringing, location and Do not disturb control are switched
on, which apps have sent notifications since the app started, and how many calls
it has received. It links to the Home Assistant device made for the phone and
lists its entities.

## Managing devices

The web page lists every device on your relay, lets you rename or remove them,
and shows the setup string for adding a new one. This needs an up-to-date relay.
Anyone who can open the page can do all of this.

## Forgetting the pairing

Choose **Forget this pairing** on the web page before removing the app. It
removes the channel from your relay and the device from Home Assistant. Then
unpair **Home Assistant** on the phone.
