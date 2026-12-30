# Workspaces

On the bar: GlazeWM's workspaces of that monitor, a map of the windows of the one that shows, signs (clicks go through,
GlazeWM is paused), the modes that are on and the icons of the open windows. A click goes to a workspace or window, or
leaves a mode; the wheel goes through the workspaces. No flyout of its own.

Options: `workspaces.*`, as in `widget.json`.

Needs `quartz_widget::private` (`desk`, `Host::manage`), so it doesn't build as a DLL. Its face is a `Face::Tabs`, another
one on each monitor (`perMonitor`, `face_on`). Quartz has the line to GlazeWM, auto tiling, the layouts a click on the map
opens (its wheel and middle button too), the icons, and turning click-through on and off.
