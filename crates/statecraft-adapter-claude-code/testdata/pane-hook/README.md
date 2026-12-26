# The permission hook of an interactive session, measured

Live interactive sessions of Claude Code on darwin, 2026-12-26, each with one
waiting `PermissionRequest` hook given by `--settings` (spec 194 section 3.4).
A word is missing where nothing was measured.

| File | What it is |
|---|---|
| `measured.json` | what each version did, one word for each case |
| `permission-request-2.1.358.json` | what the hook read, with its ids and paths replaced |

`terminalYes` is the case that fails section 3.4: after the person answered yes
in the terminal, the call ran and the hook went on waiting. It ended with the
session. `terminalNo` ended it.
