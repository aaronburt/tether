# Replacing the Windows app with the native one

The owner wants the [native Windows app](../windows/native/README.md) to replace
the one in `desktop/`, and new installs already get the native one. Until then both
are released, side by side. The replacement is built and tested in CI. It has not been
released, and that needs the owner's word, because it reaches every installed copy.
The owner is considering 1.0 as its version.

## Before the switch

| Needed | Now |
| --- | --- |
| Every feature of the current app | All screens and settings of version 0.33 are there, and signed updates |
| Checked on a real PC and phone | Partly. The open checks are in [todo.md](todo.md#native-windows-app) |
| An `.msi` | Only an `.exe`. PCs that installed the current app from its `.msi` need one, or have to be told to reinstall |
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

The replacing edition uses what the current app saved, in the same place and
format. Nothing is copied or converted, so nobody pairs again, and going back
finds it all there too. Only the window position, the sidebar and the list view
start from their defaults.

Someone who also has the `beside` edition keeps it as a second app with its own
pairing, and can unpair and remove it. Both show the name Tether. The
[guide](../windows/native/README.md#install) says how to tell them apart.

## Deliver it

Installed copies read `latest.json` from `desktop-updates` and run only an
installer signed with the project's update key, as the version that was signed.
The current app starts it with `/P /R /UPDATE`, for progress only and restart
afterwards, which the native installer understands.

To switch, `release-desktop.sh` has to publish the replacing edition as the next
`desktop-v` version. PCs that installed the `.msi` need a decision first: that
entry in `latest.json` can stay on the last current app until there is a native
one.

## After the switch

The owner wants the old app gone from the repository once the native one has
replaced it. In this order:

1. The native app has run as the replacement on the owner's PC, and the owner no
   longer wants a way back.
2. Remove `desktop/app/`, its tests, its CI jobs and `scripts/` files. Keep
   `desktop/link/`, which the native app and the end-to-end test use, and move the
   user guide from `desktop/README.md`.
3. Bring the PCs with the `beside` edition over, or keep releasing it.
4. Remove the old `desktop-v` releases, after the owner agreed to the list. Keep
   `desktop-updates` and the release its `latest.json` points to: installed copies
   that have been off for a while need them to reach the native app.

## A way back

The updater only moves to a higher version. Going back means releasing the
current app again under a higher number. The replacing edition reads the same feed
and installs it like any update. `desktop/` therefore has to keep building until
the native app has replaced it on real PCs for a while.

`windows/native/check/replace.sh` runs in CI on Windows. It installs the current
app, pairs it, lets it update itself to the replacing edition and back to a newer
current app, and checks after each step that the pairing, a setting, the startup
entry and the shortcut are still there.
