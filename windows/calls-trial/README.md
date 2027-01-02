# Calls trial

A small Windows 11 program that finds out whether the PC can make and answer
the phone's calls over Bluetooth. It is separate from Tether, stays on a branch
and is not released.

Windows lets an app handle a phone's calls only when the app has a package
identity. The trial gets one from a small signed package that points at an
ordinary program folder, so Tether could later do the same beside its current
installer.

| File | Holds |
| --- | --- |
| `src/` | The program: connect, call, answer, decline, hang up, mute, move the sound |
| `package/` | The package's description and pictures |
| `install/` | The scripts that install and remove the trial |
| `build.ps1` | Builds and signs everything into `target/trial` |
| `check.ps1` | Installs, checks and removes the trial. It changes the PC it runs on, so use it in CI |

CI shows that the package installs, gives the program its identity and leaves
nothing behind. CI has no Bluetooth, so whether Windows then hands over a phone's
calls can only be seen on a real PC. The capability check in `src/access.rs`
does not show it either: it says allowed without the package too.

Each build makes its own certificate and deletes the private key after signing,
so trusting the certificate cannot let anything else in. Installing asks for
an administrator once to trust it, because Windows refuses the package when only
the current account trusts it. Removing the trial stops trusting it.

The sound goes from the phone to the PC over Bluetooth. It does not pass through
Tether's encryption or the relay.
