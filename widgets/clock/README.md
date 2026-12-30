# Clock

On the bar: the time, with the date while there's room, dots, a sign while a program listens or looks through a camera, and a
pill for what runs (timer, focus) or begins within the hour. Middle button: on a lit "is over" pill (also when joined) dismiss it, else pause or go on with the pill; wheel: another pill.
Flyout, "Home": the calendar with one's own events and those of `.ics` calendars, the to-do list, cards of others (the player),
timers, focus, who uses the microphone or a camera. Keys (Settings): open, timer, focus. `quartz timer 5m Tea` starts a timer.

Options: `clock.<name>`, and `home.<name>` for the panel, from when that was a section of its own.

A timer or round that ends rings until its lit pill is dismissed or the panel is used. `home.border` draws a line around the
group that runs down with what the pill has (several timers: the one that ends first, or that the wheel turned to);
`home.pill` off keeps the pill off the bar until it's over.

Kept in `home.json` (`keeps`), which it reads and writes by itself: changes of other programs are merged, a file that can't be
read is copied to `home.json.wrong-N` first. What's written there is never logged nor in `status`, which has counts.

- `lib.rs`: what Quartz asks and tells. `does.rs`: what a click does. `kept.rs`: the file. `command.rs`: `quartz timer`.
- `home\`: `mod` timers and focus, `time` typed lengths, `todo`, `own` events, `pill`, `desk` what's typed and dragged, `sheet`, `store`.
- `calendar.rs`: the month. `events.rs`: `.ics`. `agenda.rs`: the thread that reads them. `diary.rs`: what's on. `used.rs`: who listens.

One timer: the next minute (or second, if shown), the next end, the next event; none while nothing shows it and nothing runs.
It has the focus only while someone types (`leavesFocus`). Uses Windows itself (`quartz_widget::private`), so it doesn't build as
a DLL.

For tests: `QUARTZ_TODAY`, `QUARTZ_CAPTURE`, `QUARTZ_CLIPBOARD`. Sounds are only listed in `status.clock.sounded` there.
