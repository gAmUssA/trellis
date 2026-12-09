---
# trellis-dqcm
title: Split the 249-line run loop in main
status: todo
type: task
priority: low
created_at: 2026-12-09T01:30:55Z
updated_at: 2026-12-09T01:30:55Z
---

From the rust review (#6). main.rs run holds start-up, usage reads, event intake and the whole command match. Move the command arms into a handler so they can be tested apart from the terminal.
