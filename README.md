<p align="center">
  <img src="src-tauri/icons/128x128.png" width="72" alt="Llamp">
</p>
<h1 align="center">Llamp</h1>
<p align="center">A desktop terminal for working across projects, Codex profiles and SSH sessions.</p>

<p align="center">
  <a href="https://github.com/daespasa/llamp/releases/latest"><img alt="Latest stable release" src="https://img.shields.io/github/v/release/daespasa/llamp?color=76dabc&amp;label=stable&amp;style=flat-square"></a>
  <a href="https://github.com/daespasa/llamp/actions/workflows/desktop.yml"><img alt="Linux, macOS, Windows" src="https://img.shields.io/badge/Linux%20%C2%B7%20macOS%20%C2%B7%20Windows-343841?style=flat-square"></a>
  <a href="https://github.com/daespasa/llamp/releases"><img alt="Release downloads" src="https://img.shields.io/github/downloads/daespasa/llamp/total?color=92baff&amp;label=downloads&amp;style=flat-square"></a>
  <a href="CONTRIBUTING.md"><img alt="Rust and Tauri 2" src="https://img.shields.io/badge/Rust-Tauri%202-c2acff?style=flat-square"></a>
</p>

**English** · [Español](README.es.md)　·　[User guide](docs/GUIDE.md)　·　[Development](CONTRIBUTING.md)　·　[Releases](https://github.com/daespasa/llamp/releases)

Keep a local server running in one pane and run tests in the other. Switch repositories without losing your place, or open a remote shell alongside your work. Llamp runs on **Linux, macOS and Windows**. The interface is currently in Spanish. You can use the terminal without a Codex account.

![Llamp with grouped projects, Rust tests on the left and a local API server on the right](docs/images/linux-workspace.png)

*Llamp 1.5.0 on Linux. All screenshots use sample projects, accounts, quota readings and terminal output.*

Llamp 1.5 brings a native Rust desktop to Linux with compressed scrollback, separate terminal and interface fonts, and one quota ring per provider. On macOS and Windows, the Tauri and xterm.js desktop supports adjustable panes and a docked browser. Press **F1** for shortcuts and **Ctrl + comma** for preferences.

## Download

Llamp means *lightning* in Valencian. Llamp detects local AI tools, lets you choose which Git projects to add and places colored window controls on the left on macOS.

| Platform | [Stable · 1.5.0](https://github.com/daespasa/llamp/releases/tag/v1.5.0) |
| --- | --- |
| Ubuntu 24.04 · x64 | [Download .deb](https://github.com/daespasa/llamp/releases/download/v1.5.0/Llamp-1.5.0-linux-amd64.deb) |
| macOS · Apple Silicon | [Download .dmg](https://github.com/daespasa/llamp/releases/download/v1.5.0/Llamp-1.5.0-macos-arm64.dmg) |
| macOS · Intel | [Download .dmg](https://github.com/daespasa/llamp/releases/download/v1.5.0/Llamp-1.5.0-macos-x64.dmg) |
| Windows 10/11 · x64 | [Download .exe](https://github.com/daespasa/llamp/releases/download/v1.5.0/Llamp-1.5.0-windows-x64.exe) |
| SHA-256 checksums | [SHA256SUMS](https://github.com/daespasa/llamp/releases/download/v1.5.0/SHA256SUMS) |

> **Before installing** · Windows and macOS packages are unsigned. The macOS app is also unnotarized. Your OS may block installation. [Check the file and follow the platform instructions](docs/GUIDE.md#installation).

## Linux performance

With **five idle terminals**, Llamp 1.5.0 and its Bash processes used **9.93 MiB**. After each terminal printed 30,000 lines, idle memory rose to **13.65 MiB**. Average CPU usage stayed below 0.01% of one core in both idle scenarios.

| Scenario | Llamp RAM | Total RAM | Llamp CPU | Total CPU |
| --- | ---: | ---: | ---: | ---: |
| 1 idle terminal | 4.71 MiB | 5.75 MiB | < 0.01% | < 0.01% |
| 5 idle terminals | 5.69 MiB | 9.93 MiB | < 0.01% | < 0.01% |
| 5 terminals, one printing about 1,000 lines/s | 8.38 MiB | 12.63 MiB | 11.53% | 14.00% |
| 5 idle terminals after printing 150,000 lines | 9.35 MiB | 13.65 MiB | < 0.01% | < 0.01% |

<details>
<summary>Hardware, workload and measurement method</summary>

- **Environment** · Ubuntu 24.04 x64, Intel Core i5-8350U and a 1300 × 800 window under Xvfb. The test profile contained 26 projects and two simulated Codex accounts.
- **Measurement** · One run of about 10 seconds per scenario. RAM is the median proportional set size (PSS), sampled every 250 ms. CPU is the interval average, with 100% representing one core.
- **Scope** · Totals include Llamp and its Bash processes. During the output test, Bash generated batches of 50 lines roughly every 50 ms. The browser, AI agents and display server are excluded.
- **Interpretation** · In a separate test after navigating the interface, five terminals used 12.80 MiB and reached 13.18 MiB with the menu open. These are point samples. Results vary with hardware, scrollback and active processes.

[Download measurements for all four scenarios (CSV)](docs/linux-1.5.0.csv)

</details>

## Your first session

1. Open **Añadir carpeta** (folder with a plus), choose a repository and give it a group name.
2. Select **Nueva sesión → Terminal**. Start your server, then press **Ctrl + Shift + D** to split the view.
3. At a local prompt, press **Ctrl + P** and search for a project task. Review the suggested command and press Enter to run it.
4. Switch to **Sesiones** to jump back to a running process. Use **Ctrl + R** at the prompt to search this project's command history.

## Inside Llamp

| Project agents | SSH devices |
| --- | --- |
| [![New session with Codex profiles and three agents](docs/images/linux-agents.png)](docs/images/linux-agents.png) | [![Linked, pinned and saved servers](docs/images/linux-devices.png)](docs/images/linux-devices.png) |
| Pick an account for the session or an agent with project instructions. | Link a server to the project or open a separate SSH or SFTP session. |
| **Usage limits** | **Profile and preferences** |
| [![Remaining quotas and reset times by account and period](docs/images/linux-quotas.png)](docs/images/linux-quotas.png) | [![Fonts, cursor color and session settings](docs/images/linux-preferences.png)](docs/images/linux-preferences.png) |
| Choose which readings rotate in each sidebar ring. | Set fonts, notifications and which projects reopen at startup. |

[Main menu](docs/images/linux-menu.png) · [Edit a project and its agents](docs/images/linux-project.png)

- **Terminal** · Search scrollback, copy command output, display inline images and open a separate browser window.
- **Automation** · Discover scripts and services, save command sequences and review them before execution.
- **Integrations** · Use the local GitHub, GitLab and Jira CLIs or open a note in an Obsidian vault. Each connection is optional.

## First launch and local discovery

Llamp opens **Inicio** without scanning directories or importing catalogues. Choose **Importar proyectos Git** on the welcome screen or under **Proyectos**. Pick one or more roots, review the paths and click **Permitir y buscar**. Every scan requires fresh permission. Llamp looks for Git directories and worktree `.git` files, skipping links and dependency folders such as `node_modules`, `vendor` and `.venv`. Cancel at any time. Review names and paths, tick the projects you want and click **Importar seleccionados**. Existing projects are disabled. Use **Añadir proyecto** to pick one folder manually.

Declining or cancelling leaves the catalogue unchanged. Existing installations retain their local projects and preferences.

Open **Herramientas y cuentas** on Linux or **Perfil → Herramientas de IA** on macOS and Windows to review detected clients. Detection runs locally. Llamp reads explicit Codex quotas per profile and discards expired percentages.

On Linux, open **⋯ → Cuotas de uso → Elegir cuotas visibles** to choose accounts and periods for each provider. Each ring switches readings every five seconds. Hover to pause or scroll to switch. [Connect a quota source](docs/GUIDE.md#rust-desktop-for-linux--15).

### Local coverage on Linux

Any listed signal suffices. Llamp checks executables on PATH and in local program directories, and extensions with a `package.json` under the `extensions` directory of `.vscode`, `.vscode-insiders`, `.vscode-oss`, `.cursor` or `.windsurf`. Add adapters in [tools.rs](src-tauri/src/tools.rs). Each may return multiple readings with a provider, profile and sample.

| Tool | Executable | Extension or directory | Quota | Multiple profiles |
|---|---|---|---|---|
| Codex | `codex`, `codex-*` | `openai.chatgpt`, `$CODEX_HOME/sessions`, `~/.codex*/sessions` | OpenAI | Yes |
| Claude Code | `claude` | [`anthropic.claude-code`](https://marketplace.visualstudio.com/items?itemName=anthropic.claude-code) | Opt-in status line | No |
| Antigravity | `antigravity`, `agy` | `~/.config/Antigravity` | No | No |
| [OpenCode](https://opencode.ai/docs/cli) | `opencode` | — | Local export | No |
| Gemini CLI | `gemini` | — | No | No |
| GitHub Copilot CLI | `copilot` | — | Local events | No |
| Cursor | `cursor`, `cursor-agent` | `~/.config/Cursor` | No | No |
| Windsurf | `windsurf` | `~/.config/Windsurf` | No | No |
| [Qwen Code](https://github.com/QwenLM/qwen-code) | `qwen` | — | No | No |
| Kilo Code | `kilo`, `kilocode` | `kilocode.kilo-code`, [`kilocode.kilo-code-v2`](https://marketplace.visualstudio.com/items?itemName=kilocode.kilo-code-v2) | No | No |
| Cline | `cline` | [`saoudrizwan.claude-dev`](https://marketplace.visualstudio.com/items?itemName=saoudrizwan.claude-dev) | No | No |
| Roo Code | — | [`rooveterinaryinc.roo-cline`](https://marketplace.visualstudio.com/items?itemName=RooVeterinaryInc.roo-cline) | No | No |
| [Aider](https://aider.chat/docs/install.html) | `aider` | — | No | No |
| [Continue](https://docs.continue.dev/cli/quickstart) | `cn` | [`continue.continue`](https://marketplace.visualstudio.com/items?itemName=Continue.continue) | No | No |
| [Ollama](https://docs.ollama.com/linux) | `ollama` | — | No | No |
| GitHub Copilot (VS Code) | — | [`github.copilot`](https://marketplace.visualstudio.com/items?itemName=GitHub.copilot) | No | No |

## Learn more

- [User guide](docs/GUIDE.md) · Installation, shortcuts, profiles, troubleshooting and local data.
- [Build and contribute](CONTRIBUTING.md) · Architecture, dependencies, tests and reproducible screenshots.
- [Report an issue](https://github.com/daespasa/llamp/issues) · Include your version, OS and steps to reproduce. Remove tokens, hostnames and private output.
- [Fonts and icons](public/assets/README.md) · Third-party credits and licenses. The repository currently has no project-wide license.
