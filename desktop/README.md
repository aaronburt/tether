# Connection library

`link/` holds `tether-link`, which connects a PC or service to the relay and the
phone: pairing, keys, messages, files and the screen, with no window. The
[Windows app](../windows/native/README.md) and the
[Home Assistant agent](../agent/README.md) are built on it.

## Test without a phone

It also has `tether-test`, a command line client that stands in for a PC or the
phone. Create a setup key on the relay's `/admin` page and run:

```
cargo run -p tether-link --bin tether-test -- pair <setup key> pairing.json
cargo run -p tether-link --bin tether-test -- listen pairing.json received
```

The first prints a pairing code. Use it in a second terminal:

```
cargo run -p tether-link --bin tether-test -- phone <pairing code> phone.json "hello"
```

The files hold secret keys. They are for testing only.

To try the installed Windows app, set it up, read its QR code with any QR reader and
run the `phone` command above with that text. A notification should appear on the PC.
Unpair in the app afterwards, so your real phone can pair.
