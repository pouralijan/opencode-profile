---
name: rtk
description: Use RTK to keep shell output compact when inspecting Git, listing files, or running builds and tests.
---

# RTK

Use the [RTK CLI](https://github.com/rtk-ai/rtk) for supported shell commands:

- `rtk git status`, `rtk git diff`, `rtk git log`
- `rtk ls`, `rtk cargo check`, `rtk cargo test`

Keep the original arguments and shell control flow. Use `rtk --help` to check
whether a command is supported. Run the native command when RTK is unavailable,
when you need exact output, or when a script consumes that output. Keep using
dedicated file and search tools when they fit the task.
