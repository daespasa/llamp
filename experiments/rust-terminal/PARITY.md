# Native Linux parity

The Linux desktop in this branch targets the behaviour of the Linux app shipped in 1.4.0, the local compact renderer and the shared features documented in the desktop guide. Windows and macOS currently use the Tauri app. A successful Linux test run alone cannot qualify a release.

## Acceptance checks

| Area | Exercise in real windows or independent processes |
| --- | --- |
| Terminal | PTY, Unicode, ANSI, alternate screen, full keyboard, mouse, scrollback, search, copy, paste, hyperlinks, zoom, split and focus |
| Sessions | Grouping, filter and search, rename, notification badge, moving sessions, close, restore fresh shells and reopen live background process |
| Workspace | First launch and skip, preferences, credits, safe import of prior data, nickname, favorite, collapse, project appearance, Git branch and worktrees |
| Agents | Profile discovery, temporary account override, project agent editor, effort and model, resume, limits and reset, explicit image review and attach |
| Navigation | Three-dot menu in short windows, project and session badge, submenus, reduced motion and keyboard navigation |
| Appearance | Search terminal and UI fonts independently, preview, discard, persist and restore built-in faces without restarting the PTY |
| Limits | Select per-window rings across Codex, Copilot, Claude Code and OpenCode Quota, verify freshness, opt-in and empty selections |
| Commands | Prompt tracking, private commands, history isolation, suggestions, palette, task discovery, workflows with confirmation, bounded blocks, explain on request |
| Devices | OpenSSH aliases, manual metadata and dates, pinning, independent SSH and SFTP, move by menu and drag, no automatic reconnection |
| Files | Project tree, picking and dropping paths, safe UTF-8 previews, Markdown, code, images, paged PDF and zoom, inline terminal images |
| Tools | Consent before project scans, cancellation, selective import, detected and manual AI clients, provider CLIs, issues, vault and browser |
| Distribution | Desktop entry and icon, bundled fonts and notices, isolated package smoke, existing Linux, macOS and Windows gates |

## Measurement protocol

Start with the pre-migration binary at 9a2cdde. Use temporary home directories on private Xvfb or Xwayland displays. Exercise each feature with local fixtures, never with live credentials. After each batch run the five-shell benchmark with synthetic HTTP records. Include the whole application process tree and distinguish idle samples, loaded histories, resizes and the incremental cost of opening an optional tool. The 16 MiB goal is for the desktop with five shells and the standard workload. Do not equate steady-state PSS with peak usage.

Do not publish or replace the installed program until parity is verified on all three platforms.
