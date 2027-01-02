# PCs with the previous Windows app

Tether's first Windows app was made with Tauri and released as `desktop-v`. The owner
had it removed from this repository on 2027-01-02, in favour of the
[native app](../windows/native/README.md). Its last version is 0.40, and its source
stays at the tag `desktop-v0.40`. Its releases and its update feed stay online.

## What happens to them

- The app keeps working and keeps its pairing. Older versions are still offered 0.40,
  and nothing after that.
- It gets no fixes or new features. CI connects it to the current relay and protocol
  code when it checks the automatic move below, but nothing else in it is tested any
  more, so a later change to the relay or the phone app could break parts of it.
- To move, install the native app beside it and pair again. The
  [steps](../windows/native/README.md#move-from-the-previous-app) take a few minutes.

The native app can also take its place automatically, as an update. That is built and
tested in CI. It has not been released, and that needs the owner's word, because it
reaches every installed copy. The owner is considering 1.0 as its version.

## Before an automatic move

| Needed | Now |
| --- | --- |
| Every feature of the previous app | All screens and settings of version 0.33 are there, and signed updates |
| Checked on a real PC and phone | Partly. The open checks are in [todo.md](todo.md#native-windows-app) |
| An `.msi` | Only an `.exe`. PCs that installed the previous app from its `.msi` need one, or have to be told to reinstall |
| A library that is not a preview | Microsoft calls `windows-reactor` experimental. It is pinned to one revision in `windows/native/reactor-revision` |

## Two editions of one program

`TETHER_EDITION` decides at build time which one comes out:

| | `beside`, released today | `replacing` |
| --- | --- | --- |
| Name people see | Tether | Tether |
| Program | `%LOCALAPPDATA%\Programs\Tether Native\tether-native.exe` | `%LOCALAPPDATA%\Tether\tether-desktop.exe` |
| Pairing in Credential Manager | `Tether Native` | `Tether` |
| Settings | `%APPDATA%\dev.tether.native` | `%APPDATA%\dev.tether.desktop` |
| Startup and uninstall entries | `Tether Native` | `Tether` |
| Update feed | `native-updates` | `desktop-updates` |
| **Send to** entry in File Explorer | `Tether`, opens whichever was installed last | The same one |

The replacing edition uses what the previous app saved, in the same place and
format. Nothing is copied or converted, so nobody pairs again, and going back
finds it all there too. Only the window position, the sidebar and the list view
start from their defaults.

Someone who also has the `beside` edition keeps it as a second app with its own
pairing, and can unpair and remove it. Both show the name Tether. The
[guide](../windows/native/README.md#move-from-the-previous-app) says how to tell
them apart.

## Deliver it

Installed copies read `latest.json` from `desktop-updates` and run only an
installer signed with the project's update key, as the version that was signed.
The previous app starts it with `/P /R /UPDATE`, for progress only and restart
afterwards, which the native installer understands.

To switch, CI has to build the replacing edition, publish it as the next `desktop-v`
version and put its `latest.json` on `desktop-updates`. `scripts/release-desktop.sh`
and `scripts/update-manifest.sh` at the tag `desktop-v0.40` show how the previous app
did that. PCs that installed the `.msi` need a decision first: that entry in
`latest.json` can stay on 0.40 until there is a native one.

## A way back

The updater only moves to a higher version. Going back means building the previous app
from its tag and releasing it under a higher number. The replacing edition reads the
same feed and installs it like any update. The previous app leaves the **Send to**
entry there but sends nothing from it.

`windows/native/check/replace.sh` runs in CI on Windows. It builds the previous app
from its tag and installs it, pairs it, lets it update itself to the replacing edition
and back to a newer previous app, and checks after each step that the pairing, a
setting, the startup entry and the shortcut are still there. `PREVIOUS_APP` in
[native.yml](../.github/workflows/native.yml) names the tag.
