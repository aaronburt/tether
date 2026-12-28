# Roadmap

The first release does three things only: connect, encrypt and show basic
notifications.

Build one milestone at a time. Nothing from a later milestone goes into the code
until the current one passes.

| Order | Milestone | Done when |
| --- | --- | --- |
| 1 | Connection, encryption, basic notifications | Every item in the [milestone 1 checklist](milestone-1.md#checklist) passes |
| 2 | Call log | Recent calls appear on the desktop |
| 3 | Location | The desktop shows the phone's location when the user has switched it on |
| 4 | Do not disturb | The desktop can turn it on and off again |
| 5 | Screen sharing | A viewer at the desktop can watch the phone screen when the user allows it |
| 6 | File transfer | A large file survives a dropped connection |

Later, not yet ordered: SMS, ring the phone, media controls, two-factor codes
through Shizuku and a Linux desktop build.

Kept in mind but not in scope: a phone may also pair with agents that receive its
notifications, such as a bridge to Home Assistant. Do not build it, and do not
make choices that rule it out.

## Release rules

- A release is meant to happen only when the current milestone is complete and
  earlier milestones still work.
- A release has no switches, permissions, screens or message types for unbuilt
  features.
- Unfinished work stays on a branch.
- Protocol and encryption have automated tests. Everything else is checked on a
  real phone and Windows PC.

CI publishes a release for each part that a merge changes. It checks the
automated tests, not the milestone checklist.

## Distribution

The Android app is sideloaded. Publishing on Google Play is not planned.
