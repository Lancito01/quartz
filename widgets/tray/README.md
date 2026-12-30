# Tray

On the bar: the pinned icons of the tray, and a button for the rest. Flyout: pinned and other icons, dragged (or
Ctrl+arrows) between and within. Clicks are passed on to their programs. Off at first, and asked before it's shown.

Options: `tray.invertIcons`, and the lists `tray.pinned` and `tray.order`, set by dragging.

Stands in for Windows' tray (`quartz_widget::private`, so it doesn't build as a DLL): only the owner's own copy, only
while the section is on. Several icons on the bar, their clicks and `confirm` in `widget.json` are what it shows.

`QUARTZ_TRAY=<json file>` stands in for tests.
