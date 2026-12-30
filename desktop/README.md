# Tether for Windows

## Install

Download the `.exe` or `.msi` from the newest `Tether for Windows` entry under
the repository's Releases and run it. Use one of the two, not both. Neither is
code signed, so Windows asks you to confirm.

## Updates

The app looks for a new release when it starts and every six hours. It tells you
when there is one, and installs it when you press "Update and restart". It
installs only a package signed with the project's update key, and only as the
version that key signed it for.

An install made before the update key existed cannot update itself. Install one
newer release by hand.

## Update signing

Releases can update themselves once these exist in the repository. Make the key
once, keep a copy somewhere safe and never commit it: installed apps accept
updates from this key only.

```
npx @tauri-apps/cli@2.13.1 signer generate -w tether-update.key
gh secret set TAURI_SIGNING_PRIVATE_KEY < tether-update.key
gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD
gh variable set TAURI_UPDATER_PUBKEY < tether-update.key.pub
```

Choose a password when the first command asks. In PowerShell, use
`Get-Content tether-update.key | gh secret set TAURI_SIGNING_PRIVATE_KEY` and the
same form for the public key.

The signature protects updates. It is not Windows code signing, so a first
install still asks you to confirm.

## First use

Set up your [relay](../server/README.md) first, create a setup key for this PC on
its `/admin` page, then paste the key into the app. Closing the window leaves Tether in the tray.

Keys are kept in Windows Credential Manager.

## Find phone

**Find phone** in the sidebar rings the phone and shows where it is, once the
matching switch is on in the Android app. The map comes from
[OpenStreetMap](https://www.openstreetmap.org/copyright) and is downloaded while
the page is open.

## Test without a phone

Until the Android app exists, `tether-test` can stand in for the phone. Copy the
pairing code the app would show as a QR code from a test pairing:

```
cargo run -p tether-link --bin tether-test -- pair <setup key> pairing.json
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
