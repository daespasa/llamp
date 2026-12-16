<p align="center">
  <img src="src-tauri/icons/128x128.png" width="72" alt="Termy">
</p>
<h1 align="center">Termy</h1>
<p align="center">A desktop terminal for working across projects, Codex profiles and SSH sessions.</p>

<p align="center">
  <a href="https://github.com/daespasa/termy/releases/latest"><img alt="Latest stable release" src="https://img.shields.io/github/v/release/daespasa/termy?color=76dabc&amp;label=stable&amp;style=flat-square"></a>
  <a href="https://github.com/daespasa/termy/actions/workflows/desktop.yml"><img alt="Linux, macOS, Windows" src="https://img.shields.io/badge/Linux%20%C2%B7%20macOS%20%C2%B7%20Windows-343841?style=flat-square"></a>
  <a href="https://github.com/daespasa/termy/releases"><img alt="Release downloads" src="https://img.shields.io/github/downloads/daespasa/termy/total?color=92baff&amp;label=downloads&amp;style=flat-square"></a>
  <a href="CONTRIBUTING.md"><img alt="Rust + Tauri 2" src="https://img.shields.io/badge/Rust-Tauri%202-c2acff?style=flat-square"></a>
</p>

**English** · [Español](README.es.md)　·　[User guide](docs/GUIDE.md)　·　[Development](CONTRIBUTING.md)　·　[Releases](https://github.com/daespasa/termy/releases)

Keep a local server running in one pane and run tests in the other. Switch repositories without losing your place, or open a remote shell alongside your work. Termy runs on **Linux, macOS and Windows**. The interface is currently in Spanish. You can use the terminal without a Codex account.

![Termy with grouped projects, Rust tests on the left and a local API server on the right](docs/images/workspace.png)

*Development build with sample projects and simulated terminal output. The screenshots below use the same demo workspace.*

## Download

Start with **1.0.0** for everyday use. Choose **1.1.0 beta 1** to try first-run setup, device management and SFTP.

| Platform | [Stable · 1.0.0](https://github.com/daespasa/termy/releases/tag/v1.0.0) | [Beta · 1.1.0-beta.1](https://github.com/daespasa/termy/releases/tag/v1.1.0-beta.1) |
| --- | --- | --- |
| Ubuntu 24.04 · x64 | [Download .deb](https://github.com/daespasa/termy/releases/download/v1.0.0/Termy-1.0.0-linux-amd64.deb) | [Download .deb](https://github.com/daespasa/termy/releases/download/v1.1.0-beta.1/Termy-1.1.0-beta.1-linux-amd64.deb) |
| macOS · Apple Silicon | [Download .dmg](https://github.com/daespasa/termy/releases/download/v1.0.0/Termy-1.0.0-macos-arm64.dmg) | [Download .dmg](https://github.com/daespasa/termy/releases/download/v1.1.0-beta.1/Termy-1.1.0-beta.1-macos-arm64.dmg) |
| macOS · Intel | [Download .dmg](https://github.com/daespasa/termy/releases/download/v1.0.0/Termy-1.0.0-macos-x64.dmg) | [Download .dmg](https://github.com/daespasa/termy/releases/download/v1.1.0-beta.1/Termy-1.1.0-beta.1-macos-x64.dmg) |
| Windows 10/11 · x64 | [Download .exe](https://github.com/daespasa/termy/releases/download/v1.0.0/Termy-1.0.0-windows-x64.exe) | [Download .exe](https://github.com/daespasa/termy/releases/download/v1.1.0-beta.1/Termy-1.1.0-beta.1-windows-x64.exe) |
| SHA-256 checksums | [SHA256SUMS](https://github.com/daespasa/termy/releases/download/v1.0.0/SHA256SUMS) | [SHA256SUMS](https://github.com/daespasa/termy/releases/download/v1.1.0-beta.1/SHA256SUMS) |

> **Before installing** · Windows and macOS packages are unsigned. The macOS app is also unnotarized. Your OS may block installation. [Check the file and follow the platform instructions](docs/GUIDE.md#installation).

## Your first session

1. Open **Añadir carpeta** (folder with a plus), choose a repository and give it a group name.
2. Select **Nueva sesión → Terminal**. Start your server, then press **Ctrl + Shift + D** to split the view.
3. At a local prompt, press **Ctrl + P** and search for a project task. Review the suggested command and press Enter to run it.
4. Switch to **Sesiones** to jump back to a running process. Use **Ctrl + R** at the prompt to search this project's command history.

## Inside Termy

| [![Codex accounts, quota rings and agents](docs/images/agents.png)](docs/images/agents.png) | [![SSH devices, favorites and SFTP](docs/images/devices.png)](docs/images/devices.png) |
| --- | --- |
| **Codex** · Choose a profile for one session, check the most recent local quota reading and run a project agent with its own instructions. | **SSH and SFTP** · Open a configured alias or pin a device to a project. The device manager and SFTP are available in the beta. |

- **Terminal** · Search scrollback, copy command output, display inline images and open a separate browser window.
- **Automation** · Discover scripts and services, save command sequences and review them before execution.
- **Integrations** · Use the local GitHub, GitLab and Jira CLIs or open a note in an Obsidian vault. Each connection is optional.

### In development

The source tree also includes [project icons, colors and descriptions](docs/images/project.png), device metadata and independent SSH sessions you can drag into projects. These changes are **not included in either installer above**.

## Learn more

- [User guide](docs/GUIDE.md) · Installation, shortcuts, profiles, troubleshooting and local data.
- [Build and contribute](CONTRIBUTING.md) · Architecture, dependencies, tests and reproducible screenshots.
- [Report an issue](https://github.com/daespasa/termy/issues) · Include your version, OS and steps to reproduce. Remove tokens, hostnames and private output.
- [Fonts and icons](public/assets/README.md) · Third-party credits and licenses. The repository currently has no project-wide license.
