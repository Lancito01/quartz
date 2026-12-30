The battery, on a PC with one: a dial, and a flyout with charge, time, health and cycles. Options: `battery.midCharge`,
`battery.lowCharge`.

Reads Windows itself (`quartz_widget::private`), so it doesn't build as a user widget. Nothing is read while it's neither
on a bar nor open.

Tests can pretend the PC with `QUARTZ_SYSTEM=<json file>`.
