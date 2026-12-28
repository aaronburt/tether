# To do

The one place that records the state of each item. Change it in the same pull
request as the work that changes a state.

Last updated 2026-12-28.

| State | Means |
| --- | --- |
| Done | Checked the way the item is worded |
| Partly | Some of it has been checked or built |
| Not checked | Built, waiting to be tried |
| Open | Not built yet |
| Blocked | Waiting for the owner to do something |
| Undecided | Waiting for the owner to choose |

Only a check on real hardware makes a hardware item Done. CI covers parts of
several items on an emulator and with test clients, which does not replace one.

## Milestone 1 checklist

| Item | State | Notes |
| --- | --- | --- |
| A fresh server can run the relay by following the installation guide | Not checked | A relay is running for the owner. It is not recorded whether it was set up from the guide on a fresh server |
| The desktop sets itself up from the setup string | Done | Owner's Windows PC |
| The phone pairs by scanning the desktop's QR code | Done | Owner's phone |
| The shared Rust core works from Kotlin on a real phone | Done | Pairing and notifications work on the owner's phone |
| Every [cryptographic test](design.md#tests) passes | Done | The tests pass in CI and cargo-fuzz targets build on PRs and run nightly |
| A notification from a chosen app appears on two Windows desktops, and one from an unchosen app does not | Partly | A test notification and one from a chosen app arrived on one PC. No second PC or unchosen app tried yet |
| The link recovers after a Wi-Fi to mobile data switch and after a relay restart | Not checked | |
| Notifications still arrive after the phone screen has been off for several hours | Not checked | |

## Completion gate

Milestone 1 is complete when all three are Done.

| Item | State | Notes |
| --- | --- | --- |
| Every checklist item above is Done | Partly | |
| The owner has reviewed the handshake and pairing design | Done | Reviewed 2026-12-28 against the implementation; see [design.md](design.md) |
| No code, permission or screen for a later milestone is in the apps | Not checked | Interim audit on 2026-12-28 found none; re-check when the rest is Done |

## Updates

| Item | State | Notes |
| --- | --- | --- |
| Set the Windows update signing key | Done | Configured in GitHub Actions |
| A signed Windows release is published | Done | `desktop-v0.5` and the `desktop-updates` feed are published |
| An installed Windows app updates itself | Not checked | Needs one newer release installed by hand first, then a later one |
| Obtainium updates the Android app | Done | Verified by owner |
| `docker compose pull` updates the relay | Done | Verified by owner |

## Other

| Item | State | Notes |
| --- | --- | --- |
| Add fuzz targets for oversized and random input | Done | Four cargo-fuzz targets under `fuzz/` build on PRs and run nightly |
| App icons show in the Windows list and pop-up | Done | Verified by owner |
| Skip the container, APK and end-to-end jobs when a change cannot affect them | Done | PRs run only jobs affected by the changed paths; main and nightly run everything |
