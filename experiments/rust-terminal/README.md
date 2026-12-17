# Llamp terminal lab (Linux)

See [the integrated Linux desktop](../../linux/COMPACT.md) to test the CPU engine with workspaces, agents and project tools.

The standalone binaries are a performance experiment. The standalone lab does not alter Llamp, load saved workspaces or run agents. Manual launches open a real interactive Bash in the current directory and read the user's Bash configuration.

## Build

Use stable Rust on x86-64 Linux. The X11 version expects a 24-bit display and DejaVu Sans Mono in the standard Ubuntu fonts directory. The GPUI build also needs Vulkan, Fontconfig, FreeType, XCB and xkbcommon-x11 development libraries.

```sh
cargo build --locked --release
cargo test --locked --release
target/release/llamp-lab cpu
target/release/llamp-lab gpui
```

For just the CPU renderer use `cargo build --locked --release --no-default-features`. For a separate CPU binary add `--target-dir target/cpu` to that build and pass `--cpu-binary target/cpu/release/llamp-lab` to the benchmark. The local compatibility crate forwards the xattr API used by zed-async-tar to xattr 1, since xattr 0.2 uses a removed Linux libc constant.

Both renderers use portable-pty and alacritty_terminal with 30,000 lines of scrollback per tab. The CPU renderer caches glyphs and sends only changed rows to X11. GPUI lays out one text element per visible line. Both wait for events while idle.

Use Ctrl+Shift+T to open a shell, Ctrl+Tab to switch, Ctrl+Shift+W to close and Shift+Page Up/Down to scroll. These are plain text prototypes with basic keyboard input. They do not implement full ANSI styling, complex text input, clipboard, the workspace sidebar, agents, file viewers, SSH management or browser features.

## Benchmark

Install Cage, Xwayland, xauth, xdpyinfo, xdotool, Python 3, psutil and Pillow with XCB support. The headless wrapper creates a private Xwayland display with DRI3. Set WLR_RENDER_DRM_DEVICE if your render node differs from /dev/dri/renderD128. Verify that GPUI reports software=false. Xvfb alone can test the CPU and GTK variants. Each test uses a new temporary home directory, empty environment apart from essential display and shell variables, one demo directory and a 1200 × 680 window. Benchmark output is JSON Lines. Renderer details are on stderr. Use a private directory for optional screenshots since local shell prompts can identify the machine.

```sh
./headless.sh python3 bench.py --rounds 3 gtk cpu gpui
./headless.sh python3 bench.py --rounds 4 --tabs 1 gtk4 gtk cpu gpui
```

Use `--stable /path/to/llamp` and `--native /path/to/termy-native` to override the two reference launchers. The optional GTK4 shell supports one tab. The order rotates between rounds. Commands run in the last shell, and the benchmark checks that all requested shells are distinct and running.

- PSS in MiB sums the application and child processes. The display server, compositor and dedicated GPU allocations outside process memory are excluded.
- Startup ends at the first marker from Bash in .bashrc. It does not measure first paint.
- The producer interval includes the Return key event, seq and writing the completion marker. It does not measure the last rendered frame.
- Memory is sampled at rest, after 10,000 lines and after extending the same terminal to 30,000 lines. Idle CPU time is measured over two seconds at the OS clock granularity.
- A fresh home includes any per-user initialization costs. System caches may already be warm. The GTK reference runs the full application. The Rust prototypes only estimate the cost of the terminal.

## Compact history experiment

The current branch replaces the CPU renderer’s eager font parsing with on-demand glyph rasterization using ab_glyph. Both lab renderers share a scrollback implementation. Alacritty owns the live screen and 64–319 recent rows under normal scrolling. Older rows are packed as UTF-8 text in LZ4 pages of 256 rows in memory. The oldest partial page is skipped as the 30,000-row limit advances. Rendering only decompresses pages that intersect the viewport. After 350 ms of inactivity following compaction, a background worker drops spare Alacritty rows and, on Linux with glibc, requests that the allocator release unused pages.

Use Shift+Home and Shift+End to jump to the beginning and end. Shift+Page Up and Shift+Page Down move within the history. The alternate screen does not expose archived rows. Archiving stores displayed text, including combining characters. Old rows keep their original line breaks. A second stream stores sparse cell styles and hyperlinks. The desktop uses Zstandard for both streams. After a burst, the engine keeps 16 recent rows for reflow. The standalone views still show plain text. The number of rows is capped, but memory varies with the content.

To reproduce the five-tab stress test, build the standalone CPU binary and run the following from this directory.

```sh
cargo build --release --locked --no-default-features --target-dir target/cpu
./headless.sh python3 bench.py --cpu-binary target/cpu/release/llamp-lab --fill-all --check-scroll cpu
./headless.sh python3 bench.py --cpu-binary target/cpu/release/llamp-lab --fill-all --check-scroll --logs cpu
```

By default the workload uses numbered rows. The logs option generates deterministic synthetic HTTP records with awk. The benchmark first sends 30,000 lines to the last terminal and then 30,000 to each other tab. It samples memory after settling, before paging. The optional scroll test compares screenshots after jumping to the oldest page, moving by a page, returning and jumping to the live prompt. The benchmark also verifies independent shell PIDs and tab closing. To compare against the original lab at commit fc2440e, use its standalone binary with the new benchmark and omit the scroll test, since the original lab lacks the jump shortcuts.
