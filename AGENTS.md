# Working on Tether

Tether is an end-to-end encrypted link between an Android phone and one or more
Windows desktops, through a self-hosted relay. It is a from-scratch rewrite of
PhoneSync. This file is the starting point for anyone, human or model, who
changes the code.

## Read first

| File | Answers |
| --- | --- |
| [docs/todo.md](docs/todo.md) | The state of every open item. Keep it up to date |
| [docs/roadmap.md](docs/roadmap.md) | What gets built, in what order, and what "done" means |
| [docs/milestone-2.md](docs/milestone-2.md) | What is in and out of the current milestone |
| [docs/design.md](docs/design.md) | Pairing, encryption, protocol, relay and Android limits |
| [docs/native-windows.md](docs/native-windows.md) | What the native Windows app needs before it can replace the current one |
| [docs/design-system](docs/design-system/README.md) | Colour, type, layout, components and every screen |

Guides for running each part are in [server](server/README.md),
[desktop](desktop/README.md), [windows/native](windows/native/README.md) and
[android](android/README.md).

Where a document and the code disagree about what exists, the code is right.
Where they disagree about what should exist, ask the owner. Update the document
in the same pull request as the change that made it wrong.

## Rules

1. No comments in code. Make names and structure carry the meaning.
2. Build one milestone at a time. Nothing from a later milestone goes into the
   code, the permissions or the screens until the current one passes.
3. Unfinished work stays on a branch.
4. Changes reach `main` through a pull request, and every check must pass.
5. Never skip, disable or weaken a test to get a check to pass.
6. A change to keys, the handshake, message types or relay rules needs tests for
   the cases that must fail as well as the ones that must work, and an update to
   [docs/design.md](docs/design.md). Point it out in the pull request so the
   owner can review it.
7. This repository is public. Never commit keys, setup keys, pairing codes,
   keystores, server addresses or personal data.
8. A merge into `main` can publish a release (see [README](README.md#releases)),
   so treat every merge as something users may install.
9. Code taken from another project, even a changed part of it, is credited in the
   pull request that brings it in. So is every new library, font or icon set. See
   [Credit other people's code](#credit-other-peoples-code).

## Credit other people's code

Both apps have a **Credits** menu in their settings. It shows
[credits/credits.json](credits/credits.json), so a new entry needs no code.

1. Check that the licence lets Tether use and share the code.
2. Save the project's own licence text, with its copyright line, as
   `credits/licences/NAME.txt`. Apache 2.0 projects share `apache-2.0.txt`.
3. Add an entry to `credits/credits.json`. For copied or adapted code, use a group
   called "Code from other projects" and put it first:

```json
{
  "name": "The project's name",
  "by": "Whoever its licence names",
  "purpose": "What it does in Tether, in a few words",
  "link": "https://github.com/owner/project",
  "licence": "MIT",
  "text": "NAME",
  "apps": ["android", "windows"]
}
```

`apps` says which apps contain it. A library also lists its `packages`, as named in
`Cargo.toml` or `build.gradle.kts`. `scripts/check-credits.py` runs in CI and fails
when a library that an app names there has no entry. It cannot see copied code, so
that depends on rule 9.

The list covers what the apps name themselves, not the smaller libraries that those
bring along.

## Merging several pull requests

When two or more pull requests are ready, bundle them, so the combined code is
checked once instead of again after every merge.

1. Take only pull requests whose own checks passed and that the owner wants
   merged. Each stays open for its own review.
2. Start a branch from the latest `main` and run `git merge --no-ff` on the head
   of each pull request. Resolve conflicts there.
3. Open one pull request for that branch, list the bundled ones in it, and wait
   for every check.
4. If a check fails, find the pull request that causes it. Fix it on its own
   branch and merge the fix into the bundle, or rebuild the bundle without it.
5. Merge the bundle with a merge commit, never a squash or a rebase. GitHub then
   marks the bundled pull requests as merged.

If a bundled pull request or `main` changes before then, merge the change into
the bundle and let the checks run again. The merge gives each changed app one
release. Pull requests that change the Home Assistant app can share one new
version in `homeassistant/tether/config.yaml`.

Stack a pull request on another one's branch only when it needs that work.

## Layout

| Folder | Holds | Tools |
| --- | --- | --- |
| `core/` | Keys, handshake, messages, pairing strings, the phone's protocol logic | Rust, `snow`, `serde`, UniFFI |
| `server/` | The relay | Rust, `tokio`, `axum`, Docker |
| `agent/` | Home Assistant agent, packaged in `homeassistant/` | Rust, `rumqttc`, `axum`, Docker |
| `desktop/link/` | Connection library and the `tether-test` client, no window | Rust, `tokio-tungstenite` |
| `desktop/app/` | Previous Windows app, to be replaced by the native one | Tauri 2, plain HTML, CSS and JavaScript |
| `windows/native/` | Windows app, the default install ([guide](windows/native/README.md)) | Rust, WinUI 3 through `windows-reactor` |
| `android/` | Phone app | Kotlin, Jetpack Compose, OkHttp |
| `credits/` | Whose code the apps use, and the licences, shown in both apps | JSON, text |
| `scripts/` | Release and end-to-end test scripts used by CI | Bash |

## Check your work

```
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
scripts/check-credits.py
```

The first three cover `core/`, `server/`, `desktop/link/` and `agent/`. The last
needs Python 3.11 and checks the [credits](#credit-other-peoples-code). The Windows
app builds only when named (`cargo build -p tether-desktop`), and CI checks it on
Windows. The native Windows app is a workspace of its own, see its
[build steps](windows/native/README.md#build-and-run).

For Android, see the [build steps](android/README.md#build), then run
`cd android && ./gradlew assembleDebug lintDebug`.

[CI](.github/workflows/ci.yml) also builds the installers, checks that Windows
updates install only when signed, starts the relay container and runs
[scripts/device-test.sh](scripts/device-test.sh) on an emulator: one phone, two
desktop test clients and a recorder that must not be able to read anything.
