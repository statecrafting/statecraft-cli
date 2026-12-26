# The permission hook of an interactive session, measured

Live interactive sessions of Claude Code on darwin, 2026-12-26, each with one
waiting `PermissionRequest` hook given by `--settings` (spec 194 section 3.4).
A word is missing where nothing was measured.

| File | What it is |
|---|---|
| `measured.json` | what each version did, one word for each case |
| `permission-request-2.1.358.json` | what the hook read, with its ids and paths replaced |

`terminalYes` is why spec 200 amends section 3.4: after the person answered yes
in the terminal, the call ran and the hook went on waiting. It ended with the
session. `terminalNo` ended it.

The later words are spec 200 section 3.3's: a call that ran after a yes raises
`PostToolUse`, and a failing one `PostToolUseFailure`; a waiting hook that ends
without output then disturbs nothing; and a subagent's events carry `agent_id`.
A subagent's prompt is not on the screen while a hook waits for it.
