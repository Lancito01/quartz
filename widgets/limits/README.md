# AI limits

A ring for each account of an AI program (or one program's, or their average), emptying as the limit that's soonest full
again is used. Quartz never starts or asks an AI program, and reads no sign-in: it shows
only what they write or hand over. `account.rs` reads and says what's known,
`reading.rs` follows the files (and the owner's address), `claude_code.rs` and `status_line.rs` are Claude Code's status
line, which `quartz.exe statusline` (`command.rs`) runs.

Tests never touch the real folders: without a real copy only `QUARTZ_LIMITS` is read.
