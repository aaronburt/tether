# Milestone 5: screen sharing and optional screen control

Done when a viewer at a paired Windows PC can watch the phone's screen,
end-to-end encrypted through the relay, after approving capture on the phone
for that session — and, only when both screen sharing and optional screen
control are switched on and granted, send taps, swipes, scrolls, and
Back/Home/Recents actions.

Starts by porting `aaronburt/phone-sync`'s ~14 fps JPEG screen share over
Tether's existing WebSocket relay without changing `PROTOCOL_VERSION` or the
relay server.

Typing from the PC's keyboard was left out of this milestone and added later on
the owner's request. See [design.md](design.md#typing-on-the-phone).

On 2026-12-30 the owner asked for better performance, so the native Windows app
now gets [H.264 video](design.md#screen-video) through the same relay, consent
and control rules. On 2027-01-02 the owner asked for the phone's sound too, which was out of scope
here. It is described in [design.md](design.md#phone-sound).
Everything below about JPEG pictures still holds for desktops
that do not play video.

## Scope

| Area | In | Out |
| --- | --- | --- |
| Core and protocol | `"screen"` and `"screen-control"` feature negotiation, `screen.start`, `screen.stop`, `screen.state`, chunked `screen.frame` (JPEG in base64), `screen.control` (tap, swipe, back, home, recents), strict size/chunk/coordinate/duration/sender bounds, tests and fuzz seeds | Binary non-JSON framing, `PROTOCOL_VERSION` bump, WebRTC, TURN/STUN, text typing, clipboard sync, audio capture |
| Relay | No changes (forwards opaque encrypted frames within existing limits) | Storing frames, raising frame size/rate limits, separate video port |
| Desktop | **Screen** view in sidebar with Start/Stop, aspect-fit viewer (`<img>` or `<canvas>`), live status and FPS, bounded single-frame reassembly buffer, zero frames saved to disk; when `can_control` is true, throttled click-to-tap, drag-to-swipe, wheel-to-scroll, and compact **Back / Home / Recents** buttons (read-only otherwise) | Recording, screenshots, saving frames to disk, multi-window pop-out, multiple simultaneous viewers, keyboard/text input |
| Android | Opt-in **Allow screen sharing** switch (off by default), `FOREGROUND_SERVICE_MEDIA_PROJECTION`, dedicated `ScreenShareService`, per-session `MediaProjectionManager.createScreenCaptureIntent()` approval, `VirtualDisplay` + `ImageReader` JPEG encoder ported from PhoneSync with adaptive quality/scale and chunk-budget throttling, ongoing notification with **Stop** action; separate opt-in **Allow screen control** switch (off by default) with minimal `ScreenControlService` (`BIND_ACCESSIBILITY_SERVICE`, `canPerformGestures="true"`, no `canRetrieveWindowContent`) and restricted-settings hint | Reusing a `MediaProjection` token across sessions, unattended capture, blind control while sharing is stopped, reading window contents or node trees, local-LAN direct TCP bypass, WebRTC/MQTT paths, Shizuku, file transfer |

## PhoneSync baseline findings

Inspected `aaronburt/phone-sync` (`ScreenService.kt`, `ScreenStream.kt`,
`MainActivity.kt`, `AndroidManifest.xml`, `desktop/src/screen.rs`,
`desktop/src/jpeg.rs`, `targetSdk = 35`). PhoneSync had three screen-share
transports; the ~14 fps path cited in [design.md](design.md#relay) is the JPEG
stream (`ScreenService.kt` + `ScreenStream.kt`). Its WebRTC (`RemoteShare.kt`)
and MQTT H.264 (`RelayVideo.kt`) paths are out of scope because Tether routes
encrypted frames through one WebSocket relay.

| Aspect | PhoneSync implementation | Tether milestone 5 port |
| --- | --- | --- |
| Capture | `VirtualDisplay` (`VIRTUAL_DISPLAY_FLAG_AUTO_MIRROR`) into `ImageReader` (`RGBA_8888`, `maxImages = 2`) on a dedicated `HandlerThread` | Same |
| Stride padding | Computes `bitmapWidth = width + (rowStride - pixelStride * width) / pixelStride`, reuses a `scratchBitmap` (`ARGB_8888`), crops only when padded and recycles the temporary bitmap | Same |
| Scaling | `fitSize(width, height, maxSide)` preserves aspect ratio, rounds down to even dimensions (`and 1.inv()`), min `2×2`; presets `native`, `1440`, `1080`, `720` | Same `fitSize` logic; default `maxSide = 1080` with automatic step-down to `720` under budget pressure |
| Frame interval | `FRAME_INTERVAL_MS = 67` (~14.9 fps, ~14 fps effective) | Same `67 ms` floor (~14 fps cap) |
| Encoding | `Bitmap.CompressFormat.JPEG` quality `82` into a reusable `ByteArrayOutputStream` | Adaptive JPEG quality ladder `78 → 65 → 52 → 40` to stay within chunk and relay-rate budgets |
| Resize / rotation | `onConfigurationChanged` compares `(width, height, dpi)` and recreates `VirtualDisplay` + `ImageReader` + `scratchBitmap` | One `VirtualDisplay` per session, resized and given a new surface, because Android 14+ refuses a second `createVirtualDisplay` for the same approval |
| Transport | Direct local TCP socket with 4-byte length prefix and `Seal` AES-GCM framing (up to 8 MiB per frame) | Chunked `screen.frame` JSON messages inside Tether's Noise `IKpsk2` session over the existing relay |
| Desktop decoding | Pure-Rust JPEG decoder (`desktop/src/jpeg.rs`) to RGBA for Slint | Native WebView JPEG decode (`Blob` object URL on `<img>` or `createImageBitmap` on `<canvas>`), revoking previous URL immediately |
| Foreground service | `ScreenService` with `foregroundServiceType="mediaProjection"` and ongoing notification with **Stop** action | Same (`ScreenShareService`), calling `startForeground(...)` before `getMediaProjection(...)` |
| Consent flow | `MediaProjectionManager.createScreenCaptureIntent()` from `MainActivity`; high-priority notification opens `MainActivity` when the PC requests capture | Same per-session approval flow, gated by an opt-in **Allow screen sharing** switch (off by default) |

## Relay limits and frame budget

Verified against `server/src/lib.rs`, `server/src/hub.rs`, and
`core/src/handshake.rs` on `main`:

| Limit | Value | Implication for screen sharing |
| --- | --- | --- |
| `MAX_FRAME` | `65,535` bytes | Hard Noise WebSocket frame ceiling |
| Noise AEAD tag | `16` bytes | `ChaChaPoly` tag |
| `MAX_PLAINTEXT` | `65,519` bytes | Max encoded JSON message size |
| `frames_per_second` | `100.0` / conn | Sustained per-direction rate limit; exceeding closes the socket with `Refusal::RateLimited` |
| `frame_burst` | `500.0` / conn | Initial token bucket burst capacity |
| `QUEUE` | `512` messages | Outbound peer queue (frames + events); overflowing closes the slow peer with `Refusal::TooSlow` |
| `ping_every` / `idle_timeout` | `20 s` / `60 s` | Keepalive unaffected while frames flow or pause |

### Chunking format choice: JSON base64 vs binary

| Option | Pros | Cons |
| --- | --- | --- |
| **A: JSON base64 `screen.frame` (chosen)** | Keeps `PROTOCOL_VERSION = 1` and the single invariant in [design.md](design.md#messages) ("JSON inside the encrypted frame, one message per frame"); reuses `deny_unknown_fields`, `MessageId`, `sender()`, serde validation and existing fuzzers; zero relay changes | ~33% base64 overhead vs raw bytes |
| B: Binary prefix frame | ~33% fewer chunks on the wire | Breaks the JSON-only session invariant, requires changing `Session::receive` framing rules and fuzzers, and complicates protocol versioning |

At `45 KiB` (`46,080` bytes) raw JPEG per chunk, standard base64 uses exactly
`61,440` ASCII characters (which need zero JSON escaping). Adding the JSON
envelope (~150 bytes with max-length fields) gives ~`61,590` bytes of plaintext
— leaving **3,929 bytes** of headroom below `MAX_PLAINTEXT = 65,519`.

### Rate-limit and bandwidth math

To protect notifications, calls, acks, ringing, location and DND traffic from
ever hitting `Refusal::RateLimited` (`100` frames/s), both directions keep wide
headroom below the relay ceiling:

- **Phone → desktop screen chunk budget:** `80` chunks/s sustained, burst `120`
  chunks (reserves **20 frames/s** and **380 burst tokens** for control and
  notification traffic).
- **Max chunks per frame:** `MAX_SCREEN_CHUNKS = 8` → `360 KiB` (`368,640` bytes)
  max JPEG per frame.
- **Sustained budget at target FPS:**
  - At **14 fps**: `80 / 14 = 5.7` chunks/frame average → up to **225 KiB/frame**
    (5 chunks) sustained.
  - At **10 fps**: `80 / 10 = 8.0` chunks/frame average → up to **360 KiB/frame**
    (8 chunks) sustained.
- **Typical mobile UI frame** (`1080×2400` phone scaled to `486×1080`, JPEG
  Q70): roughly **40–110 KiB** raw (1–3 chunks) → **14–42 chunks/s** at 14 fps,
  well under half the relay limit.
- **Encrypted wire rate:** typical 40–110 KiB raw UI frames with base64 at
  14 fps are ~**0.73–2.0 MiB/s** (5.8–16.0 Mbps). At the full `80` chunks/s
  budget with max-size chunks (`61,606` B Noise frames), the hard ceiling is
  **4.70 MiB/s** (~39.4 Mbps).
- **Desktop → phone control throttle:** combined control events stay strictly
  below `15` frames/s (leaving > 85% of the desktop-to-phone `100` frames/s
  bucket free for acks, dismiss, pull, locate, ring and DND).
  - Drag gestures emit **one** `swipe` on `pointerup` (never streaming
    `pointermove` frames).
  - Wheel events coalesce vertical deltas over a `100 ms` window into at most
    one `swipe` per window (`≤ 10` swipes/s).
  - `tap` and `back`/`home`/`recents` actions are capped at `10` actions/s with
    no backlog queue.

### Backpressure and frame dropping

1. **Token bucket check before sending:** Before emitting a frame of `N` chunks
   (`1 ≤ N ≤ 8`), the phone checks that the screen bucket has `>= N` tokens. If
   not, it drops the whole frame rather than sending a partial frame or blocking.
2. **WebSocket send-queue guard:** Before emitting a frame, the phone checks the
   OkHttp `WebSocket.queueSize()`. If pending outbound bytes exceed
   `MAX_WS_QUEUE_BYTES = 512 KiB`, it drops the frame so slow uplinks cannot
   fill the relay's `QUEUE = 512` or delay notifications/calls.
3. **Adaptive quality and resolution:** Start at `maxSide = 1080`, JPEG quality
   `78`. If the encoded frame exceeds `360 KiB`, re-encode down `65 → 52 → 40`.
   If frames are repeatedly dropped for budget or queue pressure (e.g. 3
   consecutive drops or sustained > 60% bucket usage), step down quality first,
   then drop `maxSide` from `1080` to `720`. Recover gradually after sustained
   headroom.
4. **No retry queue, no acks:** All `screen.*` messages skip
   `PhoneChannel::unacknowledged` and are never acknowledged with `ack` (avoids
   evicting notifications and avoids doubling reverse-direction relay traffic).
5. **Drop-oldest on desktop:** The desktop reassembly buffer holds **at most
   one** incomplete frame (capped at `360 KiB`). Arriving chunks for a newer
   `frame_id` discard any incomplete older frame. Incomplete frames also expire
   after `2 s`.

## Protocol

Feature flags (negotiated mutually via `hello` and `welcome`):
- `"screen"` — screen sharing stream and lifecycle.
- `"screen-control"` — optional remote touch/navigation control (only valid
  alongside `"screen"` and gated on the phone by both toggles and permissions).

`PROTOCOL_VERSION` stays `1`.

| `type` | Direction | Fields (besides `id`) |
| --- | --- | --- |
| `screen.start` | Desktop to phone | (none) |
| `screen.stop` | Desktop to phone | (none) |
| `screen.state` | Phone to desktop | `allowed` (bool), `status` (`idle`, `waiting_approval`, `live`, `denied`, `unavailable`), `can_control` (bool), `width` (`u16`), `height` (`u16`) |
| `screen.frame` | Phone to desktop | `frame_id` (`u32`), `chunk` (`u16`), `total` (`u16`), `width` (`u16`), `height` (`u16`), `data` (standard base64) |
| `screen.control` | Desktop to phone | `control` (tagged object, see below) |

### `screen.control` payload variants (no text typing in M5)

```json
{"type":"screen.control","id":"<32-hex>","control":{"action":"tap","x":0.5,"y":0.5}}
{"type":"screen.control","id":"<32-hex>","control":{"action":"swipe","x1":0.5,"y1":0.8,"x2":0.5,"y2":0.2,"duration_ms":250}}
{"type":"screen.control","id":"<32-hex>","control":{"action":"back"}}
{"type":"screen.control","id":"<32-hex>","control":{"action":"home"}}
{"type":"screen.control","id":"<32-hex>","control":{"action":"recents"}}
```

### Validation bounds (`core/`)

- `MAX_SCREEN_CHUNK = 46_080` bytes decoded (45 KiB; `61,440` base64 chars).
- `MAX_SCREEN_CHUNKS = 8` (`total` in `1..=8`, `chunk < total`).
- `MAX_SCREEN_DIMENSION = 4096`.
  - In `screen.frame`: `width` and `height` in `2..=4096`.
  - In `screen.state`: when `status == "live"`, `width` and `height` in
    `2..=4096`; otherwise `width == 0 && height == 0`.
  - In `screen.state`: `can_control` must be `false` whenever
    `!allowed || status != "live"`.
- `data` in `screen.frame` must be valid strict standard base64 decoding to
  `1..=46_080` bytes. When `chunk == 0`, decoded bytes must start with the JPEG
  SOI marker `0xFF 0xD8`.
- `screen.control`:
  - `deny_unknown_fields` on both outer message and inner `control` enum.
  - All coordinates (`x`, `y`, `x1`, `y1`, `x2`, `y2`) must be finite numbers
    in `0.0..=1.0` (rejects `NaN`, `Infinity`, negatives, and `> 1.0`).
  - `duration_ms` must be in `1..=2000`.
  - Unknown `action` values are rejected.
- `sender()` enforces `screen.start`, `screen.stop`, and `screen.control` are
  Desktop-to-Phone only, and `screen.state` / `screen.frame` are
  Phone-to-Desktop only.
- A phone that receives `screen.start` or `screen.stop` from a desktop that did
  not negotiate `"screen"`, or `screen.control` from a desktop that did not
  negotiate `"screen-control"`, ends the session (matching `ring`, `location`,
  `dismiss` and `notification-pull`).

### Strict dual gate for screen control

Screen control is active **only** when all four conditions hold simultaneously:

1. **Allow screen sharing** switch is on (`allowed == true`).
2. A per-session `MediaProjection` capture is actively running
   (`status == "live"`).
3. **Allow screen control** switch is on (default `false`).
4. Tether's `ScreenControlService` (`AccessibilityService`) is enabled.

Turning off either switch, revoking Accessibility access, stopping
`MediaProjection`, or losing the link immediately flips `can_control` to
`false`, emits an updated `screen.state`, and ignores any further
`screen.control` commands. Blind control while sharing is stopped is never
permitted. A command arriving right as sharing stops or control turns off
(e.g. from a non-active viewer or during a race) is dropped silently without
killing the session.

### Single active viewer

- At most one paired desktop may watch (or control) the phone screen per capture
  session.
- If a second desktop sends `screen.start` while another desktop is watching
  (or waiting for approval), the phone answers `screen.state` with
  `status: "unavailable"`, `can_control: false`, `width: 0`, `height: 0` to
  the second desktop without exposing frames.
- Only the approved active viewer receives `screen.frame` messages and may send
  accepted `screen.stop` or `screen.control` messages.

### Reassembly rules (`desktop/link/`)

- Keep at most one `PartialFrame` in memory, strictly capped at `360 KiB` total
  decoded bytes.
- Reject/discard chunks if `frame_id` is stale (behind the last completed or
  active `frame_id`, using wrapping-aware comparison).
- If a chunk for a newer `frame_id` arrives, discard the previous incomplete
  frame and start assembling the new one.
- All chunks for the same `frame_id` must agree on `(total, width, height)`; a
  mismatch or duplicate chunk discards that frame.
- Drop an incomplete frame if it is not completed within `2 s`.
- Once all `0..total` chunks arrive, verify the assembled buffer starts with
  `0xFF 0xD8` and emit `Update::ScreenFrame { frame_id, width, height, jpeg }`.

## Android 15+ / 16 rules and lifecycle

Tether targets `targetSdk = 37` (`compileSdk = 37.2`, `minSdk = 29`).

- Manifest additions (nothing from milestone 6+):
  - `android.permission.FOREGROUND_SERVICE_MEDIA_PROJECTION`
  - `<service android:name=".ScreenShareService" android:exported="false" android:foregroundServiceType="mediaProjection" />`
  - `<service android:name=".ScreenControlService" android:exported="false" android:permission="android.permission.BIND_ACCESSIBILITY_SERVICE">` with `android.accessibilityservice` metadata XML.
- **Minimal `ScreenControlService` (`AccessibilityService`):**
  - XML sets `android:canPerformGestures="true"` and explicitly omits (or sets
    `false` on) `android:canRetrieveWindowContent`. Tether never reads window
    contents, UI text, or accessibility node trees.
  - `onAccessibilityEvent` is a no-op; `accessibilityEventTypes=""`.
  - Dispatches gestures via `AccessibilityService.dispatchGesture(...)`
    (available on all supported APIs since `minSdk = 29`). Maps normalized
    `0.0..=1.0` coordinates to real display pixel dimensions (note: on
    Android 14+ single-app capture, injected gestures are screen-space, so
    full-screen capture provides exact 1:1 mapping; the UI notes this if a
    single app is shared).
  - Taps use a short single-point stroke (~`50 ms`); swipes use the validated
    `duration_ms` (`1..=2000`).
  - Navigation actions map to `GLOBAL_ACTION_BACK`, `GLOBAL_ACTION_HOME`, and
    `GLOBAL_ACTION_RECENTS`.
  - **Android 13+ restricted settings:** When the user tries to enable **Allow
    screen control** without Accessibility access granted, show the
    "Allow restricted settings" hint with **Open app info** and **Open
    Accessibility settings** buttons (matching existing call-log / notification
    listener flows).
- **Per-session `MediaProjection` consent:** Every session requests fresh
  approval via `MediaProjectionManager.createScreenCaptureIntent()` from
  `MainActivity`. The consent `Intent` is never stored on disk or reused.
- **Service ordering (strictly enforced on API 34–37):**
  1. Start `ScreenShareService` via `startForegroundService(...)` only after
     receiving `RESULT_OK` from the user's consent prompt.
  2. Call `startForeground(id, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION)`
     **before** calling `getMediaProjection(resultCode, data)`.
  3. Register `MediaProjection.Callback` **before** calling
     `createVirtualDisplay(...)`.
  4. Handle resize changes via both `onConfigurationChanged` and
     `MediaProjection.Callback.onCapturedContentResize` (API 34+), resizing the
     one `VirtualDisplay`, giving it a new encoder or `ImageReader` surface and
     reporting updated dimensions in `screen.state`.
- **Notifications:**
  - Ongoing low-importance notification while live with a **Stop** action.
  - High-importance request notification when the desktop sends `screen.start`
    while `allowed == true`: **Share** (opens `MainActivity` to show the system
    consent dialog) and **Dismiss** (sends `screen.state: denied`), auto-timing
    out after `60 s` back to `idle`.
- **Clean stop triggers:** Any of the following releases `VirtualDisplay`,
  closes `ImageReader`, recycles `scratchBitmap`, stops `MediaProjection`,
  quits the capture `HandlerThread`, clears `can_control`, removes the
  foreground notification, stops the service, and notifies the active desktop:
  - User taps **Stop** in the ongoing notification or in the app
  - `MediaProjection.Callback.onStop()`
  - Active desktop sends `screen.stop`
  - Active desktop disconnects / link drops
  - User switches **Allow screen sharing** off
  - `onDestroy()`

## Desktop UX

- Add a **Screen** entry to the sidebar navigation (hidden while pairing),
  showing a live indicator dot/pill when streaming.
- View states:
  - Offline / unsupported / switch off on phone: clear message, **Start**
    disabled.
  - Ready (`allowed && idle`): **Start** button.
  - Waiting for phone approval (`waiting_approval`): waiting state + **Stop**
    button.
  - Declined / unavailable: brief status message + retryable **Start** button.
  - Live: aspect-fit `<img>` (via revoked `Blob` object URL) or `<canvas>`,
    live FPS badge, resolution label, and **Stop** button.
- The viewer fits the decoded frame to the available space. Zoom ranges from
  fit to 4×. The percentage button and Ctrl+0 reset to fit. Ctrl+wheel zooms
  around the cursor. Resizing preserves the zoom and rotation resets it.
- The pin keeps the window above other apps. F11 toggles full screen and Esc
  exits it. Both window modes reset on leaving the viewer or ending the session.
- Control states:
  - When `can_control` is `false`: viewer is read-only with a small hint
    explaining that **Allow screen control** is off (or needs Accessibility
    access) on the phone.
  - When `can_control` is `true`: pointer clicks inside the rendered image rect
    send `tap` (letterbox margins ignored), drags send `swipe` on `pointerup`,
    mouse wheel sends coalesced vertical `swipe` scrolls, and compact **Back**,
    **Home**, and **Recents** buttons appear under the viewer.
  - **Pan only** temporarily routes drags and scrolling to the zoomed view
    even when phone control is allowed. **View only** always keeps input
    local. **Control on** maps gestures to the full displayed image, including
    the part outside the viewport. A change of input mode or frame dimensions
    cancels any pending gesture.
- Zero frames are persisted to disk or written to logs. Unpairing or leaving
  `live` clears the current frame from memory and revokes its object URL.

## Decisions

| Question | Decision |
| --- | --- |
| Wire framing | Chunked JSON base64 `screen.frame` messages (`PROTOCOL_VERSION` stays `1`, relay unchanged) |
| Chunk size | `45 KiB` (`46,080` bytes) raw per chunk, max `8` chunks (`360 KiB`) per frame |
| Rate-limit protection | Phone bucket `80` chunks/s (`120` burst) + `512 KiB` OkHttp queue guard; desktop control throttle `< 15` frames/s; drop whole frames when behind |
| Quality / scale | Target `14 fps` (`67 ms` interval), default `maxSide = 1080` stepping down to `720`, JPEG quality ladder `78 → 65 → 52 → 40` |
| Retry queue | All `screen.*` messages skip `unacknowledged` and `ack` |
| Sharing consent | Global opt-in **Allow screen sharing** switch (off by default) **plus** Android per-session `MediaProjection` prompt |
| Screen control | Separate opt-in **Allow screen control** switch (off by default) **plus** minimal `AccessibilityService` (`canPerformGestures="true"`, no `canRetrieveWindowContent`); active only while sharing is live |
| Control actions | `tap`, `swipe`/drag/scroll (`0.0..=1.0` finite coords, `duration_ms` `1..=2000`), and `back`/`home`/`recents`; no text typing |
| Active viewers | Single active desktop viewer per capture session |
| Desktop decoding & storage | Native WebView JPEG decode; latest frame in memory only; zero disk persistence |

## Planned PR stack (after Milestone 4)

1. **`m5/core-screen`**: `core/` feature flags (`"screen"`,
   `"screen-control"`), messages, strict validation, `PhoneChannel` state/steps
   and dual-gate enforcement, unit/crypto/phone tests, fuzz seeds,
   `docs/design.md`, and `docs/todo.md`.
2. **`m5/desktop-screen`**: `desktop/link/` bounded reassembly buffer,
   `Update::Screen*`, `tether-test` support and tests; `desktop/app/` **Screen**
   view with read-only and control-enabled modes plus throttled input;
   `docs/design-system/{screens,components}.md`.
3. **`m5/android-screen`**: `FOREGROUND_SERVICE_MEDIA_PROJECTION`,
   `ScreenShareService.kt`, consent flow, minimal `ScreenControlService.kt`
   (`BIND_ACCESSIBILITY_SERVICE`, `canPerformGestures="true"`, no
   `canRetrieveWindowContent`), **Allow screen sharing** and **Allow screen
   control** cards in `HomeScreen.kt` (with Android 13+ restricted-settings
   hint), synthetic encrypted relay/E2E verification where possible without
   faking interactive `MediaProjection` or Accessibility approval, and
   `docs/todo.md`.

## Progress

`docs/todo.md` will gain the Milestone 5 checklist in `m5/core-screen` once
Milestone 4 completes.
