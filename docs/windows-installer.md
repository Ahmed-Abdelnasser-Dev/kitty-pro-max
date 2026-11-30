# Installing Tony The Cat on Windows

Supported: Windows 10 22H2 or later, and Windows 11, on x64.

## 1. Download

Each build gives you two files. Pick one:

| File | Use it when |
|---|---|
| `TonyTheCat_<version>_x64-setup.exe` | You want a normal install, with a Start menu entry and an uninstaller. |
| `TonyTheCat_<version>_x64_portable.zip` | You want to run it from a folder without installing anything. |

Where to get them:

- **A release:** open the repository's **Releases** page and download from the latest release's **Assets**.
- **A CI build:** open **Actions > release**, pick a green run, and download the `tony-the-cat-windows` artifact. It is a zip that holds both files. From a terminal:

  ```powershell
  gh run list --workflow release.yml --limit 5
  gh run download <run-id> --name tony-the-cat-windows --dir TonyTheCat
  ```

## 2a. Install with the setup exe

1. Double-click `TonyTheCat_<version>_x64-setup.exe`.
2. The builds are not code signed, so SmartScreen shows "Windows protected your PC". Click **More info**, then **Run anyway**.
3. Follow the wizard. It installs for your user only, so there is no administrator prompt.
4. If the WebView2 runtime is missing, the installer downloads it from Microsoft. This step needs an internet connection.
5. Start **Tony The Cat** from the Start menu.

## 2b. Run the portable zip

1. Right-click the zip, choose **Extract All**, and pick any folder. Paths with spaces work.
2. Run `tony-the-cat.exe`. Click past the SmartScreen warning the same way as above.
3. The portable build does not install WebView2. Windows 11 and an up-to-date Windows 10 already have it. If the window stays blank, install the **Evergreen WebView2 Runtime** from Microsoft and start the app again.

## 3. First run

- New terminal **Panes** open PowerShell 7 (`pwsh`) if it is installed, then Windows PowerShell, then `cmd`.
- **Workspaces** are saved in `%APPDATA%\tony-the-cat\workspaces.toml`.
- Agent **Panes** look for CLIs such as `claude` on your `PATH`, and also in npm's global folder (`%APPDATA%\npm`). If a CLI is missing, the Pane opens your shell and shows a notice instead.
- Optional tools such as `nvim`, `micro`, `docker` and `nvidia-smi` are found when they are on your `PATH`.

## Update

- **Installer:** run the newer setup exe. It replaces the installed version, and your **Workspaces** are kept.
- **Portable:** close the app and replace `tony-the-cat.exe` with the new one.

## Uninstall

- **Installer:** go to **Settings > Apps > Installed apps**, find **Tony The Cat**, and choose **Uninstall**.
- **Portable:** delete the folder.
- In both cases the uninstall leaves your saved **Workspaces**. To remove them as well, delete `%APPDATA%\tony-the-cat`.

## Troubleshooting

| Symptom | Fix |
|---|---|
| SmartScreen blocks the file | Click **More info**, then **Run anyway**. The build is not code signed; signing is tracked in issue #22. |
| The window is blank or white | Install the Evergreen WebView2 Runtime from Microsoft. |
| A Pane opens `cmd` instead of PowerShell 7 | Install PowerShell 7, or check that `pwsh` is on your `PATH`. |
| An agent Pane shows "not found" | Install the CLI, for example `npm i -g @anthropic-ai/claude-code`, then open a new Pane. |
| An agent Pane refuses to start, with a notice about the install path | The CLI's path contains a character that `cmd.exe` treats specially (`& ^ % ( ) < > \| ! "`). Reinstall the CLI to a plain path. |

To report a problem, open a GitHub issue and include your Windows version, which file you used, and what you saw. For a fuller hand test, see `docs/windows-test-checklist.md`.
