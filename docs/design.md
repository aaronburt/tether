# Design

```
phone  <-- WebSocket -->  relay  <-- WebSocket -->  desktop
   \______________ end-to-end encrypted session ______________/
```

`core/` holds the encryption and message format. The relay and desktop use it
directly. Android builds it with `cargo-ndk` and calls it from Kotlin through
UniFFI. Each app does its own WebSocket networking.

The relay is not trusted with content. It routes frames by channel and cannot
read them. The Windows app can also be reached
[without a relay](#without-a-relay-testing), as a test.

## Secrets and identifiers

| Value | Made by | Held by | Purpose |
| --- | --- | --- | --- |
| Admin password | The owner | Owner, relay (hash in memory, password in its environment) | Adds, lists, names and removes channels on `/admin` |
| Setup key token | Relay, when the owner adds a device | Owner until it is pasted, relay (hashed) | Claims one new channel, once |
| Channel ID and token | Relay | Desktop, phone, relay (token hashed) | Join one channel |
| Desktop keypair | Desktop, per pairing | Desktop; the phone gets the public key | Identifies the desktop |
| Pre-shared secret | Desktop, per pairing | Desktop, phone | Proves the phone had the QR code |
| Phone keypair | Phone, per desktop | Phone; the desktop gets the public key | Identifies the phone |

The setup key (`tether-key:1:...`) carries the relay address, channel ID and a
one-time token.
The pairing code in the QR (`tether-pair:1:...`) carries the relay address,
channel ID, channel token, desktop public key and pre-shared secret.

The desktop keeps its pairing in Windows Credential Manager. The phone keeps its
list of pairings in a file encrypted with an Android Keystore key. On Android,
a failure to read or decrypt that file falls back to an empty list; this risk
is accepted for milestone 1.

## Pairing

1. The owner adds a device on the relay's `/admin` page. The relay makes a
   channel and shows its setup key once.
2. The key is pasted into the desktop, which sends `claim`. The relay answers
   `claimed` with a new channel token and forgets the one in the key. Until then
   the channel accepts no `join`, and after it the key claims nothing.
3. The desktop makes its keypair and pre-shared secret and shows the pairing
   code as a QR code.
4. The phone scans it and makes a new keypair for that desktop.
5. After the first encrypted `hello` decrypts, the desktop saves the phone's
   public key, stops showing the code and refuses any other key.

Unpairing on the desktop sends `leave` with its own channel ID and token, which
removes that channel, and forgets the keys. Unpairing on the phone only forgets
them on the phone.

## Services

A service such as the [Home Assistant agent](../agent/README.md) pairs exactly
like a desktop: from its own setup key, with its own channel, keys and QR code.
Its `welcome` also carries `name:<display name>` (at most 27 bytes, no control
characters), which the phone shows for that pairing until the user renames it.
It only asks for the features it uses (`calls`, `phone-status`, `ring`,
`location`, `dnd`). No service-specific behaviour is in the phone, the desktop
or the relay.

## Managing devices

Clients cannot add, list, name or remove channels; they can only `claim`,
`leave` and `join` a channel whose token they hold. The relay serves a page at
`/admin` when `TETHER_ADMIN_PASSWORD` is set to at least 16 characters, and
answers 404 otherwise. It adds channels, lists each one's ID, name, time added,
whether its setup key is still unused and whether a phone or desktop is
connected, names them (at most 40 characters, no control characters) and removes
them. It cannot read what they send. Names are stored unencrypted on the relay,
and channel tokens are never listed. Every request carries the password; there
are no cookies or sessions. Wrong passwords are logged and not rate limited, so
the password should be long and random. The password and new setup keys travel
in plaintext unless a reverse proxy provides HTTPS.

A phone holds the channel token from the pairing code, so it could also `leave`
that channel, which affects no other.

Channels made by an earlier relay keep their tokens and need no new pairing.

## Connection

1. Each side opens a WebSocket and sends a `join` text message with the protocol
   version, role, channel ID and token.
2. The relay answers `joined`, tells each side when the other arrives or leaves
   (`peer`), and forwards binary frames untouched.
3. The phone starts `Noise_IKpsk2_25519_ChaChaPoly_BLAKE2s`. The prologue is
   `tether`, the protocol version and the channel ID.
4. The desktop replies. The phone sends an encrypted `hello`, in
   [parts](#feature-limit) if it has many features.
5. A frame that fails to decrypt or decode ends the session. Each new connection
   does a new handshake and gets new session keys.

Failed connections are retried with a delay that doubles up to 60 seconds.
`wss://` is the normal transport. `ws://` is for a LAN or development; over
`ws://`, Noise still encrypts every session frame, but the channel `token`
(during claim, leave and join) travels in plaintext JSON. Android keeps `usesCleartextTraffic` enabled so LAN and development
`ws://` relays continue to work.

Windows measures relay latency with a WebSocket ping after joining and
on relay heartbeats, at least 15 seconds apart. The payload is an eight-byte
sequence number. Only the matching pong updates the PC-to-relay round trip.
Link uptime starts with the encrypted session. Notification access reflects
the latest notification refresh result.

## Without a relay (testing)

```
phone  <-- WebSocket over TCP -->  PC
```

Off by default in the Windows app, behind a warning. While it is on, the app itself
listens and the phone connects straight to it. The relay pairing is kept and unused
until it is turned off again. Only the paired PC changes: the phone's other pairings
go on through their relays. The relay knows nothing of this.

The QR then holds another code, `tether-direct:1:...`: one to four addresses of the
PC (IP and port), a channel ID, the desktop public key and the pre-shared secret,
all new for this pairing. There is no token, as no relay has to be convinced. The
channel ID is random and only binds the handshake. An older phone app refuses this
code.

The session is the one above: the same Noise pattern, prologue, `hello` and
messages. Only the steps before it differ, and nothing is ever sent in the clear
except the handshake:

1. The PC opens a TCP port it picked at random between 20000 and 45000 and keeps.
2. The phone opens a WebSocket to every address at once and uses the first that
   answers. It sends no `join`. Its first frame is the first handshake message.
3. The PC answers only if that message was made for its public key. Anything else,
   such as text, a wrong prologue or another key, closes the connection without a
   reply.
4. Once the encrypted `hello` decrypts, the connection is proven. The first phone to
   prove itself is saved, the code disappears and every other key is refused from
   the first message on.
5. A newly proven connection of the same phone replaces the old one, so a phone that
   changes networks is not kept waiting.

Anyone on the internet may be able to reach the port, so the PC gives a connection
10 seconds to prove itself and holds at most 16 unproven ones, 4 of them from one
address. More are dropped. Unproven connections never disturb the proven one.
Someone who fills those 16 places can keep the phone from reconnecting, but cannot
read or send anything.

The PC pings every 20 seconds, as the relay does, and both sides reconnect after 60
seconds of silence.

### Reaching the PC

- **Windows Firewall.** Blocks new programs, so the app adds a rule for its own
  program and its one TCP port. Windows asks for an administrator's approval once.
  The rule covers private, public and domain networks, as Windows calls many home
  networks public. Turning the mode off closes the port but leaves the rule, which
  then lets nothing in. Without approval the mode stays off.
- **Router.** The app asks it with UPnP to forward the same port for one hour and
  renews that every 10 minutes. It takes the forward back when the mode is turned
  off or Tether quits; after a crash it ends by itself within the hour. Some routers
  take only forwards without an end, which then stay until they are removed. If
  the port is taken by another device, the app does not replace that forward.
- **Limits.** If the router does not answer, refuses, or has no public address of
  its own (a second router, or a provider that shares addresses), the app says that
  it only works at home and why. A yes from the router is not proof, as the
  provider can still block the port. Only a try from outside shows it.
- **Addresses.** The code holds the PC's address at home and the router's public
  one. When either changes, the phone needs a new code; the app says so. It only
  works while the PC is awake and Tether is running.

## Messages

JSON inside the encrypted frame, one message per frame, within Noise's
65,535-byte limit. Every message has a random `id`. Unknown types and unknown
fields are rejected, and each side may send only its own types. The
`clipboard.*` types and the `file.*` types except `file.state` are the only ones
that both sides may send.

| `type` | Direction | Other fields |
| --- | --- | --- |
| `hello` | Phone to desktop | `features` |
| `welcome` | Desktop to phone | `features` |
| `notification.posted` | Phone to desktop | `key`, `app`, `title`, `text`, `time` |
| `notification.removed` | Phone to desktop | `key` |
| `notification.dismiss` | Desktop to phone | `items`, 1–16 notification keys and posting times |
| `notification.replyable` | Phone to desktop | `key`, `time`, `replyable` |
| `notification.reply` | Desktop to phone | `key`, `time`, `text` (nonblank, at most 4,096 bytes) |
| `notification.replied` | Phone to desktop | `of`, `result` (`sent`, `gone`, `off` or `failed`) |
| `notifications.pull` | Desktop to phone | |
| `notifications.item` | Phone to desktop | `of`, `notification` (key, app, title, text, time) |
| `notifications.complete` | Phone to desktop | `of`, `available` |
| `app.icon` | Phone to desktop | `app`, `png` (base64, at most 32 KiB decoded) |
| `call.logged` | Phone to desktop | `key`, `number`, `name`, `kind`, `time`, `duration` |
| `phone.colors` | Phone to desktop | `colors` (up to 3 numbers, each `0x000000` to `0xFFFFFF`) |
| `phone.status` | Phone to desktop | `status` with `name`, `battery`, `power` and `network` |
| `phone.find` | Phone to desktop | `ring`, `ringing`, `location` (booleans) |
| `phone.ring` | Desktop to phone | `ring` (start or stop) |
| `phone.locate` | Desktop to phone | |
| `phone.location` | Phone to desktop | `of`, `fix` (`latitude_e7`, `longitude_e7`, `accuracy`, `time`) or `null` |
| `media.state` | Phone to desktop | `state` (current player or `null`) |
| `media.control` | Desktop to phone | `session`, `action` |
| `media.volume` | Phone to desktop | `volume` (`session`, `level`, `max`) or `null` |
| `media.set_volume` | Desktop to phone | `session`, `level` |
| `dnd.set` | Desktop to phone | `on` (boolean) |
| `dnd.state` | Phone to desktop | `available`, `on`, `can_turn_off` (booleans) |
| `text.send` | Desktop to phone | `text` |
| `text.shared` | Phone to desktop | `text` |
| `text.received` | Phone to desktop | `of`, `accepted` (boolean) |
| `text.state` | Phone to desktop | `receive` (boolean) |
| `call.state` | Phone to desktop | `state` (`available` and `incoming`, the ringing call or `null`) |
| `call.control` | Desktop to phone | `call`, `action` (`decline` or `silence`) |
| `screen.start` | Desktop to phone | |
| `screen.stop` | Desktop to phone | |
| `screen.state` | Phone to desktop | `allowed`, `status`, `can_control`, `width`, `height` |
| `screen.frame` | Phone to desktop | `frame_id`, `chunk`, `total`, `width`, `height`, `data` (base64 JPEG, at most 45 KiB decoded) |
| `screen.video` | Phone to desktop | `frame_id`, `chunk`, `total`, `width`, `height`, `key`, `data` (base64 H.264, at most 45 KiB decoded) |
| `screen.seen` | Desktop to phone | `frame_id` |
| `screen.refresh` | Desktop to phone | |
| `sound.state` | Phone to desktop | `allowed` (boolean) |
| `sound.playing` | Phone to desktop | `playing` (boolean) |
| `sound.packets` | Phone to desktop | `packets`, 1–4 AAC packets (base64, 1–1,536 bytes each decoded) |
| `screen.control` | Desktop to phone | `control` (`tap`, `swipe`, `back`, `home`, `recents`, `text` or `key`) |
| `photos.state` | Phone to desktop | `available` |
| `photos.pull` | Desktop to phone | |
| `photos.item` | Phone to desktop | `of`, `photo` (number), `time`, `thumbnail` (base64 JPEG, at most 32 KiB decoded) |
| `photos.complete` | Phone to desktop | `of`, `available` |
| `photos.get` | Desktop to phone | `photo`, `from` (chunk number), `count` (1–8) |
| `photos.chunk` | Phone to desktop | `of`, `chunk`, `total`, `data` (base64, at most 45 KiB decoded) |
| `photos.failed` | Phone to desktop | `of` |
| `clipboard.state` | Both ways | `send`, `receive` (booleans), from the sender's point of view |
| `clipboard.text` | Both ways | `data` (UTF-8 text in base64, 1 byte to 45 KiB decoded) |
| `file.state` | Phone to desktop | `receive` (boolean) |
| `file.offer` | Both ways | `file` (32 hex digits), `name` (at most 255 bytes, no path), `size` (at most 64 GiB) |
| `file.get` | Receiver to sender | `file`, `from` (chunk number), `count` (1–12) |
| `file.chunk` | Sender to receiver | `file`, `chunk`, `data` (base64, at most 45 KiB decoded) |
| `file.digest` | Sender to receiver | `file`, `sha256` of the whole file |
| `file.end` | Both ways | `file`, `result` (`saved`, `off`, `no_space`, `failed` or `cancelled`) |
| `ack` | Desktop to phone | `of` |

Long text is cut to fit. For `call.logged`, `key` is at most 512 bytes,
`number` at most 64 bytes and `name` at most 128 bytes; `kind` is one of
`incoming`, `outgoing`, `missed`, `rejected`, `blocked`, `voicemail` or `other`,
`time` is Unix milliseconds and `duration` is seconds. The phone keeps up to 100
unacknowledged notification messages in memory and resends them after
reconnecting. `call.logged` skips that queue so call updates cannot crowd out
notifications; instead, reconnecting resends the phone's latest 50 calls. The
desktop remembers recent IDs and shows a resent message once. Icons and calls
are sent only to a desktop that asks for them (`"icons"`, `"calls"`) through
`hello` and `welcome`.

The phone sends a notification that alerts, meaning Android gives it default
importance or higher, as soon as it is posted. It holds a new silent one for 5
seconds and sends it only if it is still there, so brief background work does
not reach a PC. Changes while it is held replace the content
without restarting the wait, and a response to `notifications.pull` leaves it
out. The phone keeps its processor awake during the wait.

The phone never sends work in progress, however long it lasts. That means a
notification that is ongoing or belongs to a foreground service, has an
unfinished progress bar, or is silent and in Android's progress or service
category. Android's journey style (`ProgressStyle`), used for deliveries and
rides, is exempt from the last two. Android can clear the ongoing and foreground
service flags when a service ends, so a notification that keeps the title and
text it had as work stays on the phone until it changes. Android can also delay
showing a new service's notification for several seconds. If the service ends
first and leaves its notification behind, the phone never sees the flag, so
only the 5 second wait and the progress and category rules apply. If a mirrored
notification turns into work, the phone withdraws it from the PCs.

When both peers negotiate `"dismiss"`, the desktop can dismiss one notification,
a group, filtered results or all visible apps. It checks the selection against
its current list, excludes apps hidden on this PC and sends the matching items
in encrypted batches. Each item contains `key` (1–512 bytes) and `time`
(Unix milliseconds). Requests expire with the session. The desktop removes
matching entries after sending. Android only cancels active, clearable
notifications that it mirrored, still allows and whose key and posting time
match. Android's removal events update the other paired desktops. Delivery is
best effort if the link drops or Android revokes notification access.

### Replies

**Allow replies from PCs** is off by default on the phone. When both peers
negotiate `"reply"` and the switch is on, the phone sends
`notification.replyable` for each mirrored notification with an Android action
that takes typed text. It withdraws the offer with `replyable: false` when the
action or the switch goes. The Home Assistant agent does not request this
feature.

A `notification.reply` names one notification by `key` and posting `time`. The
phone answers `off` if the switch is off and `gone` unless it offered exactly
that pair. Android then checks that the notification is still active, still
allowed, and has the title and text that were mirrored, and only then fills in
the app's own reply action. `sent` means that the app accepted the action, not
that the message was delivered. `failed` means the action could not be run.

Replies are never queued or resent, so a message cannot go out twice. The PC
reports a reply as unconfirmed if no answer arrives within 15 seconds or the
link drops, and keeps the typed text after any failure.

`phone.colors` carries the main colours of the phone's home screen wallpaper,
read from Android's `WallpaperColors`, which needs no permission. The image
itself is never read or sent. It goes only to a desktop that asks for
`"colors"`, again after each reconnect and when the colours change, and skips
the retry queue. An empty list means the wallpaper reports no colours.

When both peers negotiate `"phone-status"` in `hello` and `welcome`, the phone
sends its latest `phone.status` after connecting and whenever a reading changes.
Each update replaces the previous one. It needs no acknowledgement or retry
queue. Each PC keeps the readings in memory and clears them on disconnect.
The Home Assistant agent publishes only `battery` and `power`, never the name or
network, and keeps the last reading while the phone is away. Older peers can
continue to use version 1 without it.

| Field in `status` | Value |
| --- | --- |
| `name` | Android device name, falling back to the model or "Android phone". Nonblank, at most 128 UTF-8 bytes, no control characters |
| `battery` | Integer from 0 to 100, or `null` if unavailable |
| `power` | `charging`, `full`, `on_battery`, `not_charging` or `unknown` |
| `network` | `wifi`, `mobile`, `ethernet`, `vpn`, `other` or `unknown` |

Android reports its default network's transport. If a VPN also reports an
underlying Wi-Fi, mobile or Ethernet transport, the phone prefers that
transport. The status excludes network names, carrier names and addresses.

When both peers negotiate `"media"`, Android can send the current playing or
paused session. **Allow media controls** starts off. Turning it on uses the
existing notification listener access for all players, independently of the
notification app list. Each compatible paired PC gets the latest state after
connecting and on changes. Turning the switch off, losing access or losing the
player clears the state with `null`. The desktop also clears it on disconnect.
The Home Assistant agent never requests this feature.

The state contains a nonzero 32-bit unsigned `session` identifier, a nonblank
`app` label (up to 256 bytes), `title` and `artist` (up to 1,024 bytes each),
`playing` (boolean), optional `artwork` (base64 PNG, at most 32 KiB decoded)
and a list of distinct supported `actions`. Artwork comes from Android's
in-memory metadata. Neither end fetches an artwork URL.

A command targets the advertised session and names one supported action from
`play`, `pause`, `previous`, `next`, `volume_down` and `volume_up`. The phone
changes the identifier when the selected player changes or sharing restarts.
Both peers check the target and supported action. Android checks the opt-in,
listener access and current player again before dispatch. No media
message enters the acknowledgement or retry queue.

Peers that also negotiate `"media-volume"` exchange an exact volume. The phone
sends `media.volume` after `welcome` and on every change, also one made on the
phone. `level` runs from 0 to `max`, in the player's own steps, and `max` is 1 to
1,000. It is `null` without a player, for a player that can only go up and down,
and while the phone's sound plays on a PC. `media.set_volume` names the player
and a level. Both peers refuse another player or a level above `max`, and the
phone refuses it while its last `media.volume` was `null`. The PC sends only the
latest level when a slider moves faster than the link. A phone or PC without this
feature goes on with `volume_down` and `volume_up`, which the phone keeps
offering.

While the phone's sound plays on a PC, no PC can change the volume of a player
that is heard on the phone itself. The phone leaves `volume_down` and `volume_up`
out of `actions` and ignores them, so an older PC can't bring the echo back
either. A player whose output is elsewhere, such as a cast speaker, is not
affected.

Peers that negotiate `"notification-pull"` can restore the desktop list on
connect, on reload or with **Refresh notifications**. Android reads notifications that are
currently active and applies the same app choices and notification filters as
live mirroring. Both paths exclude Android System UI (`com.android.systemui`).
Both also exclude media players, meaning notifications that carry a media
session. Android shows those in its media controls rather than the notification
list, and they can stay active there after they seem to be gone from the phone.
Android sends up to 200, newest first, only to the requesting PC.
Each item and the completion refer to the request's ID in `of`. The desktop
replaces its list only on a matching, available completion, with no pop-ups.
A successful empty response clears the list. A pending response skips entries
dismissed on this PC, matched by key and posting time. If Android cannot
read the notification shade, it reports `available: false` and the desktop
keeps its list. Responses skip the live retry queue and expire with the
connection or after 15 seconds.

## Recent photos

**Share recent photos** is off until switched on in the Android app, needs
Android's photo permission, and is negotiated as `"photos"`. The switch applies
to every paired PC. Services never ask for it. Where Android offers to share
only selected photos, the PCs see only those.

- `photos.state` tells a PC that sharing is on, or has been switched off. It is
  sent after `welcome` while sharing is on, on each change of the switch, and
  again when the phone's pictures change. A PC treats photos as unavailable
  until it hears otherwise.
- `photos.pull` asks for the newest pictures. The phone answers with up to 48
  `photos.item` messages, newest first, each a small JPEG preview, and then
  `photos.complete`. Videos are not included.
- `photos.get` asks for part of one full picture, at most 8 chunks at a time.
  The phone reads the picture when a request first names it, keeps it in memory
  for that PC until its last chunk is sent, and answers `photos.chunk` messages
  or `photos.failed`. A picture is at most 30 MiB. JPEG, PNG, GIF and WebP files
  are sent as stored; other formats, and anything larger, are converted to JPEG
  on the phone, at most 4096 pixels on a side. Android removes location details
  from the files it hands to Tether, which does not ask to read them.
- A PC asks for the next window no sooner than 200 ms after the last, which
  keeps a transfer near 40 frames a second, inside the relay's limit of 100. It
  gives up after 20 seconds of silence. A dropped connection ends the transfer;
  resuming large files belongs to milestone 6.
- No `photos.*` message is queued, resent or acknowledged. Turning the switch
  off drops anything being read or sent. A phone that receives `photos.pull` or
  `photos.get` from a desktop that did not negotiate `"photos"` ends the session.
- A PC keeps previews and the open picture in memory only, and writes a picture
  to its Downloads folder only when the user presses **Save**. It names the file
  itself and takes the extension from the file's contents. Privacy mode hides
  the photos.

Anyone holding a paired, unlocked PC can see and save the phone's recent
pictures while the switch is on.

## Ringing and location

Both are off until switched on in the Android app, and each is negotiated
separately as `"ring"` and `"location"`. The switches apply to every paired PC.

- `phone.find` tells a PC what is switched on and whether the phone is ringing.
  It is sent after `welcome` and again on every change, and is not
  acknowledged.
- `phone.ring` plays the alarm sound at full alarm volume. It stops on a
  `phone.ring` with `ring: false` from any paired PC, from the phone's
  notification, when the switch is turned off, or after 60 seconds. A request
  to start is ignored while the switch is off.
- `phone.locate` asks for one position. The phone reads its location only for
  such a request and answers only the PC that asked, with the request's ID in
  `of`. It answers `fix: null` when the switch is off or Android gives no
  position. The desktop ignores a `phone.location` it did not ask for and gives
  up after 45 seconds.
- The Home Assistant agent can send `phone.locate` on a schedule, when its
  **Auto pull location** switch is on in Home Assistant. It adds no message
  type, and the phone answers each request as above.
- Latitude and longitude are whole numbers of 1e-7 degrees and are rejected
  outside the globe. `accuracy` is in metres and `time` is Unix milliseconds.
- Neither command is queued or resent. A phone that receives one from a desktop
  that did not negotiate it ends the session.
- The desktop keeps the last position in memory only and forgets it when the
  phone reports that location sharing is off, or on unpairing.

Anyone holding a paired, unlocked PC can ring the phone and see where it is
while the switches are on.
With **Auto pull location** on, Home Assistant keeps a history of where the
phone has been.

The relay sees none of this. The map tiles are not end-to-end encrypted: the
desktop downloads them from `tile.openstreetmap.org` while **Find phone** is
open, so that server learns the PC's address and roughly which area is being
viewed.

## Do not disturb

Control is off until switched on in the Android app and is negotiated on every
connection as `"dnd"`. The switch applies to every paired PC.

- `dnd.state` tells a PC whether control is permitted (`available`), whether Do
  not disturb is currently active (`on`), and whether Tether can turn it off
  (`can_turn_off`). It is sent after `welcome` and again on every change, and
  skips the phone's unacknowledged queue.
- `dnd.set` asks the phone to switch Do not disturb on or off. It is not queued
  or resent. A phone that receives `dnd.set` from a desktop that did not
  negotiate `"dnd"` ends the session.
- On Android 14 and earlier (API 29–34), Tether uses
  `NotificationManager.setInterruptionFilter` with
  `INTERRUPTION_FILTER_PRIORITY` and `INTERRUPTION_FILTER_ALL` once policy
  access is granted.
- On Android 15 and later (API 35+), an app cannot switch off Do not disturb
  that the user turned on manually. Tether manages its own `AutomaticZenRule`
  via `setAutomaticZenRuleState` when turning Do not disturb on and off, so it
  can always turn off a session it started. When Do not disturb is active
  without Tether's rule active, the phone reports `on: true, can_turn_off: false`
  and ignores `dnd.set` with `on: false`.
- While the Android switch is off or policy access is missing, the phone reports
  `available: false, on: false, can_turn_off: false` and ignores `dnd.set`.
  Turning the switch off also deactivates Tether's `AutomaticZenRule` if it is
  active. Any `SecurityException` is caught without crashing.

## Incoming calls

Control is off until switched on in the Android app and is negotiated on every
connection as `"call-control"`. The switch applies to every paired PC. It needs
Android's Phone permissions (`READ_PHONE_STATE` to know a call is ringing,
`ANSWER_PHONE_CALLS` to decline it). The Home Assistant agent does not request
this feature.

- `call.state` is sent after `welcome` and on every change. `available` says
  whether control is switched on and permitted. `incoming` is `null` unless a
  call is ringing and `available` is true. It holds a nonzero 32-bit `call`
  identifier, `number` (at most 64 bytes), `name` (at most 128 bytes),
  `can_decline`, `can_silence` and `silenced`. The number is empty without call
  log access, and the name without contacts access. For a call from another app
  they follow the rules below.
- `call.control` names the advertised `call` and one `action`. Both the phone
  and the desktop check that this call is still ringing and allows the action,
  so a late press cannot reach another call. Neither message is queued or
  resent. A phone that receives `call.control` from a desktop that did not
  negotiate `"call-control"` ends the session.
- Declining uses `TelecomManager.endCall`. That call ends the foreground call,
  so `can_decline` is false for a call that arrives while another is in progress
  (call waiting), and the phone checks it is still ringing first.
- Silencing asks Android, through Tether's notification access, to disable call
  sounds and vibration (`HINT_HOST_DISABLE_CALL_EFFECTS`). The phone lifts this
  as soon as the call stops ringing, and Android lifts it if Tether's listener
  stops.
- Android announces a ringing call from an app such as WhatsApp without saying
  who it is, and does not let Tether end it. The phone then takes `name` from
  that app's incoming call notification, only if the app is picked under **Apps
  to mirror**. `number` is empty and `can_decline` is false. The phone waits up to
  1.5 seconds for a caller before it announces a call without one.
- A PC with **Privacy mode** on shows no name or number. **Do not disturb
  pop-ups** and pause hold back the Windows pop-up, not the banner in the window.

Anyone at a paired, unlocked PC can see who is calling and decline the call
while the switch is on.

## Screen sharing and control

Both are off until switched on in the Android app and are negotiated on every
connection as `"screen"` and `"screen-control"`. Details and relay math are in
[milestone-5.md](milestone-5.md). A PC that can play video also accepts
`"screen-video"` and gets the screen as [video](#screen-video) instead of
separate pictures.

- `screen.start` and `screen.stop` are Desktop-to-Phone requests. Capture never
  starts without per-session `MediaProjection` approval from the user on the
  phone.
- `screen.state` tells the desktop whether sharing is allowed (`allowed`), its
  lifecycle status (`idle`, `waiting_approval`, `live`, `denied`,
  `unavailable`), whether screen control is currently active (`can_control`), and
  the live frame dimensions (`width`, `height`, both `0` when not live).
- `screen.frame` carries a JPEG frame split into at most 8 base64 chunks of up
  to 45 KiB decoded (360 KiB max frame), staying under Noise's 65,535-byte
  limit without changing `PROTOCOL_VERSION` or the relay. Chunk `0` must start
  with the JPEG SOI marker (`0xFF 0xD8`). All `screen.*` messages skip the
  unacknowledged queue and are never acknowledged with `ack`.
- `screen.control` is Desktop-to-Phone and accepts `tap`, `swipe`, `back`,
  `home` and `recents`, and the two [typing](#typing-on-the-phone) actions.
  Coordinates must be finite numbers in `0.0..=1.0`, and `duration_ms` must be in
  `1..=2000`.
- Screen control uses a strict dual gate: `can_control` is true only while
  **Allow screen sharing** is on, `MediaProjection` is live, **Allow screen
  control** is on, and Tether's minimal `AccessibilityService`
  (`canPerformGestures="true"`, `flagInputMethodEditor`, no
  `canRetrieveWindowContent`) is enabled.
- A PC cannot use control to change what Tether lets it do from inside Tether.
  The phone drops every `tap`, `swipe`, `text` and `key` while any Tether screen is visible,
  including behind a system dialog or in split screen. `back`, `home` and
  `recents` still work, so the PC can leave.
  Android's own settings pages are not covered.
- From the moment the user approves sharing until it stops, Tether's own
  windows are marked secure, so the PC sees them as blank. This hides them from
  view; the touch rules above are what stop control.
- A phone that receives `screen.start` or `screen.stop` without `"screen"`
  negotiated, or `screen.control` without `"screen"` and `"screen-control"`
  negotiated, ends the session. A command arriving while `!can_control` or
  `status != "live"` is dropped without ending the session.

### Typing on the phone

The PC's keyboard types on the phone through `screen.control`, negotiated as
`"screen-typing"`. It is part of **Allow screen control** and has no switch of its
own, because a PC that can tap can already use the phone's keyboard. Every rule
for screen control above applies to it.

| `action` | Fields | Bounds |
| --- | --- | --- |
| `text` | `text` | 1 to 4,096 UTF-8 bytes, no control characters except line feed and tab |
| `key` | `key`, `count` | `enter`, `backspace`, `delete`, `tab`, `left`, `right`, `up`, `down`, `home`, `end` or `select_all`, pressed 1 to 32 times |

- The phone announces `"screen-typing"` only on Android 13 or later, where an
  accessibility service can enter text as an input method (`InputMethod`). Older
  versions would need `canRetrieveWindowContent`, which would let Tether read the
  screen.
- A `text` or `key` action without `"screen-typing"`, `"screen"` and
  `"screen-control"` negotiated ends the session. The PC never sends one to a
  phone that did not announce it.
- Input goes to the text box that has the focus on the phone, passwords
  included, and is dropped when there is none. Tether does not read the box, and
  neither side stores or logs what was typed.
- **Enter** does what the box's own keyboard would do: search, send, go to the
  next box or start a new line.
- The PC joins quick keystrokes and sends at most one typing action every 70 ms,
  so typing and gestures stay far below the relay's limit. What still waits is
  bounded, and dropped when control or the connection ends.
- **Ctrl+V** types the PC's clipboard text, at most 8,192 bytes. The phone's
  clipboard is not touched.

### Screen video

The phone sends H.264 (Annex B, no B-pictures) made by its own video encoder: up
to 30 pictures a second, longest side at most 1600 pixels, at 0.4 to 4 Mbit/s.
Only what changed since the previous picture is sent, so the phone sends one
whole picture, called a key picture, when sharing starts, the screen turns or the
PC asks for one.

- `screen.video` carries one picture in at most 8 chunks of up to 45 KiB, with
  the same bounds as `screen.frame`. Chunk `0` must begin with an H.264 start
  code. `key` marks a key picture.
- Every picture builds on the one before it, so the desktop joins chunks strictly
  in order. After a gap it shows nothing new until the next key picture, and asks
  for one with `screen.refresh`, at most once a second.
- `screen.seen` names each picture that arrived. The phone measures the delay
  from it: it lowers the bit rate while pictures arrive late and raises it again
  when they are on time. It stops capturing while pictures arrive more than 400 ms
  later than the link's usual delay, so a slow link shows fewer pictures instead of
  falling behind, and then goes on with what the screen shows by then.
- `screen.video` is only sent to a desktop that accepted `"screen-video"`.
  `screen.seen` or `screen.refresh` from any other desktop ends the session. Both
  are ignored while nothing is shared.
- Like all `screen.*` messages, these are never acknowledged with `ack`, resent or
  stored, and need no relay change.

Separate JPEG pictures stay in use when the phone cannot encode video, for
desktops that did not accept `"screen-video"`, and in the Windows app when
Windows has no H.264 decoder, as in the N editions without the media pack. If
Windows cannot play what a phone sends, the app reconnects without
`"screen-video"` and says so.

### Phone sound

While the screen is shared as video, the PC can also play what the phone plays.
It is negotiated as `"screen-sound"`, needs `"screen"` and `"screen-video"`, and
is sent only while **Share phone sound** is on, which is off by default.

- The sound is AAC-LC, always 48 kHz stereo at 128 kbit/s with 1,024 samples in a
  packet, so no format is sent. Two packets travel together every 43 ms, which
  adds 24 frames a second to the 30 to 40 that video takes.
- `sound.state` says whether the phone shares its sound. It follows the
  `welcome` and every change of the switch. It does not say that something is
  playing.
- `sound.packets` carries 1 to 4 packets. The phone sends it only while the
  screen is live, and the desktop ignores it otherwise. Both messages are never
  acknowledged with `ack`, resent or stored, and need no relay change.
- After half a second of silence the phone sends nothing. It also drops sound
  while video waits for a slow link or the connection has more than 128 KiB to
  send, so sound stays with the picture instead of falling behind.
- The PC keeps 40 to 160 ms of sound in hand to cover uneven delivery, and skips
  ahead when it falls behind. It gives the speaker back after 2 seconds without
  sound. Mute and **Volume on this PC** are local to the PC, and the phone is not
  told.
- The phone mutes its own media volume when the first sound that is not silence
  goes to the PC, so the two don't echo. Capture is not affected by the volume. A
  phone that plays nothing the PC can get, such as an app that refuses capture,
  stays audible. Volume up on the phone itself brings the sound back for the rest
  of that session. Nothing a PC sends does, see `"media-volume"` above.
- The phone unmutes when sharing or **Share phone sound** ends or the connection
  drops. It saves that it muted the phone before doing so, and unmutes when Tether
  next starts if it was closed partway. A phone that was already muted is left alone.
- Sound comes only with video, never with separate pictures.

### Sound without the screen

The phone can also play on a PC without showing its screen. The user picks **This
phone** or a PC on the phone, from a Quick Settings tile or the app. It is
negotiated as `"phone-sound"`, which needs neither `"screen"` nor a switch,
because nothing starts without that choice and Android's own capture approval.

- `sound.playing` says that sound for this PC starts or ends. After a reconnect the
  phone sends it again if it is still playing. The same `sound.packets` follow. A
  desktop ignores both unless it agreed to `"phone-sound"`, and ignores packets
  while nothing plays and no screen is live.
- A PC cannot start it or ask for it. Only one PC plays at a time.
- Android has no approval for sound alone, so it shows its screen capture prompt.
  Tether creates no virtual display, so no picture is ever taken. That is also why
  Android lets it go on while the phone is locked.
- The phone is silent while the PC plays, by the rules above. If the connection is
  gone for 15 seconds, the sound goes back to the phone.
- While the screen is shared, the same choice turns **Share phone sound** on or off
  for the PC that shows it. A new screen capture ends sound without the screen,
  because Android allows one at a time.
- Android's own output picker in the media player cannot list a PC for other apps.
  That needs `MODIFY_AUDIO_ROUTING`, which Android gives only to system apps.

## Links and text

Short text and links go between the phone and a paired PC, negotiated on every
connection as `"share-text"`. `text` is at most 8,192 UTF-8 bytes and not blank.
Longer text is refused, never cut.

- From the phone, the user picks **Tether** in Android's Share menu, then the
  PC. Nothing is sent without that second tap, so another app cannot use
  Tether to send text on its own. The phone sends `text.shared` and the PC
  answers `ack`. No switch is needed.
- From a PC, **Receive links and text** must be on in the Android app. It is off
  until switched on and applies to every paired PC. `text.state` tells each PC
  whether it is on, after `welcome` and on every change.
- The phone answers each `text.send` with `text.received` and the request's ID
  in `of`. `accepted` is `false` when the switch is off or Android will not
  show the notification.
- Text from a PC arrives as a notification. Nothing opens or reaches the
  clipboard until the user taps. Only a lone `http` or `https` address is
  offered for opening, on either side.
- Nothing is queued or resent. An unconfirmed message is shown as such and the
  user sends it again.
- The PC keeps the latest 50 in memory only. Privacy mode hides their text.
- A phone that receives `text.send` without `"share-text"` negotiated ends the
  session.

Text that is only copied travels separately, see [Clipboard sync](#clipboard-sync).

## Clipboard sync

What one side copies can be pasted on the other without a tap. It is negotiated
as `"clipboard"` and has nothing to do with the relay, which sees only encrypted
frames. Home Assistant and the previous Windows app never ask for it.

- Each direction needs a yes from both sides, and everything is off until
  switched on. On the PC, **Sync clipboard** covers both directions. On the
  phone, **Receive clipboard** lets a PC change the phone's clipboard, and
  **Share clipboard** sends what is copied there. Both phone switches apply to
  every paired PC.
- `clipboard.state` tells the other side what this one sends and takes, after
  `welcome` and on every change. Text goes out only while this side sends and the
  other one takes, and a side that does not take drops what arrives, so a switch
  that was just turned off holds even for text already on its way.
- Only text travels, at most 45 KiB. Longer text stays where it is and is never
  cut. Pictures and files are not synced.
- **Nothing that is marked private leaves.** On the phone that is a clip with
  Android's sensitive mark. On the PC it is a clip with
  `ExcludeClipboardContentFromMonitorProcessing` or `Clipboard Viewer Ignore`, or
  one that sets `CanIncludeInClipboardHistory` or `CanUploadToCloudClipboard` to
  0. Password managers set these marks. A password copied from an app that sets
  none is sent like any other text, and the phone warns about that before
  **Share clipboard** turns on.
- Each side marks what Tether put on its clipboard, and never sends a marked
  clip. So nothing goes back and forth, and what one PC copies reaches the phone
  but no other PC. The Windows app also keeps text from the phone out of Windows'
  cloud clipboard.
- Nothing is queued, resent, stored or logged. Only copying after the link is up
  counts. What was on the clipboard before is not sent.
- A phone that receives `clipboard.*` without `"clipboard"` negotiated ends the
  session.

Android lets an app write the clipboard at any time, but read it only while it is
on screen. **Share clipboard** therefore sits in the **Dangerous** menu and needs
[Shizuku](https://shizuku.rikka.app/) to keep running. Shizuku starts a small part
of Tether with the rights of Android's `shell`, which may read the clipboard in
the background. That part looks at the description first, and reads the text only
when it is not marked. It passes the text to the app over Binder, has no network
code and ends when the switch goes off. If Shizuku stops, for example after a
restart, sharing stops, the PC is told and the row says so. It starts again with
Shizuku.

Android 12 and later show "Shell pasted from your clipboard" each time the
text is read. Tether leaves that message alone. The user can turn it off for all
apps in Android's privacy settings.

## File transfer

Any file goes from the phone to a paired PC or back, over the same connection and
negotiated as `"file-transfer"`. Home Assistant and the previous Windows app never
ask for it.

- From the phone, the user picks **Tether** in Android's Share menu, then the PC.
  From the PC, the user chooses or drops files, or uses **Send to** in File
  Explorer. Files from **Send to** wait on the PC until the phone is connected.
- To the phone, **Receive files** must be on in the Android app. It is off until
  switched on and applies to every paired PC. `file.state` tells each PC whether
  it is on, after `welcome` and on every change. With it off, an offer is
  answered with `file.end` and `off`, and nothing is written.
- The sender offers a file under a random ID. The receiver asks for up to 12
  chunks at a time and asks for the next ones only after those are written, so
  neither side holds more than one such window in memory and the relay queues
  none of it for long. With the last window comes the SHA-256 of the whole file.
- The receiver writes to an unfinished file that is not shown under its real name.
  It compares size and digest, gives the file its name, and only then answers
  `saved`. Anything else deletes the unfinished file.
- After a dropped connection, the sender offers the same ID again and the
  receiver asks from the first chunk it does not have. Both keep this in memory
  only, so closing either app ends the transfer. Chunks out of order, repeated,
  too long or past the end fail the file.
- The receiver remembers how the latest 64 files ended. If the link dropped just
  as a file was saved, the repeated offer gets that answer and no second copy is
  made.
- One file moves at a time in each direction and the rest wait. Either side can
  cancel. A side that hears nothing about a file for 30 seconds (45 on the phone)
  while connected gives up on it. There is no limit while the link is down.
- Received files go to Downloads and never replace one that is there: a second
  `a.txt` becomes `a (2).txt`. Path separators, characters and names that
  Windows reserves, and marks that reverse the reading direction are taken out
  of names. Windows marks the file as coming from another computer, so it warns
  before running a program. Nothing opens by itself.
- Android gives Tether the content of a shared file only as another app's
  `content://` address. Direct file paths are refused, so another app cannot
  have Tether send its own private files.
- A phone that receives a `file.*` message without `"file-transfer"` negotiated
  ends the session.

The PC sets the pace in both directions: one window of 12 chunks every 200 ms,
which is at most 60 frames and about 2.6 MB a second. That leaves room for
everything else under the relay's limit of 100. While the phone's screen is being
watched, files slow down to one window a second in both directions, because video
and its `screen.seen` answers share that limit.

## Feature limit

Optional behaviour is negotiated through `features`, so an older app on one side
keeps working with a newer one on the other. A breaking change raises
`PROTOCOL_VERSION`.

A `hello` or `welcome` with more than 16 entries in `features` is rejected, and
released apps enforce that. The phone therefore sends its list in parts: the
first `hello` carries the 16 names that every released PC knows, and each further
16 go into another `hello` right after it. The PC answers each one with a
`welcome` that names only what that part added. Both sides add up what was
agreed, start again from nothing on every connection, and ignore names they do
not know or have already agreed.

Released PCs and services accept a second `hello`, answer it with `ack` and
otherwise ignore it, so they keep the features they had. An older phone sends one
`hello` and so gets one `welcome`. New names go at the end of `FEATURES` in
`core/src/phone.rs`, because the first 16 must stay as they are.

## Relay

- Forwards live and stores no frames. A brief in-memory cache may be added only
  if dropped connections prove to be a problem. It must never hold messages
  beyond that.
- Allows one phone and one desktop per channel. A new connection replaces the old
  one in the same role.
- Limits: 256 connections, 1000 channels, 65,535 bytes per frame, 100 frames a
  second per connection after a burst of 500.
- Logs no keys, tokens or frame contents.
- Has no built-in TLS. It sits behind the operator's reverse proxy.

Screen sharing (milestone 5) uses this same WebSocket layer with no relay
changes. Pictures are throttled to 80 chunks per second (120 burst) and dropped
whole when behind. Video is paced by what the desktop has seen, and takes 30 to 40
of the 100 frames a second, and phone sound another 24. [File transfer](#file-transfer) (milestone 6) uses it
too, also with no relay changes.

## Android limits

- From Android 17, connecting to an address in the local network needs the **Nearby
  devices** permission (`ACCESS_LOCAL_NETWORK`). Without it the connection runs into
  a timeout. Tether asks for it only after scanning a code whose PC or relay has
  such an address.
- Android 13 and later may need "Allow restricted settings" before notification
  access, call log or Accessibility access can be granted. Onboarding and the
  toggle hints explain it.
- Only notifications whose app provides a reply action can be answered. Apps
  decide which have one, and Android has no general way to send a message.
- Android 15 hides sensitive notification content, such as two-factor codes,
  from ordinary listeners. **Show sensitive notifications** is off by default,
  warns before it turns on and sits in the **Dangerous** menu, which holds
  every setting that uses Shizuku, also
  [**Share clipboard**](#clipboard-sync). Turning it on or off uses
  [Shizuku](https://shizuku.rikka.app/) to run one fixed command,
  `cmd appops set dev.tether.app RECEIVE_SENSITIVE_NOTIFICATIONS allow` (or
  `default`), then reconnects the notification listener, which is when Android
  reads the setting. The setting stays after Shizuku stops and after a restart.
  The switch shows what Android has stored, so it also reflects a change made
  with `adb`. With it on, the text goes to every paired PC and service like any
  other notification.
- The connection runs in a foreground service of type `connectedDevice`. The
  `dataSync` type is limited to 6 hours a day.
- Background location needs "Allow all the time", so **Share location** stays
  off until Android grants it.
- Ringing uses the alarm volume, which silent mode leaves alone. A do not
  disturb setting that silences alarms still silences it.
- Do not disturb needs a special access grant (`ACCESS_NOTIFICATION_POLICY`), and
  an app targeting Android 15 cannot switch off a do not disturb that the user
  turned on manually; Tether uses its own `AutomaticZenRule` for sessions it
  starts (milestone 4).
- Screen capture is approved by the user for each session using
  `FOREGROUND_SERVICE_MEDIA_PROJECTION` and single-use `MediaProjection` tokens
  (milestone 5). Optional screen control uses `BIND_ACCESSIBILITY_SERVICE` with
  `canPerformGestures="true"` and never reads window contents. Typing from the PC
  needs Android 13.
- [Capturing what other apps play](https://developer.android.com/media/platform/av-capture)
  uses the same approval as screen sharing and also needs the permission to
  record audio. Tether never opens the microphone. Android gives it media, games
  and sound with no stated use. Calls, alarms and notification sounds are left
  out, and so is any app that forbids capture, as protected video and music
  often do.
- Google's [developer verification](https://www.heise.de/en/news/Starting-January-2027-Google-expands-Android-developer-verification-worldwide-11534186.html)
  starts rolling out worldwide in January 2027. A limited distribution account
  covers small hobby sharing, and installs over ADB still work.

## Tests

These run on every pull request and nightly. A failure blocks the merge and the
release.

| Test | Passes when |
| --- | --- |
| Published Noise test vectors | The output matches byte for byte |
| Correct keys | Both sides complete the handshake and exchange messages both ways |
| Wrong pre-shared secret or desktop key, or a second phone with a copied QR code | The handshake fails |
| Wrong channel token | The relay refuses the connection |
| Without a relay: another key, a wrong secret, text, a replayed handshake, silence or too many connections | The PC drops them, and the paired phone stays connected |
| Altered or truncated message | It is rejected |
| Replayed or reordered message | It is rejected |
| New connection | New session keys, and old ciphertext cannot be decrypted |
| Relay traffic capture | A known test phrase never appears in what the relay receives |
| Oversized or random input | It is rejected without a crash |
| Kotlin to desktop | A test on an Android device or emulator talks to the desktop build of the core |
| Four parties | One Android app, two desktops with different keys and a listener with no key: each desktop reads only what was sent to it, and the listener records every frame and can read none |

Tests show that the code behaves as designed, not that the design is secure. The
design needs a review by the owner before milestone 1 counts as complete.
