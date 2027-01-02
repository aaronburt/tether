# Roadmap

The first release does three things only: connect, encrypt and show basic
notifications.

Build one milestone at a time. Nothing from a later milestone goes into the code
until the current one passes.

| Order | Milestone | Done when |
| --- | --- | --- |
| 1 | Connection, encryption, basic notifications | Every item in the [milestone 1 checklist](todo.md#milestone-1-checklist) passes |
| 2 | Call log | Recent calls appear on the desktop |
| 3 | Location and ringing | The desktop shows the phone's location on a map and can ring it, each only when switched on |
| 4 | Do not disturb | The desktop can turn it on and off again |
| 5 | Screen sharing | A viewer at the desktop can watch the phone screen when the user allows it |
| 6 | File transfer | A large file survives a dropped connection |

The owner also requested optional media controls for the paired desktop.
They use Android's existing notification access.

The owner also requested sending links and short text between the phone and the
desktop.

The owner also requested clipboard sync, both ways, between the phone and the
native Windows app. It has its own switches, apart from links and text. Reading
the phone's clipboard goes through Shizuku.

The owner also requested recent photos on the desktop: previews, and one full
picture when it is opened or saved. Sending other files is milestone 6.

The owner also requested replying to notifications from the PC, behind its own
switch on the phone.

The owner also requested two-factor codes and other hidden notification text
through Shizuku, behind its own switch on the phone, and copying those codes on
the PC.

The owner also requested hearing the phone on the PC while its screen is shared,
behind its own switch on the phone.

The owner also requested choosing on the phone whether its sound plays there or on a
PC, without sharing the screen.

The owner also requested a native Windows app, released beside the previous one
at first. The previous one was removed on 2027-01-02. What happens to PCs that still
have it is in [native-windows.md](native-windows.md).

The owner also requested connecting to the Windows app
[without a relay](design.md#without-a-relay-testing), as a test behind a warning and
off by default. The router opens the port through UPnP.

Later, not yet ordered: SMS and a Linux desktop build.

A phone may also pair with services. The first is the
[Home Assistant agent](../agent/README.md), built on the owner's request.

Platform-specific behaviour stays inside that platform, and nothing is added to
the relay for it. Not now, possibly later:

- Choosing what each paired device receives.
- Letting only the phone remove devices from the relay.
- Service-specific features in the phone app.

## Release rules

- Every merge into `main` that changes an app raises that app's version and
  publishes a release.
- A merge must leave earlier milestones working.
- The milestone checklist, not a release, decides when a milestone is complete.
- A release has no switches, permissions, screens or message types for unbuilt
  features.
- Unfinished work stays on a branch.
- Protocol and encryption have automated tests. Everything else is checked on a
  real phone and Windows PC.

## Distribution

The Android app is sideloaded. Publishing on Google Play is not planned.
