# Backlog

* [ ] Keys taken by pressing them, besides typing. cosmic-panel hosts applets behind a Wayland
  server of its own, so the shortcut inhibitor an applet asks for never reaches cosmic-comp, and
  COSMIC runs its shortcuts first. Either a small window of a helper process on cosmic-comp's own
  socket, as COSMIC Settings records keys, or cosmic-panel passing the protocol on.
* [ ] A full-screen overlay of the sheet in columns, as a keyboard map, opened by `--open` or by
  holding Super.
* [ ] Change what the system actions run (the terminal, the launcher, the screenshot tool), as
  COSMIC Settings does.
* [ ] Notes imported from and exported to a file, to share them between computers.
* [ ] Translations. libcosmic applets use fluent (`i18n-embed`); the strings are in `view/` and in
  `cosmic-cheatsheet-core`'s `names` and `edit`.
