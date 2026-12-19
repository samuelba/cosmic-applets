# Backlog

* [ ] A window of its own (`--window`), for folders, devices and changes with more room than the
  popup. It would reuse `cosmic-syncthing-core` and `cosmic-syncthing-client` as they are.
* [ ] Accept or ignore a device that wants to connect, or a folder that is offered, from the popup.
  Now they open the Web UI.
* [ ] Override changes of a send-only folder and revert those of a receive-only one, behind a
  question first.
* [ ] Move the network applet's keyring onto `cosmic-applet-secrets`.
* [ ] Translations. libcosmic applets use fluent (`i18n-embed`); the strings are in `view/` and in
  the labels of `cosmic-syncthing-core`.
