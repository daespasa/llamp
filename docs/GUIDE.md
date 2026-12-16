# Termy user guide

[Home](../README.md) · **English** · [Español](GUIDE.es.md) · [Build from source](../CONTRIBUTING.md)

[Installation](#installation) · [Projects](#projects) · [Codex](#codex) · [SSH and SFTP](#ssh-and-sftp) · [Connections](#connections) · [Shortcuts](#shortcuts) · [Local data](#local-data) · [Troubleshooting](#troubleshooting)

This guide follows **1.1.0 beta 1**. The first-run assistant and device manager require the beta. Sections marked **Source preview** describe changes after that release. Menu labels match the Spanish interface.

## Installation

Download [one installer and its matching SHA256SUMS](../README.md#download). Compare the digest for the exact filename, including version and architecture. If it differs, discard the file. A checksum verifies file integrity. It cannot identify the publisher.

| System | Calculate SHA-256 in the download folder | Install |
| --- | --- | --- |
| Ubuntu 24.04 x64 | `sha256sum Termy-1.0.0-linux-amd64.deb` | `sudo apt install ./Termy-1.0.0-linux-amd64.deb` · Requires Bash and WebKitGTK 4.1. |
| macOS | `shasum -a 256 Termy-1.0.0-macos-arm64.dmg` | Open the image and drag Termy to Applications. Use `x64` for Intel and `arm64` for Apple Silicon. |
| Windows 10/11 x64 | `Get-FileHash .\Termy-1.0.0-windows-x64.exe -Algorithm SHA256` | Run the installer. Requires PowerShell and WebView2. |

For the beta, replace `1.0.0` with `1.1.0-beta.1`. The Windows and macOS packages are unsigned and the macOS app is unnotarized. Installation may be blocked by local policy.

## Projects

On first launch, set a local nickname, font size, cursor accent, Codex profile and startup behavior. **Saltar** or **Esc** skips setup. Revisit **Perfil** or click your nickname at the bottom of the sidebar. This name is independent of SSH usernames and provider accounts.

1. Choose **Añadir carpeta** and select a directory. Assign a name and a group, such as *Atlas API* in *Platform*.
2. Open **Nueva sesión → Terminal**. Run a server, split the view and use the second shell for tests. Right-click a tab to rename it.
3. At a local prompt, search the palette for a script. Termy discovers npm, pnpm and Composer scripts, Compose services, Make targets and common Git, Python and Rust tasks. Review the inserted command before pressing Enter.
4. Save a repeated sequence with **Nuevo flujo de trabajo**. Termy asks for confirmation before running a saved workflow.

By default, startup opens the last project. Search for **Restaurar proyectos abiertos al iniciar** to reopen all previously open projects. Quitting stops running sessions. Restoration creates fresh shells without replaying commands or reconnecting to hosts.

**Source preview** · Right-click a project or click its pencil to edit its name, group, description, color, icon and agents together. **Guardar** applies the changes without switching sessions. **Cancelar** discards the draft.

![Editing a project and its agents](images/project.png)

## Codex

Install and authenticate the Codex CLI separately. Termy looks for `CODEX_HOME` or `~/.codex`, configured `~/.codex-*` directories and `codex-*` launchers in `~/bin` and `~/.local/bin`. Choose a default under **Conexiones**. Right-click the Codex shortcut to select a profile for one launch.

- **Nueva sesión → Nuevo agente** saves a name, optional model and project instructions. For instance, ask an API reviewer to check the HTTP contract and identify missing tests.
- **Retomar Codex** opens the CLI session picker. **Explicar selección con Codex** lets you review selected text before sending it. Remove sensitive content first.
- Quota rings show remaining percentages derived from local Codex limit events. Hover for reset times. A dash means no valid reading for that interval. Different profiles may expose different intervals.
- Optional notifications use process exit, the terminal bell and recognized confirmation prompts. They can miss requests or signal a process that exited with an error.

## SSH and SFTP

**SSH → Dispositivos** lists saved destinations and literal `Host` aliases in `~/.ssh/config`. Termy leaves that file unchanged. Add aliases from included files manually. Wildcard entries are skipped.

1. Select **Nuevo dispositivo** and enter an alias, hostname or IP address. Leave user and port empty to use OpenSSH defaults.
2. Use the star to pin a favorite. The folder button adds a shortcut under **Nueva sesión** for the current project. One device can have shortcuts in several projects.
3. Click the device for SSH or **SFTP** for an interactive file transfer session. Both use local OpenSSH clients. Check the destination in the status bar. Listing devices does not initiate connections.
4. Edit or duplicate entries from the manager. Removing a saved entry deletes its local settings. **Mostrar alias ocultos** restores hidden aliases. Existing 1.0 shortcuts carry over.

**Source preview** · Connections start under **Dispositivos SSH**. Drag a tab or session onto a project, or right-click **Mover sesión a…** to assign or detach it without reconnecting. This affects the current session only. In **Editar dispositivo**, expand **Icono, color y características** to record the OS, version, hardware, tags, date added and next review. These searchable fields are entered manually.

## Connections

Open **Conexiones** and choose **Actualizar detección** after installing a client. **Estado** checks whether a detected account is still authenticated. The CLI handles sign-in.

| Service | What you can do |
| --- | --- |
| [GitHub CLI](https://cli.github.com/) | Sign in, list repositories and view pull requests. Switching the active account also affects `gh` outside Termy. |
| [GitLab CLI](https://docs.gitlab.com/cli/) | Sign in, check status and list repositories and merge requests. |
| [Atlassian CLI](https://developer.atlassian.com/cloud/acli/guides/install-acli/) | Sign in through the browser and list up to 50 unfinished Jira issues assigned to you. |
| Obsidian | Select a local vault, search paths among up to 10,000 Markdown files and open a note in Obsidian. Disconnecting leaves the files intact. |

Termy also detects installed Claude, Gemini, OpenCode and Copilot executables. Detection alone does not establish an authenticated account.

## Shortcuts

| Keys | Action |
| --- | --- |
| Ctrl + P at the prompt or Ctrl + Shift + P | Search commands, projects, agents and workflows |
| Ctrl + R / Ctrl + K at the prompt | Search project history / find a project |
| Tab / Right arrow | Browse completions / accept a suggestion |
| Ctrl + Shift + T / W | New terminal / close session |
| Ctrl + Shift + D | Split / reunite panes |
| Ctrl + Shift + F / E | Search output / open command blocks |
| Ctrl + Shift + B | Open an HTTP or HTTPS address in a separate window |
| Alt + N / Alt + 1–3 | New session menu / launch a project agent |

On macOS, use Cmd in place of Ctrl + Shift. Prompt integration works with local Bash and PowerShell. Command blocks keep up to 50 recent commands per session in memory with limited output. For images, use SIXEL or the iTerm2 protocol with explicit dimensions. From a Bash shell in the source checkout, try `scripts/imgcat src-tauri/icons/128x128.png`.

## Local data

Projects, instructions, aliases and preferences live in application local storage. History and workflows use `commands.sqlite3` in the app data directory for `io.github.daespasa.termy`. Termy does not encrypt these stores. Avoid secrets in commands, agent instructions and workflows. SSH authentication stays with OpenSSH.

Prefix a command with a space to exclude it from Termy's history. Use **Borrar historial del proyecto** to clear that project's history. Your shell and external services maintain independent records.

## Troubleshooting

| Symptom | Check |
| --- | --- |
| No device manager | Confirm you installed the beta. Stable 1.0 has basic SSH shortcuts. |
| Missing profile or CLI | Check the tool is on the desktop app's PATH, then use **Actualizar detección**. |
| Empty quota | Look for a recent limit reading in the selected Codex profile. Termy cannot infer a balance from token totals. |
| No suggestions | Try a local shell prompt. Full-screen programs and remote shells handle their own input. |

[Report a reproducible issue](https://github.com/daespasa/termy/issues) with your OS, architecture, version and sanitized steps.
