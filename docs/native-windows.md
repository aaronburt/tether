# Replacing the Windows app with the native one

The owner wants the [native Windows app](../windows/native/README.md) to replace
the one in `desktop/` once it does everything that one does. Until then both are
released, side by side, and nothing here has started.

## Before the switch

| Needed | Now |
| --- | --- |
| Every feature of the current app | All screens and settings of version 0.33 are there. Updating itself is missing |
| Checked on a real PC and phone | Partly. The open checks are in [todo.md](todo.md#native-windows-app) |
| An `.msi` | Only an `.exe`. PCs that installed the current app from its `.msi` need one, or have to be told to reinstall |
| A library that is not a preview | Microsoft calls `windows-reactor` experimental. It is pinned to one revision in `windows/native/reactor-revision` |

## Keep the pairing

Nobody should have to pair again. Both apps already store the same pairing format
through `tether-link`, so the replacement can read what the current app saved:

| What | Current app | Native app |
| --- | --- | --- |
| Pairing in Windows Credential Manager | `Tether` | `Tether Native` |
| Settings and window position | `%APPDATA%\dev.tether.desktop` | `%APPDATA%\dev.tether.native` |
| Start with Windows entry | `Tether` | `Tether Native` |
| Program folder | `%LOCALAPPDATA%\Tether` | `%LOCALAPPDATA%\Programs\Tether Native` |

A pairing belongs to one running app: the relay and the phone see it as one PC.
So the current app has to stop for good before the native app uses its pairing,
and someone who ran both keeps the current app's pairing and unpairs the other.

## Deliver it

Installed copies read `latest.json` from the `desktop-updates` release and run
only an installer signed with the project's update key, as the version that was
signed. The switch can use that same path:

1. Release the native installer as the next `desktop-v` version, sign it with the
   update key and list it in `latest.json`. The feed never lists it before then.
2. The current app starts its update with `/P /R`, for progress only and restart
   afterwards. The native installer uses NSIS too, but does not handle these yet.
3. That installer closes and removes the current app, copies the pairing,
   settings and startup choice, and opens the native app.
4. Extend `scripts/update-test.sh` to update a paired copy of the current app to
   the native one, and to refuse an altered or wrongly signed one.

## A way back

The updater only moves to a higher version. Going back means releasing the
current app again under a higher number, so:

- Copy the pairing and settings instead of moving them, and keep the old ones
  until a later release.
- Keep `desktop/` building and tested until the native app has replaced it on
  real PCs for a while.
- Test the way back in CI together with the switch.
