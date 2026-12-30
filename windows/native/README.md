# Tether for Windows, native

A WinUI 3 version of the [Windows app](../../desktop/README.md) that uses less
memory. It is new. Both are released, and this one is meant to replace the other
[later](../../docs/native-windows.md).

## Install

Download `tether-native-…-setup.exe` from the newest
[Tether Native for Windows](https://github.com/aaronburt/tether/releases?q=native-v&expanded=true)
release and run it. It needs 64-bit Windows 10 version 1809 or later and no
administrator rights. It is not code signed, so Windows asks you to confirm.

It installs beside Tether and changes nothing there. Pair it with its own setup
key, like another PC. If both run, both show each notification.

## Update

It looks for a new release when it starts and every six hours, tells you when
there is one and installs it when you press **Update and restart**. It accepts
only an installer of this app, signed with the project's
[update key](../../desktop/README.md#update-signing), as the version that was
signed. Your pairing and settings stay.

Version 0.1 cannot update itself. Run a newer installer once.

Its own version is under **Settings → About**, with the version of the Windows
app that it matches and a button to check for updates.

## Uninstall

Unpair in **Settings** first if you are not coming back, then remove Tether Native
under **Settings → Apps** in Windows. Removing it alone keeps the pairing and
settings, so installing it again carries on where you were.

## How it is made

It is written in Rust with Microsoft's preview
[windows-reactor](https://github.com/microsoft/windows-rs/tree/master/crates/libs/reactor)
library, so it uses `tether-core` and `tether-link` directly. Keys, pairing,
encryption and messages are the same code as in the current app.

| Folder | Holds |
| --- | --- |
| `engine/` | Connection, state, notifications, tray and settings logic, with no window. Ported from `desktop/app/src` and `desktop/app/ui` |
| `app/` | The WinUI 3 window |
| `stage/` | A local relay and a pretend phone, for trying the app without a real one |
| `installer/` | The installer, made with NSIS |
| `check/` | Scripts that try the installer, picture every screen and compare memory with the released app |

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

It is called Tether Native and has its own folder, Credential Manager entry,
settings, cache, startup entry and pop-up identity. `--profile NAME`
gives each name its own set, so test pairings never touch a real one. A test in
`engine/src/host.rs` checks this.

## Memory

Private memory as Task Manager shows it, with the same pretend phone on the same
GitHub Windows machine on 2026-12-30:

| App | Window open | In the tray |
| --- | --- | --- |
| Tether 0.33 | 78 MB in 7 processes | 79 MB |
| Tether Native | 30 MB in 1 process | 29 MB |

After opening every screen, the map, the photos and the live phone screen, the
native app holds 47 MB, and 43 MB in the tray. The nightly run measures this
again and attaches `memory.txt`.

## Keep up with the current app

`synced-with-commit` holds the commit of `main` that this version matches.

```
git fetch origin main
./windows/native/sync-from-main.sh
```

The script merges changes in `desktop/app/src` into `engine/src` and lists
changed screen files, which have to be repeated by hand. After a change to the
fonts or symbols, run `app/build-fonts.py`.

## Checks and releases

[Its jobs](../../.github/workflows/native.yml) run in CI for changes to this
folder, `core/` or `desktop/link/`. They check and test the code, build the
installer, and on Windows install it beside the released app, upgrade it while it
runs, remove it and install it again, checking that the pairing stays and that the
released app is untouched. Another job offers an installed copy an altered, a
replayed and a genuine update, and only the last may install. Then they picture each screen of the installed app in
dark and light. The pictures and the installer are attached to each run.

A merge into `main` that changes the app releases it as `native-v0.N`, with a
number of its own. Installed copies read `latest.json` from the `native-updates`
release. It never writes to `desktop-updates`, which the current app reads.
