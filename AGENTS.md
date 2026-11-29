# tony-the-cat

Wave-inspired desktop developer **Cockpit** (`Tony The Cat`) built with Tauri, React, and Rust (`tony-core`, `tony-daemon`, `tony-pty`) for Linux (CachyOS / KDE Plasma / Wayland).

## Working principles

- Design and plan before building: start with brainstorming, grill decisions, write a spec, then break work into tracer-bullet tickets.
- Keep modules deep behind small interfaces so components can evolve without technical debt.
- Build test-first (TDD) and run reviews before merging.
- Preserve existing user Kitty configs (`~/.config/kitty/`) unless installing/migrating explicitly.
- Never fabricate tool output, file paths, or behavior; verify every claim directly.

## Workflow & skills

- **Think, grill, spec, tickets**: use `grill-with-docs`, `to-spec`, `to-tickets`, `wayfinder`, and `domain-modeling`.
- **Build & verify**: use `implement`, `implement-spec`, `tdd`, `code-review`, `diagnosing-bugs`, and `improve-codebase-architecture`.
- **TUI & UX**: use `tui-design`, `terminal-ui`, and `ui-ux-pro-max` for layout, mouse/keyboard ergonomics, and visual polish.

## Agent skills

### Issue tracker

GitHub issues in `Ahmed-Abdelnasser-Dev/tony-the-cat` via `gh`. See `docs/agents/issue-tracker.md`.

### Triage labels

Canonical five-label triage vocabulary (`needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`). See `docs/agents/triage-labels.md`.

### Domain docs

Single-context layout (`GLOSSARY.md` and `docs/adr/` at repo root). See `docs/agents/domain.md`.
