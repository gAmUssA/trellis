---
# trellis-xcix
title: Tests fail on Linux with Text file busy
status: completed
type: bug
priority: normal
created_at: 2026-12-25T20:38:02Z
updated_at: 2026-12-25T20:46:52Z
---

Run 'main' CI after #31 failed in a_lead_that_answers_in_time_is_read_and_its_error_envelope_kept: spawn_failed, Text file busy (os error 26). A test writes a program and runs it; if another test thread forks while the file is open for writing, the fork holds it open and Linux refuses to run it.

- [x] Programs that tests run are written by a child process, so no test thread can inherit the open file

## Summary

The stand-in lead scripts and the copied trellis binary are now written by a child process that has exited before they run, so nothing the test process forks can hold them open. Not reproduced: 118 looped Linux runs without the fix, and a small write-and-run program under heavy forking, never hit the error. The fix rests on the error's cause, not on a failing test turned green.
