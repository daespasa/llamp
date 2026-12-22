# Developing Llamp

[Home](README.md) · **English** · [Español](CONTRIBUTING.es.md) · [User guide](docs/GUIDE.md)

## Run the desktop app

Install Node.js 22.13 or later, stable Rust and the [Tauri 2 prerequisites for your platform](https://v2.tauri.app/start/prerequisites/). Ubuntu builds need WebKitGTK 4.1 development files. The [Desktop workflow](.github/workflows/desktop.yml) lists the packages used on Ubuntu 24.04.

```sh
git clone https://github.com/daespasa/llamp.git
cd llamp
npm ci
npm run tauri dev
```

The desktop build starts real processes and can detect local CLI profiles. Use a disposable OS account for demos. To work with fictional data, use the browser tests below.

## Linux desktop

Install the Ubuntu packages listed in the Desktop workflow. Run these commands from the repository root. Tests use a temporary home and Xvfb. The package is written to `linux/target/release/bundle/deb`.

```sh
export LLAMP_VERSION=1.5.0 LLAMP_RENDERER=rust
bash linux/build-rust.sh check
bash linux/package.sh
bash linux/test-rust.sh linux/target/release/bundle/deb/llamp_1.6.0_amd64.deb
```

The [Linux desktop](experiments/rust-terminal/src/desk.rs) and terminal renderer run in Rust. The browser uses WebKitGTK in a separate process. The package includes font and media helpers. See the [acceptance checks](experiments/rust-terminal/PARITY.md). The earlier GTK and VTE implementations remain available for comparison.

## Where to make changes

| Area | Entry points |
| --- | --- |
| Window, tabs, splits and command palette | [main.js](src/main.js), [ui.js](src/ui.js), [style.css](src/style.css) |
| Project settings and onboarding | [projects.js](src/projects.js), [profile.js](src/profile.js) |
| SSH inventory, session moves and provider menus | [devices.js](src/devices.js), [session-move.js](src/session-move.js), [connections.js](src/connections.js) |
| xterm.js, prompt integration and command blocks | [terminal.js](src/terminal.js), [bash.rc](src-tauri/src/bash.rc) |
| Native terminal processes and Tauri commands | [main.rs](src-tauri/src/main.rs), [remote.rs](src-tauri/src/remote.rs) |
| SQLite history, task discovery, profiles and quota | [commands.rs](src-tauri/src/commands.rs), [profiles.rs](src-tauri/src/profiles.rs), [quota.rs](src-tauri/src/quota.rs) |

The webview renders each terminal with xterm.js. Rust opens a pseudoterminal via `portable-pty`, forwards input and resize events, and streams output back to the view. Moving a session changes its grouping while retaining the running process.

## Test a change

Run from the repository root. Start the preview in one terminal and keep it open.

```sh
cargo test --locked --lib --manifest-path src-tauri/Cargo.toml
npm run build
npx vite preview --port 49152 --strictPort
```

In a second terminal, install the browser test runner locally and run the checks.

```sh
npm install --no-save --package-lock=false playwright@1.66.0
npx playwright install chromium
node tests/desktop.cjs
node tests/files.cjs
node tests/discovery.cjs
node tests/productivity.cjs
node tests/workspace.cjs
node tests/layout.cjs
node tests/browser.cjs
```

The browser tests substitute a simulated native bridge. For native changes, also test the affected platform with a temporary profile. Report which platforms you tested and which operations were simulated.

## Refresh screenshots

With the preview running, use `node tests/screenshots.cjs`. It generates four PNGs under [docs/images](docs/images) using the production UI and synthetic terminal output. Check the images before committing. Keep personal paths, real account names, hostnames, tokens and work data out of examples, screenshots and logs.

## Packages and changes

Run `npm run tauri build` for a local package. Maintainers can run [Desktop](https://github.com/daespasa/llamp/actions/workflows/desktop.yml) manually with **bundle** to generate four platform artifacts. Publishing a release is a separate step.

For a bug report, include the app version, platform, architecture, expected behavior, actual result and minimal reproduction. For a pull request, explain the user-visible change, include test results and update both language versions. Discuss substantial changes in [Issues](https://github.com/daespasa/llamp/issues) first. Check the [asset credits](public/assets/README.md) before changing bundled resources.

Use [Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/) for commit messages, such as `fix(ssh): preserve the active session when moving tabs`.
