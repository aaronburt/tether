# Tether for Windows

The Windows app, made with WinUI 3.

## Install

Download `tether-native-…-setup.exe` from the newest
[Tether for Windows (native)](https://github.com/aaronburt/tether/releases?q=native-v&expanded=true)
release and run it. It needs 64-bit Windows 10 version 1809 or later and no
administrator rights. It is not code signed, so Windows asks you to confirm.

Then set up your [relay](../../server/README.md), create a setup key for this PC on
its `/admin` page and paste the key into the app. What each screen does is in
[Using the Windows app](../../docs/using-windows.md). To try it without a relay, see
[Connect without a relay](../../docs/using-windows.md#connect-without-a-relay-testing).

## Move from the previous app

The first Windows app, whose releases start with `desktop-v`, is no longer made. It
[keeps working](../../docs/native-windows.md) for now, but gets no more updates. This
one installs beside it and changes nothing there. To move:

1. Install this one as above and pair it with its own setup key, like another PC.
   While both run, both show each notification.
2. In the previous app, choose **Unpair** in **Settings**.
3. Under **Settings → Apps** in Windows, remove the Tether with the higher version.

Settings such as muted apps do not come along. Both are called Tether, so tell them
apart by:

| | This one | The previous app |
| --- | --- | --- |
| **Settings → About** | `Tether 0.… (native)` | No `(native)` |
| Installed apps in Windows | Lower version, such as 0.19 | Higher version, such as 0.41.0 |
| Task Manager, **Details** | `tether-native.exe` | `tether-desktop.exe` |

Versions 0.1 and 0.2 were called Tether Native. Updating renames them and keeps
the pairing.

## Copy sign-in codes

When a notification holds a sign-in code, press **Copy** with the code under it
in the list. Only the code is copied. The code is found
on the PC, by a word such as "code", "OTP" or "PIN" near the number, so an
unusually worded message may show no button. Privacy mode hides it.

On pop-ups the copy button comes from Windows 11 itself, which
[adds one](https://support.microsoft.com/help/5027303) to codes in English. On
Windows 10, or for other languages, copy from the list.

Android 15 and later hides most of these codes from Tether until you turn on
[Show sensitive notifications](../../android/README.md#sensitive-notifications)
on the phone.

## Type on the phone

While you control the phone on the **Screen** page, click a text box on the phone
and type on this PC's keyboard. Enter, Tab, Backspace, Delete, the arrows, Home,
End and **Ctrl+A** work as usual, and **Ctrl+V** types the text on this PC's
clipboard. The bar under the picture says **Typing on** when keys go to the phone
and **Click to type** when they do not. **Shift+Tab** moves the focus back to the
window.

It needs **Allow screen control** on the phone and Android 13 or later. You cannot
type into Tether itself. For languages that build characters in a pop-up, such as
Chinese or Japanese, paste the text instead.

## Hear the phone

Turn on [Share phone sound](../../android/README.md#phone-sound) on the phone, and
its music, videos and games play on this PC while you watch its screen. The
speaker button under the picture mutes and unmutes them on this PC only. The phone
itself stays quiet while you share, unless you turn its volume up on the phone.
**Volume on this PC** in the sidebar sets how loud it is here. A
crossed-out speaker that says **Phone sound is off** means the switch on the phone
is off. The sound uses the default output of Windows and has its own slider in the
volume mixer, under Tether.

To hear the phone without its screen, pick this PC with the phone's
[Play sound on](../../android/README.md#play-sound-on-a-pc-without-the-screen) tile.
**Phone sound plays here** then shows in the sidebar, with a button to mute it.

## Send and receive files

On **Links, text and files**, press **Send files** or drop files anywhere on the
window. The phone saves them in its Downloads. Turn on **Receive files** in Tether
on the phone first. Put a folder in a zip file to send it.

Or right-click files in File Explorer and choose **Send to**, then **Tether**. On
Windows 11, choose **Show more options** first, or hold Shift while you
right-click. Tether opens and shows their progress. If the phone is not connected,
they wait and go out once it is. Up to 100 files can go at once.

Files shared from the phone are saved in your Downloads. Each one shows its
progress, **Cancel** while it moves and **Show in folder** once it is there. If
the connection drops, the file carries on where it stopped. Closing Tether from
the tray ends it, also for files that still wait.

## Sync the clipboard

Turn on **Settings → Sync clipboard** to paste on one device what you
copied on the other. It is off by default, and the row says what the phone still
needs:

- **Receive clipboard** in Tether on the phone, for text from this PC.
- **Share clipboard** under **Dangerous** on the phone, for text from the phone. It
  needs [Shizuku](../../android/README.md#clipboard).

Only text up to 45 KB is synced, and only what you copy while both are connected.
Text that a program keeps out of Windows' clipboard history, as password managers
do, is never sent. Text from the phone shows up in this PC's clipboard history if
you use that, but is not uploaded to your Microsoft account. With more than one
PC, each one syncs with the phone, not with the others.

## Credits

**Settings → Credits**, at the end of the page, lists the projects whose code
the app uses, each with its licence and a link.

## Update

It looks for a new release when it starts and every six hours, tells you when
there is one and installs it when you press **Install**. It accepts
only an installer of this app, signed with the project's
[update key](#update-signing), as the version that was
signed. Your pairing and settings stay.

In versions 0.2 to 0.4, **Update and restart** can stop with "Tether is still in
use", most often when the app was opened from the Start menu. Nothing is lost.
Later updates replace the files even then.

Version 0.1 cannot update itself. Run a newer installer once.

Its version is under **Settings → About**, with a button to check for updates.

## Uninstall

Unpair in **Settings** first if you are not coming back, then remove Tether under
**Settings → Apps** in Windows. Removing it alone keeps the pairing and settings, so
installing it again carries on where you were.

## How it is made

It is written in Rust with Microsoft's preview
[windows-reactor](https://github.com/microsoft/windows-rs/tree/master/crates/libs/reactor)
library, so it uses `tether-core` and [`tether-link`](../../desktop/README.md)
directly.

| Folder | Holds |
| --- | --- |
| `engine/` | Connection, state, notifications, tray and settings logic, with no window |
| `app/` | The WinUI 3 window |
| `stage/` | A local relay and a pretend phone, for trying the app without a real one |
| `installer/` | The installer, made with NSIS |
| `check/` | Scripts that try the installer, picture every screen and compare memory with the previous app |

The live phone screen arrives as H.264. `app/src/video.rs` plays it with the
decoder that comes with Windows, and `app/src/screen.rs` draws it with
[windows-canvas](https://github.com/microsoft/windows-rs/tree/master/crates/libs/canvas).
The N editions of Windows have no decoder until their media pack is installed, so
the app looks for it at start and gets separate pictures without it. Never import
`mfplat.dll` directly: those editions could not start the app at all.
`stage/src/screen.h264` is a generated one-second recording that the pretend phone
sends and the decoder's tests play.

Phone sound arrives as AAC. `app/src/sound.rs` decodes it with Windows, through
`app/src/media.rs` like the video, and plays it on the default output.
`engine/src/ui/sound.rs` decides how much to keep in hand and when to skip, and
applies the volume that `engine/src/volume.rs` holds.
`stage/src/sound.aac` is a generated half-second tone for the pretend phone and the
tests. GitHub's Windows machines may have no sound output, so playing through real
speakers has to be tried by hand.

## Build and run

On Windows with Rust and Git Bash:

```
cd windows/native
./fetch-reactor.sh
cargo run --release -p tether-native
```

`fetch-reactor.sh` downloads the pinned library source into `.reactor/`. The
build also downloads the Windows App SDK runtime and puts it next to the program
in `target/release`, so nothing else needs installing.

`installer/build.sh 0.0` packs that folder into
`target/installer/tether-native-0.0-setup.exe`. Set `TETHER_VERSION` while
building to change the version the app shows.

To try it with pretend content, run the stage in one terminal and the app in
another:

```
cargo run -p tether-native-stage
cargo run --release -p tether-native -- --profile stage
```

The stage also serves its relay as `wss://localhost:47801/` with a certificate it
makes itself. `check/tour.ps1` pairs a fresh profile over it, once without
trusting the certificate, to see that the reason is shown.

The engine's tests also run on Linux and macOS with
`cargo test -p tether-native-engine`. On Linux with `mingw-w64`, the window can
be type-checked with
`cargo clippy --no-deps -p tether-native --target x86_64-pc-windows-gnu`.

## Separate from the installed app

It has its own folder, Credential Manager entry, settings, cache, startup entry
and pop-up identity. The names of some still say Tether Native, so that updates
find them. `--profile NAME`
gives each name its own set, so test pairings never touch a real one. A test in
`engine/src/host.rs` checks this.

## Memory

Private memory as Task Manager shows it, with the same pretend phone on the same
GitHub Windows machine on 2026-12-30:

| App | Window open | In the tray |
| --- | --- | --- |
| Previous app, 0.33 | 78 MB in 7 processes | 79 MB |
| This one | 30 MB in 1 process | 29 MB |

After opening every screen, with 50 calls, 48 photos, the map and the live phone
screen, the native app holds 52 MB, and 50 MB in the tray. Calls and photos build
only the rows that show, because WinUI keeps most of the memory of a row after
its screen is left. The nightly run measures this again and attaches
`memory.txt`.

## Update signing

Installed apps accept updates from one key only. It is already set up, in these
places in the repository. To set it up again elsewhere, make the key once, keep a copy
somewhere safe and never commit it.

```
npx @tauri-apps/cli@2.13.1 signer generate -w tether-update.key
gh secret set TAURI_SIGNING_PRIVATE_KEY < tether-update.key
gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD
gh variable set TAURI_UPDATER_PUBKEY < tether-update.key.pub
```

Choose a password when the first command asks. In PowerShell, use
`Get-Content tether-update.key | gh secret set TAURI_SIGNING_PRIVATE_KEY` and the
same form for the public key. The names come from Tauri, whose signing tool this app
still uses.

The signature protects updates. It is not Windows code signing, so a first
install still asks you to confirm.

## Checks and releases

[Its jobs](../../.github/workflows/native.yml) run in CI for changes to this
folder, `core/` or `desktop/link/`. They check and test the code, build the
installer, and on Windows install it beside the previous app, upgrade it while it
runs, remove it and install it again, checking that the pairing stays and that the
previous app is untouched. Another job offers an installed copy an altered, a
replayed and a genuine update, and only the last may install. Others picture
each screen of the installed app in dark and light. The pictures and the
installer are attached to each run. The build on `main` skips the update tests
when they already passed on a pull request with exactly the same files.

A merge into `main` that changes the app releases it as `native-v0.N`, with a
number of its own. Installed copies read `latest.json` from the `native-updates`
release. It never writes to `desktop-updates`, which the previous app reads.
