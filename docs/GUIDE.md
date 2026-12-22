# Llamp user guide

[Home](../README.md) · **English** · [Español](GUIDE.es.md) · [Build from source](../CONTRIBUTING.md)

[Installation](#installation) · [Projects](#projects) · [Codex](#codex) · [SSH and SFTP](#ssh-and-sftp) · [Connections](#connections) · [Shortcuts](#shortcuts) · [Local data](#local-data) · [Troubleshooting](#troubleshooting)

Llamp was previously called **Termy**. Llamp keeps the same application identifier and preferences key to reuse existing data. Menu labels match the Spanish interface.

## Installation

Download [one installer and its matching SHA256SUMS](../README.md#download). Compare the digest for the exact filename, including version and architecture. If it differs, discard the file. A checksum verifies file integrity. It cannot identify the publisher.

| System | Calculate SHA-256 in the download folder | Install |
| --- | --- | --- |
| Ubuntu 24.04 x64 | `sha256sum Llamp-1.5.0-linux-amd64.deb` | `sudo apt install ./Llamp-1.5.0-linux-amd64.deb` · Requires Bash and WebKitGTK 4.1. |
| macOS | `shasum -a 256 Llamp-1.5.0-macos-arm64.dmg` | Open the image and drag the app to Applications. Use `x64` for Intel and `arm64` for Apple Silicon. |
| Windows 10/11 x64 | `Get-FileHash .\Llamp-1.5.0-windows-x64.exe -Algorithm SHA256` | Run the installer. Requires PowerShell and WebView2. |

The Windows and macOS packages are unsigned and the macOS app is unnotarized. Installation may be blocked by local policy.

## Projects

### Rust desktop for Linux · 1.5

Open **⋯ → Perfil y preferencias** in the top bar. The last row shows your nickname. The sidebar footer switches between **Proyectos** and **Sesiones** and shows the item count for the destination view. **SSH** opens your devices separately. Enable **Reducir movimiento** for instant menu and sidebar transitions.

Menus and dialogs appear over a dimmed, softly blurred view of Llamp. The background stays still while you navigate submenus. Terminals keep running and show the latest output when you dismiss the menu.

Choose **Fuente del terminal**, a terminal size from 8 to 26 points and **Fuente de la interfaz**. Press Enter on a selector to search by name. The terminal supports monospaced fonts discovered by Fontconfig. JetBrains Mono and Inter are bundled as fallbacks. Preview changes in the form and select **Guardar** to save or press **Esc** to discard them.

Open **⋯ → Cuotas de uso → Elegir cuotas visibles** or click a quota ring. Turn on the accounts and time windows you want and save your selection. You can hide every ring. Each provider has one ring. Selected accounts and periods rotate every five seconds, starting with the default Codex account if selected. **5h** means five hours and **7d** means one week. Hover to pause and use the scroll wheel to switch readings. **Restablecer selección automática** shows current readings and keeps a Codex ring when data is missing. Rotation leaves the agent account unchanged.

| Source | When a quota appears |
| --- | --- |
| Codex | Each profile supplies local limit events. You can select the five-hour and seven-day windows independently. |
| GitHub Copilot | Copilot CLI must have recorded `quotaSnapshots` in recent local session events. Unlimited plans are labelled separately. |
| Claude Code | Enable **Conectar la barra de estado de Claude Code**, save and start a fresh session from **Herramientas y cuentas**. A temporary settings file preserves your personal status command. The [Claude status line](https://code.claude.com/docs/en/statusline) must supply `rate_limits`. |
| OpenCode | If you use [OpenCode Quota](https://github.com/slkiser/opencode-quota/blob/main/docs/readme/external-integration.md), Llamp reads provider percentages from `$XDG_CACHE_HOME/opencode/quota-export.json` or `~/.cache/opencode/quota-export.json`. It discards readings older than 24 hours. |

Llamp checks local records every minute. **Actualizar lecturas locales** repeats the check without sending requests to providers. An empty ring can mean missing data, an expired reading or a depleted quota. Hover or open the ring to see its status and timestamp. With the Claude integration enabled, the quota cache stores only percentages and timestamps in `$XDG_DATA_HOME/llamp/quotas/claude.json` (default `~/.local/share/llamp/quotas/claude.json`).

### Sessions and profiles

In the Rust desktop for Linux, **Sesiones** shows what is open in each tab. Bash reports when you can type and identifies common commands such as Git, SSH and Cargo. Codex and other agents can report thinking, working or requesting attention from the signals visible in the terminal. The sidebar shows an open session when the client provides no recognizable signal. Detection runs locally.

Use the star to pin a project and click its group to collapse it. Each agent has a reasoning effort setting. **Ctrl + ,** opens the profile and project restore settings. On exit, Llamp remembers folders and starts fresh shells next time. SSH connections and commands require an explicit action. Choose the background option to keep processes running.

**F1** shows shortcuts. **F2** renames a session. **Ctrl + Shift + J** opens Jira and **Ctrl + Shift + N** opens Obsidian. Jira search uses the local `acli` session. **Ctrl + Alt + V** lets you review an image before attaching it to Codex. Temporary captures are removed on normal exit.

On Linux, use **Proyectos** at the bottom of the sidebar and select **Importar proyectos Git**. Open **Herramientas y cuentas** to review installed clients and connect GitHub, GitLab and Jira. Run `llamp-img example.png` for an inline thumbnail. The browser opens in a side panel. The SSH star links a device to the current project for priority listing. Connecting still opens a separate session.

On macOS, the red, yellow and green window buttons are on the top left. Linux and Windows keep their controls on the right.

Choose **Importar proyectos Git** to select folders, then **Permitir y buscar** to allow one search. Review the results before adding them. Open **Perfil → Herramientas de IA** to review detected clients or register one by its executable path.

On first launch, set a local nickname, font size, cursor accent, Codex profile and startup behavior. **Saltar** or **Esc** skips setup. Revisit **Perfil** or click your nickname at the bottom of the sidebar. This name is independent of SSH usernames and provider accounts.

1. Choose **Añadir carpeta** and select a directory. Assign a name and a group, such as *Atlas API* in *Platform*.
2. Open **Nueva sesión → Terminal**. Run a server, split the view and use the second shell for tests. Right-click a tab to rename it.
3. At a local prompt, search the palette for a script. Llamp discovers npm, pnpm and Composer scripts, Compose services, Make targets and common Git, Python and Rust tasks. Review the inserted command before pressing Enter.
4. Save a repeated sequence with **Nuevo flujo de trabajo**. Llamp asks for confirmation before running a saved workflow.

By default, startup opens the last project. Search for **Restaurar proyectos abiertos al iniciar** to reopen all previously open projects. Quitting stops running sessions. Restoration creates fresh shells without replaying commands or reconnecting to hosts.

Right-click a project or click its pencil to edit its name, group, description, color, icon and agents together. **Guardar** applies the changes without switching sessions. **Cancelar** discards the draft.

![Editing a project and its agents](images/linux-project.png)

## Files and alerts

Open **Archivos** with Ctrl + Shift + L or pick a file with Ctrl + Shift + O. Expand directories to load their contents and filter visible names. The tree lists up to 5,000 entries per directory and skips symbolic links.

The read-only viewer supports TXT, rendered Markdown and highlighted code (JS, PHP, INI, SQL) in UTF-8 up to 2 MiB, images up to 12 MiB and paginated PDFs with zoom up to 32 MiB.

Drop files on a local terminal at the command prompt to insert paths. You decide when to press Enter. SSH and SFTP sessions reject local paths. Drop a file outside the terminal to preview it.

A bell marks a background agent that finished or needs attention. Open its session to clear the indicator. This works even with desktop notifications disabled.

## Codex

Install and authenticate the Codex CLI separately. Llamp looks for `CODEX_HOME` or `~/.codex`, configured `~/.codex-*` directories and `codex-*` launchers in `~/bin` and `~/.local/bin`. Choose a default under **Conexiones**. Right-click the Codex shortcut to select a profile for one launch.

- **Nueva sesión → Nuevo agente** saves a name, optional model and project instructions. For instance, ask an API reviewer to check the HTTP contract and identify missing tests.
- **Retomar Codex** opens the CLI session picker. **Explicar selección con Codex** lets you review selected text before sending it. Remove sensitive content first.
- Quota rings show remaining percentages derived from local Codex limit events. Hover for reset times. A dash means no valid reading for that interval. Different profiles may expose different intervals.
- Optional notifications use process exit, the terminal bell and recognized confirmation prompts. They can miss requests or signal a process that exited with an error.

## SSH and SFTP

**SSH → Dispositivos** lists saved destinations and literal `Host` aliases in `~/.ssh/config`. Llamp leaves that file unchanged. Add aliases from included files manually. Wildcard entries are skipped.

1. Select **Nuevo dispositivo** and enter an alias, hostname or IP address. Leave user and port empty to use OpenSSH defaults.
2. Use the star to pin a favorite. The folder button adds a shortcut under **Nueva sesión** for the current project. One device can have shortcuts in several projects.
3. Click the device for SSH or **SFTP** for an interactive file transfer session. Both use local OpenSSH clients. Check the destination in the status bar. Listing devices does not initiate connections.
4. Edit or duplicate entries from the manager. Removing a saved entry deletes its local settings. **Mostrar alias ocultos** restores hidden aliases. Existing 1.0 shortcuts carry over.

Connections start under **Dispositivos SSH**. Drag a tab or session onto a project, or right-click **Mover sesión a…** to assign or detach it without reconnecting. This affects the current session only. In **Editar dispositivo**, expand **Icono, color y características** to record the OS, version, hardware, tags, date added and next review. These searchable fields are entered manually.

## Connections

Open **Conexiones** and choose **Actualizar detección** after installing a client. **Estado** checks whether a detected account is still authenticated. The CLI handles sign-in.

| Service | What you can do |
| --- | --- |
| [GitHub CLI](https://cli.github.com/) | Sign in, list repositories and view pull requests. Switching the active account also affects `gh` outside Llamp. |
| [GitLab CLI](https://docs.gitlab.com/cli/) | Sign in, check status and list repositories and merge requests. |
| [Atlassian CLI](https://developer.atlassian.com/cloud/acli/guides/install-acli/) | Sign in through the browser and list up to 50 unfinished Jira issues assigned to you. |
| Obsidian | Select a local vault, search paths among up to 10,000 Markdown files and open a note in Obsidian. Disconnecting leaves the files intact. |

Llamp also detects installed Claude, Gemini, OpenCode and Copilot executables. Detection alone does not establish an authenticated account.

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

On Linux, Llamp stores settings in `~/.config/llamp/workspace.json` and history and workflows in `~/.local/share/llamp/commands.sqlite3`. When either file is missing, Llamp looks for earlier data under `termy`, then the WebKitGTK installation. The original files stay in place. Close previous sessions before upgrading to avoid writing to two different profiles.

On macOS and Windows, projects, instructions, aliases and preferences live in application local storage. History and workflows use `commands.sqlite3` in the app data directory for `io.github.daespasa.termy`. Llamp does not encrypt these stores. Avoid secrets in commands, agent instructions and workflows. SSH authentication stays with OpenSSH.

Prefix a command with a space to exclude it from Llamp's history. Use **Borrar historial del proyecto** to clear that project's history. Your shell and external services maintain independent records.

## Troubleshooting

| Symptom | Check |
| --- | --- |
| No device manager | Update to 1.5.0 and open **SSH → Dispositivos**. |
| Missing profile or CLI | Check the tool is on the desktop app's PATH, then use **Actualizar detección**. |
| Empty quota | Look for a recent limit reading in the selected Codex profile. Llamp cannot infer a balance from token totals. |
| No suggestions | Try a local shell prompt. Full-screen programs and remote shells handle their own input. |

[Report a reproducible issue](https://github.com/daespasa/llamp/issues) with your OS, architecture, version and sanitized steps.
