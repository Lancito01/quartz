# Media

On the bar: what's playing, with its cover behind, an equalizer and the controls; under the pointer how far it is. Wheel:
another player. Middle button: play or pause. Flyout: every player, to play, skip, seek and put on the bar. The Home panel has
a small one of it. Keys (Settings): play or pause, next, previous, open.

Options, all `media.<name>`: `style`, `appIcon`, `scrollSessions`, `albumArt`, `progress`, `equalizer`, `liveEqualizer`,
`barArt`, `barArtSpin`, `barArtSpinAll`, `joinClock` (one piece with the clock, which Quartz does by `joins` in `widget.json`).

Uses Windows' players and sound (`quartz_widget::private`), so it doesn't build as a DLL. The sound is only listened to while
the bars follow it on a bar, and only that of the app that's playing; every player is only looked up for the flyout and Home.

`QUARTZ_PLAYING=<json>` stands in for the players (`stand_in.rs`), and no real one is touched then; with `QUARTZ_PRETEND`
nothing is done to any. Both for tests.
