# Instructions for coding agents in this repo

This file mirrors `CLAUDE.md` for tools that read `AGENTS.md`.

1. Read `PROGRESS.md`, then `HANDOFF.md`. They say what to do next and the rules that apply to every task.
2. Work on the first unticked task of the current milestone (`docs/handoff/milestones/`). Read only the docs that task lists under "Read first".
3. After each task: run its checks, tick it in `PROGRESS.md`, add a line to the session log, commit as `Mx-Ty: description`.
4. At the end of a milestone: run the milestone checks and `scripts/verify-strip.ps1` (it must print nothing), then push. Do not open pull requests.
5. Do not ask the owner questions. Use the defaults under "Decisions" in `PROGRESS.md`. If something blocks a task, record it under "Blocked" and move to the next task that does not depend on it.

Hard rules, in short: no sign-in or account of any kind; every outbound request goes through the egress gate and is logged; no telemetry; numbers never come from a model; nothing dials, downloads or clicks on a new site without the user's approval; never copy git history or credentials from the source repo; keep the repo private until Decision D2 is settled by the owner.
