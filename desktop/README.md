# Tether for Windows

## Install

Every pull request and merge builds an installer. Open the latest run under the
repository's Actions tab, download `tether-windows-installer` and run it. It is
not code signed, so Windows asks you to confirm.

Set up your [relay](../server/README.md) first, then paste its setup string into
the app. Closing the window leaves Tether in the tray.

Keys are kept in Windows Credential Manager.

## Test without a phone

Until the Android app exists, `tether-test` can stand in for the phone. Copy the
pairing code the app would show as a QR code from a test pairing:

```
cargo run -p tether-link --bin tether-test -- pair <setup string> pairing.json
cargo run -p tether-link --bin tether-test -- listen pairing.json
```

and in a second terminal:

```
cargo run -p tether-link --bin tether-test -- phone <pairing code> phone.json "hello"
```

The files hold secret keys. They are for testing only.

To try the installed app, set it up, read its QR code with any QR reader and run
the `phone` command above with that text. A notification should appear on the PC.
Unpair in the app afterwards, so your real phone can pair.
