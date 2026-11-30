# 0004. Windows Distribution

Status: accepted

**Tony The Cat** ships on Windows 10 22H2+ and Windows 11 (x64 only) as an NSIS per-user installer plus a portable zip, both built from one `windows-latest` job. Because `tony-daemon` is linked in-process by the **Cockpit** app, the bare `tony-the-cat.exe` is self-contained and can be zipped as the portable edition; the installer adds Start menu entry, uninstall, and a WebView2 bootstrap (`webviewInstallMode: downloadBootstrapper`, `installMode: currentUser` so no administrator prompt appears).

Builds and tests run in GitHub Actions: `ci.yml` runs Linux and Windows jobs on pull requests and `main`, and `release.yml` builds the Windows artifacts and attaches them to a draft GitHub Release on `v*` tags (it can also be started manually once it is on the default branch).

Binaries are unsigned; SmartScreen warnings are accepted for now and signing is tracked as a stub issue. There is no auto-update.

Windows bundle settings live in `apps/cockpit/src-tauri/tauri.windows.conf.json`, merged by Tauri v2 on Windows only. The base `tauri.conf.json` keeps `bundle.active: false`, so Linux builds and the README release command are unchanged.

## Consequences

- Users get two choices (installer or portable) from one pipeline, at the cost of an unsigned first-run SmartScreen step.
- Portable does not bootstrap WebView2; it depends on the runtime already present on the machine.
- Linux behavior and packaging do not change.
- Windows behavior is verified by the `windows-latest` CI job plus a hand-run checklist (`docs/windows-test-checklist.md`) on real Windows, not Wine.
- GitHub refuses `workflow_dispatch` for a workflow that is not on the default branch, so `release.yml` carries a temporary branch `push` trigger until it merges; after that, manual runs and tags work normally.
