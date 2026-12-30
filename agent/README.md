# Tether for Home Assistant

A Home Assistant app that pairs with your phone the same way a PC does, and
shows the phone as a device. It needs Home Assistant OS and the Mosquitto
broker app with the MQTT integration.

## Set up

1. In Home Assistant, open **Settings > Apps > App store**, choose
   **Repositories** and add `https://github.com/aaronburt/tether`.
2. Install **Tether**.
3. Under **Configuration**, enter a Mosquitto username and password.
4. On your relay's `/admin` page, create a setup key for Home Assistant. Start
   the app, open its web page and paste the key.
5. In the Tether app on your phone, scan the QR code. The phone lists it as
   **Home Assistant**.

## What you get

A device named **Tether phone**.

| Entity | What it does | Needs on the phone |
| --- | --- | --- |
| Notification | An event for each notification posted or removed | The apps you chose to share |
| Call | An event for each new call | **Share call log** |
| Connected | Whether the phone is reachable | |
| Battery | The battery level in percent. Keeps the last reading while the phone is unreachable | |
| Charging | On while the phone charges or is full on the charger. Keeps the last reading too | |
| Ring phone, Ringing | A switch that rings the phone. It goes off by itself when the ringing ends | **Ring this phone** |
| Locate, Location | Asks for one position and shows it on the map | **Share location** |
| Auto pull location, Location interval | Asks for a new position on a schedule | **Share location** |
| Do not disturb | Switches it on and off | **Allow Do not disturb control** |

The switches on the phone apply to every paired device, PCs included. Home
Assistant records events and positions in its history, and anyone who can use
your Home Assistant or publish to your MQTT broker can ring the phone, locate
it and read its notifications.

Screen sharing is not available in Home Assistant.

## Following the phone

**Location** is a device tracker, so it works with zones and home or away. To
use it for a person, open **Settings > People**, choose the person and add the
tracker.

**Auto pull location** is off until you switch it on. It then asks the phone for
a position straight away and again every **Location interval**, 15 minutes by
default and anything from 1 to 1440. Each request makes the phone take a fix, so
a shorter interval uses more battery. Nothing is asked while the phone is
unreachable or **Share location** is off.

## What the phone shares

The page shows whether ringing, location and Do not disturb control are switched
on, which apps have sent notifications since the app started, and how many calls
it has received. It links to the Home Assistant device made for the phone and
lists its entities.

## Forgetting the pairing

Choose **Forget this pairing** on the web page before removing the app. It
removes the channel from your relay and the device from Home Assistant. Then
unpair **Home Assistant** on the phone.
