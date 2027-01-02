# PCs with the previous Windows app

Tether's first Windows app was made with Tauri and released as `desktop-v`. The owner
had it removed from this repository on 2027-01-02, in favour of the
[native app](../windows/native/README.md). Its last version is 0.41, and its source
stays at the tag `desktop-v0.41`. Its releases and its update feed stay online.

- The app keeps working and keeps its pairing. Older versions are still offered 0.41
  from the `desktop-updates` release, and nothing after that.
- It gets no fixes or new features, and CI no longer tests it against the relay or the
  phone app, so a later change to either could break parts of it.
- To move, install the native app beside it and pair again. The
  [steps](../windows/native/README.md#move-from-the-previous-app) take a few minutes.

The native app shares nothing with it, so either can be installed or removed
without the other. CI checks that on Windows with the released 0.41.

An update that would have put the native app in its place, with the pairing kept, was
built and tested but never released. The owner chose on 2027-01-02 to move PCs by hand
instead. Its code is in the history, last at the tag `native-v0.19`, under the name
`replacing`.
