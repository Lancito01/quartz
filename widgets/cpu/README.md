The processor: a dial on the bar, and a flyout with a graph, speed, cores, the busiest programs and the PC. Option: `cpu.highUsage`.

Reads Windows itself (`quartz_widget::private`), so it doesn't build as a user widget. Nothing is read while it's neither
on a bar nor open.

Tests can pretend the PC with `QUARTZ_SYSTEM=<json file>` (not for the dial).
