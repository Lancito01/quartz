# Volume

On the bar: a speaker, and the percent under the pointer. Wheel: louder or quieter. Middle button: mute. Flyout: every
output and input, to mute, set and choose. Keys (Settings): mute, up, down, open.

Options: `volume.scrollStep`, `volume.wave`.

Uses Windows' audio (`quartz_widget::private`), so it doesn't build as a DLL. The devices are only looked at while the
flyout is open.

`QUARTZ_DEVICES=<json>` stands in for the devices; with `QUARTZ_PRETEND` nothing is changed. Both for tests.
