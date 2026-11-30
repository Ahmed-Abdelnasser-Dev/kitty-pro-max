# Feature Ideas

A backlog of candidate features for **Tony The Cat**. These are ideas, not commitments: each still goes through grilling, a spec, and tickets before it is built (see `CLAUDE.md`). Milestones are not set yet. Terms follow `GLOSSARY.md` (**Workspace**, **Pane**, **Adapter**, **Cockpit**).

Feature numbers are stable IDs used for cross-links. Number 31 is retired (merged into 33).

Status: `idea` (captured), `needs-talk` (open design questions), `ready` (spec-able).

---

## Principles

- **No built-in AI.** The Cockpit helps people develop *with* AI but never calls a model, summarizes, generates, or reasons for the user. AI CLIs (`claude`, `gemini`, `codex`, ...) are ordinary external programs in **Panes**. Allowed: launching and configuring them, observing process state, diffing what they changed, managing files they read. Not allowed: model-based parsing, summaries, or decisions. AI state is detected from explicit hooks or process signals, never inferred.
- **Mouse-first, keyboard-reachable.** Every action works by pointer and by shortcut, and both are discoverable.
- **Degrade quietly.** A missing tool (Docker, `nvidia-smi`, `gh`, an AI CLI) disables its feature gracefully; it never crashes the app.
- **Local-first.** Settings, stats, and pets live in plain files under `~/.config/tony-the-cat/`; no accounts, no network required.
- **Quiet by default, fun by choice.** Every sound, animation, and mascot behavior has an off switch, and reduced-motion is honored.
- **Plain files over hidden state.** Themes, sounds, skills, and presets are drop-in files that can be versioned and shared. Existing `~/.config/kitty/` configs are never touched.

## Already partly built

Many items extend what exists in `docs/project-idea.md` instead of starting from zero.

| Item | Exists today | Remaining work |
|---|---|---|
| 12 Shortcuts | Global shortcuts (`Ctrl+K`, `Ctrl+B`, `Ctrl+Alt+[`/`]`, `Ctrl+Alt+F`, `Ctrl+Alt+R`) | Remapping, Pane navigation, jump to Nth Workspace, cheat sheet |
| 15 Palette | `Ctrl+K` palette | Cover every action, mode prefixes, show keybindings |
| 16 Session restore | `workspaces.toml` restores Workspaces, Panes, layout presets | cwd, open files, unsaved buffers, scrollback |
| 11 AI notifications | Running/attention dots per Pane in the sidebar | Real signals, sound, desktop notification, Workspace-level dot |
| 7 AI profiles | Claude / Gemini / Codex quick buttons | Configurable profiles (model, mode, args, env) |
| 10 Monitoring | System & Containers view, status bar telemetry | Per-Workspace and per-Pane attribution |
| 25 Containers | Docker/Podman status Adapter and view | Compose services, logs, controls |
| 3 Browser | HTTP/HTTPS preview Pane | DevTools, device emulation, dev-server detection |
| 4 Rearranging | Resizable split, `70/30`, `50/50`, `Focus` presets | Real docking and free resizing |

## Shared building blocks

Several features are really clients of the same few systems. Deciding these once avoids rework.

| Block | What it is | Owned by | Used by |
|---|---|---|---|
| **Config store** | Typed settings file with layers (defaults, global, Workspace), validation, live reload | 13 | 5, 7, 8, 12, 21, 23, 26, 30, 33, 34 |
| **Action registry** | Every command registered once with a name, icon, and default shortcut | 15 | 12, 14, 24, palette entries for everything |
| **Event bus** | Process exits, AI state changes, container events, timer ticks | 11 | 27, 29, 30, 33, attention dots, desktop notifications |
| **Layout model** | How Panes are arranged, saved, and restored | 4 | 16, 24, 29, 23 (preset layouts), 21 |
| **Process and port registry** | Which process and port belongs to which Workspace and Pane | 19 | 3, 10, 20, 21, 25 |
| **Git adapter** | Repo state, diffs, worktrees | 9 | 17, 18, status bar |
| **Drop-in folders** | User files discovered from the config dir (themes, sounds, skills, presets) | 8 | 23, 30, 34 |

---

# A. Foundations

## 13. Settings and configuration `idea`

One Settings Pane backed by a plain config file (e.g. `~/.config/tony-the-cat/config.toml`).

- Sections: General, Appearance, Terminal, Editor, AI profiles, Shortcuts, Notifications, Sound, Browser, Monitoring, Git, Focus.
- Global values with per-Workspace overrides; show what is inherited vs overridden.
- Live reload, validation with clear errors (no silent fallback), search, reset per setting, import/export.
- **Owns:** the config store. **Feeds:** nearly everything. **Pairs with:** 14 (docs for each setting).

## 12. Keyboard shortcuts `idea`

- Switch Workspaces (next/previous, jump to Nth, fuzzy/MRU switcher), focus and move Panes, open common Panes.
- Fully remappable with conflict detection, configured in 13.
- **Depends on:** 15 (action registry). **Feeds:** 14 (cheat sheet), 24 (tooltips show shortcuts).

## 15. Command palette `idea`

- One searchable list of every action, fuzzy matched, recents first, mode prefixes (`>` actions, `@` Workspaces, `/` files).
- Shows each action's keybinding, so it teaches shortcuts.
- **Owns:** the action registry. **Feeds:** 12, 14, 24. **Receives from:** every feature registering its actions.

## 14. Help and onboarding `idea`

- Searchable in-app Help Pane, `F1` or palette; first-run tour; contextual empty-state tips; "What's new" after updates.
- Shortcut cheat sheet generated from live keybindings (12), settings reference generated from 13.
- Help content is Markdown rendered by 1. Tour and tips can use Tony (27).
- **Depends on:** 1, 12, 13, 15.

## 24. Mouse-first polish `idea`

- Right-click menus on Workspaces, Panes, files, terminal text, and editor tabs.
- Hover actions on Pane headers and sidebar rows (close, split, maximize, rename); double-click header to maximize.
- Drag and drop: reorder Workspaces, move Panes, drop a file onto a terminal to paste its path.
- Tooltips show action name and shortcut. Every menu entry is also a palette action (15).
- **Depends on:** 15, 12. **Pairs with:** 4 (Pane drag), 29 (feedback motion).

---

# B. Layout, Appearance, and Identity

## 4. Dynamic Pane rearranging and resizing `needs-talk`

Make the layout fluid: while rearranging, a Pane can become smaller or larger instead of only swapping slots.

- Drag a Pane to dock on any edge of another, snap points and minimum sizes, maximize/restore, temporary zoom.
- Floating Panes; saved layouts per Workspace; presets (e.g. "editor + terminal + browser").
- Open: grid vs free-form vs tiling tree as the core model.
- **Owns:** the layout model. **Feeds:** 16, 23, 24, 29. **Grill first:** it shapes several others.

## 16. Session restore `idea`

- Reopen Workspaces, layouts, terminal cwd, open files, and browser URLs after restart or crash; autosave unsaved buffers; optional scrollback.
- Running processes are not resurrected, only their context.
- Open: should PTYs live in `tony-daemon` so they survive a UI restart and reattach (tmux-style)?
- **Depends on:** 4 (layout model), 13. **Extends:** `workspaces.toml`.

## 5. Per-Workspace icons `idea`

- Icon in the rail from built-ins, emoji, a custom image, or auto-detection (favicon, `package.json`, language); optional accent color.
- **Feeds:** 27 (Tony's per-Workspace look), 34 (accent in titles and notifications). **Uses:** 13.

## 8. Themes, including user theme files `idea`

- Built-in light and dark themes, follows KDE Plasma preference, terminal palette and UI chrome themed together, per-Workspace override.
- **User themes:** drop a file in `~/.config/tony-the-cat/themes/` and it appears in the picker.
  - Format to decide: JSON design tokens, CSS overriding semantic tokens, or both.
  - Live reload, clear errors, fallback to last good theme, documented token list, "duplicate built-in" starter.
  - CSS limited to styling: no remote URLs or scripts.
- Importing Kitty/Alacritty/base16 is deliberately not planned; custom theme files cover it.
- **Uses:** 13, drop-in folders. **Feeds:** 23 (presets can set a theme), 34, 28 (unlockable themes).

## 34. Visual customization beyond themes `idea`

- UI density (compact/comfortable/spacious), chrome and terminal fonts, terminal Pane backgrounds (textures, gradients, image with dim/blur).
- KDE Plasma blur or transparency under Wayland where supported.
- "Scenes": a layout plus a look, switchable in one click.
- **Depends on:** 8, 5, 13, 4.

---

# C. Files and Content

## 6. Create and edit files from the explorer `idea`

- Create files and folders inline in the tree, open the new file immediately (e.g. `notes.md`) and write in it.
- Rename, delete to trash, duplicate, drag to move; optional templates; `.gitignore`-aware tree; fuzzy quick-open.
- **Pairs with:** 1, 2, 24 (context menus), 15.

## 1. Markdown viewer and editor `idea`

- Open `.md` formatted; toggle formatted/raw; raw is editable. Optional split view.
- GFM tables and task lists, highlighted code blocks, Mermaid, relative links and images, scroll sync.
- **Feeds:** 14 (Help is Markdown), 23 (user workflow files), 6. **Needs:** file watching so open files refresh when changed on disk.

## 2. Image preview in the explorer `idea`

- Open PNG/JPG/GIF/WebP/SVG in a Pane; thumbnails or hover preview in the tree; zoom, pan, dimensions.
- **Pairs with:** 6, 24.

---

# D. Developer Workflow

## 21. Saved commands per Workspace `idea`

- Named one-click commands (`dev`, `test`, `build`), each opening in its own terminal Pane; optional start on Workspace open.
- Auto-discovered from `package.json`, `Cargo.toml`, `justfile`, `Makefile`; also settable by presets (23).
- **Uses:** 13, 26 (right environment). **Feeds:** 19 (ports), 25.

## 20. Clickable terminal output `idea`

- `src/foo.rs:42` opens the editor at that line; URLs open in the browser Pane, localhost first; stack-trace links.
- **Depends on:** 19 (to recognize local servers), 3. **Pairs with:** 24.

## 19. Port and process manager `idea`

- Listening ports with the owning Workspace and Pane; kill or restart.
- **Owns:** the process and port registry. **Feeds:** 3 (dev-server detection), 10, 20, 21, 25.

## 25. Compose and container control `idea`

- Detect `compose.yaml`; list services and health; start/stop/restart/rebuild; live logs; open a shell in a container.
- Published ports open in the browser Pane (3) and register in 19. Confirm destructive actions (`down -v`).
- Works with Docker and Podman; degrades quietly (`Docker off`). **Extends:** the existing containers Adapter and view. **Feeds:** 10.

## 26. Toolchain and environment awareness `idea`

- Read `.tool-versions`, `.nvmrc`, `rust-toolchain.toml`, `.python-version`, `mise.toml`, `engines`; detect `direnv`, `mise`, `asdf`, `nvm`, virtualenvs.
- Show active versions per Workspace; warn on mismatch or an un-allowed `.envrc`; terminals start with the right environment so dev servers and AI CLIs see the same tools.
- File and process inspection only. Open: parse files vs run `mise current` / `direnv status`.
- **Feeds:** 21, 7 (AI CLIs launch with the right env). **Surfaces in:** status bar.

## 3. Minimal Chromium debugging browser `idea`

- Address bar, navigation, DevTools docked in the Cockpit, device emulation, per-Workspace profile.
- Auto-detects dev servers via 19 and container ports via 25.
- Open: Tauri webview vs CEF vs remote-debugging a separate Chromium. Needs a spike. **Extends:** the HTTP/HTTPS preview Pane.

## 9. Per-Workspace Git visualizer `idea`

- Branch and commit graph, ahead/behind and dirty state in the rail, commit diffs, branch compare; optional stash, worktrees, blame, stage/commit/push, PR/CI status via `gh`.
- **Owns:** the Git adapter. **Feeds:** 17, 18, status bar.

## 17. Diff review `idea`

- Plain git diff view of uncommitted changes with accept/reject per hunk and per file. No AI involved: it shows what changed on disk, whoever made the change.
- Reached from a "done" notification (11) or from 9. **Depends on:** 9.

## 10. Accurate resource monitoring `needs-talk`

- Cockpit's own CPU/RAM/GPU/disk/network, then per-Workspace and per-Pane attribution from process trees.
- Define honestly what is counted (RSS vs PSS, shared memory, GPU memory) and how escaped processes are handled.
- History graphs, threshold alerts, kill/restart.
- **Depends on:** 19, 25. **Feeds:** 27 (Tony sweats when load is high), 11.

---

# E. AI Companion

All features here treat AI CLIs as external programs (see Principles).

## 7. AI launch profiles `idea`

- Named profiles ("Claude (Sonnet)", "Claude (Opus, plan mode)", "Codex", "Gemini") with command, args, model, env, cwd, permission mode.
- Launch from the top bar, palette, or shortcut; per-Workspace defaults; plain config that can be shared.
- **Uses:** 13, 26. **Feeds:** 11, 18, 22, 23 (presets pick profiles). **Extends:** existing quick buttons.

## 23. Shared skills pool and workflow presets `needs-talk`

A central library of skills, rules, and workflows that new Workspaces draw from, so each project starts configured instead of by hand.

- **Pool:** `~/.config/tony-the-cat/pool/`, organized by domain (web, mobile, game dev, Rust, writing, ...).
- **Presets:** named bundles of skills, rules, and workflow, with optional defaults (AI profile 7, layout 4, saved commands 21, theme 8).
- **User-authored Markdown** for workflow and rules, edited in 1.
- **Creation wizard:** choose a preset, add or remove items, confirm.
- **Install** into the project in the form each AI CLI expects (`CLAUDE.md`, `.claude/skills/`, `AGENTS.md`), never overwriting without asking.
- **Always current:** record versions and sources, check for updates, show a diff before applying, handle local drift (keep, overwrite, or push back).
- **Sources:** local folders, git repos, maybe a curated registry.
- Open: copy vs symlink vs reference; mapping to different tools' file conventions; versioning source; conflicts between items; profile inheritance; trust and review for third-party skills (they are instructions an AI will follow).

## 11. AI activity notifications `idea`

- Signals: working, waiting for input or permission, done, errored. Detected via CLI hooks or process state, never scraping with a model.
- Outputs: Workspace dot color in the rail, sound (30), desktop notification, Tony (27), notification center history.
- Per-profile and global toggles; do-not-disturb.
- **Owns:** the event bus. **Feeds:** 17, 18, 27, 29, 30. **Extends:** existing Pane attention dots.

## 18. Side-by-side AI CLI sessions on git worktrees `idea`

- Create a worktree and branch, then launch a chosen profile (7) in a Pane rooted there.
- Status per session from the same signals as 11; merge or discard with normal git operations, the user decides what to keep. The Cockpit does not coordinate or judge the agents.
- **Depends on:** 7, 9, 11, 17.

## 22. AI usage display `idea`

- Show token counts, cost, and session length that the CLIs themselves report or write to local files, grouped per profile and Workspace; daily/monthly totals, optional budget warning.
- Read and total only; never estimate tokens. Coverage depends on each CLI, and the UI says so plainly.
- **Depends on:** 7. **Uses:** 13.

---

# F. Delight

Optional and quiet-able. All behavior is rule-based on events, never AI.

## 27. Tony the mascot `idea`

- A small cat in the status bar or sidebar (hideable, movable). Reacts to real events: naps when idle, perks up when an AI CLI needs input, worried on a crash or non-zero exit, sweats under high load, content when a focus session completes.
- Clickable speech bubbles with short useful messages that jump to the relevant Pane.
- Per-Workspace look from 5. A friendlier layer over attention dots, not a replacement.
- **Listens to:** the event bus (11), 10, 25, 33. **Uses:** 13 (quiet mode), 29 (animation), 30 (sound). **Used by:** 14 (tour), 32.

## 28. Pet raising `idea`

- An optional pet that grows with healthy signals (days of use, completed focus sessions, milestones). No punishment: absence means napping.
- Unlockable accessories, colors, and themes (8). Local only. Off by default; decide whether it is wanted at all.
- **Depends on:** 27, 33.

## 29. Motion and animation polish `idea`

- Eased Pane transitions, micro-interactions, animated status dots, Workspace-switch transition, launch splash, skeleton loading states.
- GPU-friendly with a performance budget; honors `prefers-reduced-motion` and an animations full/reduced/off setting.
- **Pairs with:** 4, 24. **Used by:** 27.

## 30. Sound design `idea`

- Tasteful sounds for key events (AI done, error, container crash, focus block change), optional purr/meow variants; per-event toggles, quiet hours.
- Built-in set plus user files via a drop-in folder.
- **Listens to:** the event bus (11). **Uses:** 13.

## 32. Empty states and personality `idea`

- Illustrated empty states that point to the next action, consistent playful copy that stays clear about errors, easter eggs (a `meow` palette command), seasonal touches, themed About screen.
- **Uses:** 27. **Pairs with:** 14.

## 33. Focus sessions, celebration, and stats `idea`

- Set a total session length (e.g. 4 hours) and a rhythm (e.g. 30 min work, 5 min rest); the Cockpit splits it into blocks.
- Quiet indicator of the current block, soft cues at switches, skip/extend/pause/end early. Presets (25/5, 50/10, 30/5) and per-Workspace defaults.
- **Celebration only at the end of a full session:** Tony celebrates after the last work block, with optional sound and a recap. Ending early shows the recap without celebration or shame. No celebrations for tests, builds, or pushes, since those signals cannot prove the work is correct.
- Local stats: time per Workspace, streaks, weekly recap. Off unless enabled, exportable, deletable.
- Open: long break after N blocks, or flat rhythm.
- **Uses:** 13, event bus. **Feeds:** 27, 28, 30. (Replaces the retired 31.)

---

# G. Platform and Parking Lot

Ideas not yet promoted to numbered features. Promote with an ID when they gain a clear shape.

**Editing**
- Full code editor (syntax highlighting, LSP, multi-cursor); project-wide search and replace (ripgrep); fuzzy file finder; JSON/CSV/PDF viewers.

**Terminal**
- Split terminals inside a Pane, search, scrollback persistence, shell integration (command boundaries, exit status, duration), broadcast input to several terminals, search across a Workspace's terminal output.

**AI companion (no model inside the Cockpit)**
- Session history and resume per Workspace; send selection, file, or terminal output to an AI Pane as pasted context; drag a file or image into an AI Pane; prompt and snippet library with variables.

**Dev tooling**
- `.env` viewer with secret masking, test runner Pane, HTTP and database clients, logs Pane that tails files, SSH and dev-container Workspaces.

**Emulators and virtual machines**
- Launch Android and iOS emulators from a **Cockpit** action. Companion idea: a "Launch Windows VM" action that starts a local Windows 11 VM (KVM/libvirt) for testing Windows builds. The VM provisioning scripts (`scripts/win-vm/`) are deferred, tracked as issues #9 to #11; Windows builds are verified in CI and by hand (`docs/windows-test-checklist.md`) until then.

**Workspace management**
- Groups, pinning, reordering, archiving; templates; per-Workspace startup script and environment; notes or TODO scratchpad; recent projects and directory scan import; notification center.

**Platform**
- KDE Plasma integration (tray, global summon shortcut), multi-window and multi-monitor with detachable Panes, accessibility (keyboard-only, screen-reader labels, high contrast), auto-update and crash recovery, diagnostics "doctor" view for missing tools, settings backup and sync, screenshots of a Pane for bug reports, long-term plugin system (keep Adapter seams clean), sharing Workspace setups with teammates.

---

# Draft build order

Sequencing from dependencies only; milestones come later.

1. **Foundations:** 13 settings, 15 palette, 12 shortcuts, 14 help, 24 mouse-first polish.
2. **Layout decision:** grill 4 early, since 16, 23, 24, and 29 depend on the layout model.
3. **Core usability:** 16 session restore, 6 explorer files, 1 Markdown, 2 images, 5 icons, 8 themes (with user theme files).
4. **Developer workflow:** 19 ports, 25 compose, 26 toolchain, 21 saved commands, 20 clickable output, 9 Git, 17 diff review, 10 monitoring.
5. **AI companion:** 7 profiles, 23 skills pool, 11 notifications (builds the event bus), 18 worktrees, 22 usage.
6. **Delight:** 29 motion (can start with step 1), then 30 sound, 27 Tony, 32 personality, 34 visual customization, 33 focus sessions; 28 pet last and optional.
7. **High uncertainty, spike first:** 3 Chromium browser.
