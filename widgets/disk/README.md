A dial for one drive (`disk.mountPoint`, warns from `disk.highUsage`), and a flyout with every fixed and removable drive.

Reads Windows itself (`quartz_widget::private`), so it doesn't build as a user widget. Nothing is read while it's neither
on a bar nor open.

Tests can pretend the PC with `QUARTZ_SYSTEM=<json file>` (not for the dial).
