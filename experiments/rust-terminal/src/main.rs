mod activity;
mod address;
use activity::{Filter, Session, Signals};
mod codec;
mod connect;
mod cpu;
mod desk;
mod history;
mod inline;
mod input;
mod preview;
mod raster;
mod rings;
mod selection;
mod shell;
mod transfer;
use history::Screen;
#[cfg(feature = "gpui")]
mod gpu;

use alacritty_terminal::{
    event::{Event, EventListener},
    grid::Scroll,
    term::test::TermSize,
    vte::ansi::Processor,
};
use anyhow::Result;
use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};
use std::{
    io::{Read, Write},
    sync::{Arc, Mutex, OnceLock},
    thread,
};

fn reclaim() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: malloc_trim is thread-safe, takes no pointers, and only
    // releases unused memory. Call it outside any application locks.
    unsafe {
        libc::malloc_trim(0);
    }
}
type Writer = Arc<Mutex<Box<dyn Write + Send>>>;
struct Reply(Writer, Signals, Option<shell::Shell>);
impl EventListener for Reply {
    fn send_event(&self, e: Event) {
        if let Event::Title(ref title) = e
            && let Some(hook) = &self.2
        {
            hook.title(title);
        }
        if matches!(e, Event::Bell) {
            self.1.bell();
        }
        if let Event::PtyWrite(s) = e {
            let _ = self.0.lock().unwrap().write_all(s.as_bytes());
        }
    }
}
/// One process launched directly in a PTY. Arguments never pass through an
/// interactive shell, including prompts, paths and remote device names.
#[derive(Clone)]
struct Program {
    executable: std::path::PathBuf,
    args: Vec<std::ffi::OsString>,
    env: Vec<(&'static str, std::ffi::OsString)>,
    title: String,
    account: Option<usize>,
    retain: bool,
    agent: bool,
}
impl Program {
    fn new(executable: impl Into<std::path::PathBuf>, title: impl Into<String>) -> Self {
        Self {
            executable: executable.into(),
            args: vec![],
            env: vec![],
            title: title.into(),
            account: None,
            retain: false,
            agent: false,
        }
    }
    fn arg(&mut self, value: impl Into<std::ffi::OsString>) {
        self.args.push(value.into())
    }
}
struct Tab {
    size: PtySize,
    gallery: Arc<Mutex<inline::Gallery>>,
    attachment: Option<tempfile::NamedTempFile>,
    device: Option<(Box<desk::devices::Device>, bool)>,
    suggestion: Option<(String, String)>,
    shell: Option<shell::Shell>,
    activity: Session,
    account: Option<usize>,
    retain: bool,
    agent: bool,
    local: bool,
    id: u64,
    selection: input::Selection,
    project: usize,
    title: String,
    path: Option<std::path::PathBuf>,
    screen: Arc<Mutex<Screen<Reply>>>,
    writer: Writer,
    master: Box<dyn MasterPty + Send>,
    idle: std::sync::mpsc::SyncSender<()>,
    pid: Option<u32>,
    status: Arc<OnceLock<u32>>,
    child: Arc<Mutex<Box<dyn portable_pty::Child + Send + Sync>>>,
}
impl Drop for Tab {
    fn drop(&mut self) {
        let mut child = self.child.lock().unwrap();
        if self.status.get().is_none() && !matches!(child.try_wait(), Ok(Some(_))) {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
struct Lab {
    rc: Option<std::fs::File>,
    next_id: u64,
    split: Option<[u64; 2]>,
    font: u16,
    cursor: u32,
    area: (usize, usize),
    tabs: Vec<Tab>,
    active: usize,
    size: PtySize,
    wake: async_channel::Sender<()>,
}
impl Lab {
    fn new(wake: async_channel::Sender<()>) -> Result<Self> {
        let mut app = Self::empty(wake);
        app.open()?;
        Ok(app)
    }
    fn empty(wake: async_channel::Sender<()>) -> Self {
        Self {
            rc: None,
            next_id: 1,
            split: None,
            font: 12,
            cursor: 0x79dfbf,
            area: (1300, 800),
            tabs: vec![],
            active: 0,
            wake,
            size: PtySize {
                rows: 37,
                cols: 127,
                ..Default::default()
            },
        }
    }
    fn open(&mut self) -> Result<()> {
        let t = self.tabs.get(self.active);
        self.launch(
            t.map_or(0, |t| t.project),
            t.and_then(|t| t.path.clone()),
            None,
        )
    }
    fn launch(
        &mut self,
        project: usize,
        path: Option<std::path::PathBuf>,
        program: Option<Program>,
    ) -> Result<()> {
        let title = if let Some(program) = &program {
            program.title.clone()
        } else {
            (1..)
                .map(|i| {
                    if i == 1 {
                        "Terminal".into()
                    } else {
                        format!("Terminal {i}")
                    }
                })
                .find(|name| {
                    !self
                        .tabs
                        .iter()
                        .any(|t| t.project == project && t.title == *name)
                })
                .unwrap()
        };
        let size = self.size;
        let pair = native_pty_system().openpty(size)?;
        let mut shell = None;
        let mut cmd = if let Some(program) = &program {
            let mut cmd = CommandBuilder::new(&program.executable);
            for arg in &program.args {
                cmd.arg(arg);
            }
            for (key, value) in &program.env {
                cmd.env(key, value);
            }
            cmd
        } else {
            let mut cmd = CommandBuilder::new("/bin/bash");
            if path.is_some() {
                shell = Some(shell::Shell::configure(&mut self.rc, &mut cmd)?);
            }
            cmd.arg("-i");
            cmd
        };
        if let Some(dir) = &path {
            cmd.cwd(dir);
        }
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        cmd.env("TERM_PROGRAM", "Llamp");
        let mut reader = pair.master.try_clone_reader()?;
        let writer = Arc::new(Mutex::new(pair.master.take_writer()?));
        let child = pair.slave.spawn_command(cmd)?;
        let pid = child.process_id();
        let child = Arc::new(Mutex::new(child));
        let weak_child = Arc::downgrade(&child);
        let status = Arc::new(OnceLock::new());
        let activity = Session::default();
        let signals = activity.signals.clone();
        let agent = program
            .as_ref()
            .is_some_and(|p| p.agent || p.account.is_some());
        let screen = Arc::new(Mutex::new(Screen::new(
            TermSize::new(size.cols as _, size.rows as _),
            Reply(writer.clone(), signals.clone(), shell.clone()),
        )));
        let wake = self.wake.clone();
        let (idle, updates) = std::sync::mpsc::sync_channel(1);
        let id = self.next_id;
        self.next_id += 1;
        let gallery = Arc::new(Mutex::new(inline::Gallery::default()));
        self.tabs.push(Tab {
            size,
            gallery: gallery.clone(),
            attachment: None,
            device: None,
            suggestion: None,
            shell: shell.clone(),
            activity,
            local: program.is_none(),
            account: program.as_ref().and_then(|p| p.account),
            agent,
            retain: program.as_ref().is_some_and(|p| p.retain),
            id,
            selection: input::Selection::default(),
            idle: idle.clone(),
            project,
            title,
            path,
            screen: screen.clone(),
            writer,
            master: pair.master,
            pid,
            status: status.clone(),
            child,
        });
        self.focus(self.tabs.len() - 1);
        // Batch cache reclamation away from keystrokes and continuous output.
        // Weak ownership lets closing a tab release its grid immediately.
        let weak = Arc::downgrade(&screen);
        let inspect = signals.clone();
        let inspected = wake.clone();
        thread::spawn(move || {
            use std::{sync::mpsc::RecvTimeoutError, time::Duration};
            while updates.recv().is_ok() {
                loop {
                    match updates.recv_timeout(Duration::from_millis(350)) {
                        Ok(()) => continue,
                        Err(RecvTimeoutError::Disconnected) => return,
                        Err(RecvTimeoutError::Timeout) => break,
                    }
                }
                let Some(tab) = weak.upgrade() else { return };
                if agent {
                    inspect.inspect();
                    let _ = inspected.try_send(());
                }
                let freed = tab.lock().unwrap().trim_cache();
                if freed {
                    // Alacritty reserves 1,000 spare rows. Free glibc arena
                    // pages as well as truncating the unused rows.
                    reclaim();
                }
            }
        });
        thread::spawn(move || {
            let mut parser = Processor::<alacritty_terminal::vte::ansi::StdSyncHandler>::new();
            let mut buf = [0; 32768];
            let mut scan = inline::Scanner::default();
            while let Ok(n) = reader.read(&mut buf) {
                if n == 0 {
                    break;
                }
                let mut changed = false;
                let mut trim = agent;
                scan.feed(&buf[..n], |part| {
                    use alacritty_terminal::grid::Dimensions;
                    changed = true;
                    match part {
                        inline::Part::Text(bytes) => {
                            let mut state = screen.lock().unwrap();
                            if let Some(hook) = &shell {
                                hook.advance(&mut state, &mut parser, bytes);
                            } else {
                                state.advance(&mut parser, bytes);
                            }
                            trim |= state.has_spare_rows();
                        }
                        inline::Part::Image(image) => {
                            let (cols, rows) = {
                                let state = screen.lock().unwrap();
                                let g = state.term.grid();
                                (g.columns() as u32, g.screen_lines() as u32)
                            };
                            // Decode, resize and compress outside both locks.
                            let prepared = image.prepare(cols, rows);
                            let mut state = screen.lock().unwrap();
                            gallery
                                .lock()
                                .unwrap()
                                .place(&mut state, &mut parser, prepared);
                            trim |= state.has_spare_rows();
                            drop(state);
                            reclaim();
                        }
                    }
                });
                if changed {
                    signals.output();
                    if trim {
                        let _ = idle.try_send(());
                    }
                    let _ = wake.try_send(());
                }
            }
            // The PTY can close before the kernel makes the exit status
            // available. Do not lose that last wake or poll all live children.
            let mut delay = 1;
            while let Some(c) = weak_child.upgrade() {
                let mut child = c.lock().unwrap();
                match child.try_wait() {
                    Ok(None) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    result => {
                        let code = result.ok().flatten().map_or(1, |s| s.exit_code());
                        let _ = status.set(code);
                        let _ = wake.try_send(());
                        break;
                    }
                }
                drop(child);
                drop(c);
                std::thread::sleep(std::time::Duration::from_millis(delay));
                delay = (delay * 2).min(250);
            }
        });
        Ok(())
    }
    fn cell(&self) -> (usize, usize) {
        let size = self.font as usize;
        ((size * 5 + 3) / 6, (size * 5 + 1) / 3)
    }
    fn focus(&mut self, index: usize) {
        if let Some(pair) = &mut self.split {
            let next = self.tabs[index].id;
            if !pair.contains(&next) {
                pair[usize::from(pair[1] == self.tabs[self.active].id)] = next;
            }
        }
        self.active = index;
    }
    fn divide(&mut self) -> Result<()> {
        if self.split.take().is_none() {
            let old = self.tabs[self.active].id;
            // Keep the existing shell, open a fresh local terminal beside it.
            self.open()?;
            self.split = Some([old, self.tabs[self.active].id]);
        }
        Ok(())
    }
    fn pane(&self, side: usize) -> Option<usize> {
        if let Some(pair) = self.split {
            self.tabs.iter().position(|t| t.id == pair[side])
        } else {
            (side == 0 && self.active < self.tabs.len()).then_some(self.active)
        }
    }
    fn pane_width(&self) -> usize {
        self.area.0 / if self.split.is_some() { 2 } else { 1 }
    }
    fn resize(&mut self, w: usize, h: usize) {
        self.area = (w, h);
        let (cw, ch) = self.cell();
        let cols = (self.pane_width().saturating_sub(24) / cw).clamp(2, 1024) as u16;
        let rows = (h.saturating_sub(56) / ch).clamp(2, 400) as u16;
        self.size.cols = cols;
        self.size.rows = rows;
        self.fit_panes();
    }
    // Hidden PTYs retain their own last viewport. Reflow once, when a tab
    // becomes visible, instead of reflowing every hidden grid on drag.
    fn fit_panes(&mut self) {
        for side in 0..=usize::from(self.split.is_some()) {
            let Some(i) = self.pane(side) else { continue };
            let t = &mut self.tabs[i];
            let size = self.size;
            if (t.size.cols, t.size.rows) == (size.cols, size.rows) {
                continue;
            }
            t.selection.range = None;
            t.screen
                .lock()
                .unwrap()
                .resize(TermSize::new(size.cols as _, size.rows as _));
            let _ = t.idle.try_send(());
            let _ = t.master.resize(size);
            t.size = size;
        }
    }
    fn reap(&mut self) -> bool {
        for i in (0..self.tabs.len()).rev() {
            if self.tabs[i].status.get().is_some() && !self.tabs[i].activity.done {
                self.close(i);
            }
        }
        self.tabs.is_empty()
    }
    fn close(&mut self, index: usize) {
        if self
            .split
            .is_some_and(|pair| pair.contains(&self.tabs[index].id))
        {
            let pair = self.split.take().unwrap();
            let other = if pair[0] == self.tabs[index].id {
                pair[1]
            } else {
                pair[0]
            };
            if let Some(survivor) = self.tabs.iter().position(|t| t.id == other) {
                self.active = survivor;
            }
        }
        self.tabs.remove(index);
        if index < self.active || self.active == self.tabs.len() {
            self.active = self.active.saturating_sub(1);
        }
    }
    fn key(&mut self, key: &str, ctrl: bool, shift: bool) -> Result<bool> {
        if ctrl && shift && key.eq_ignore_ascii_case("t") {
            self.open()?;
            return Ok(false);
        }
        if ctrl && shift && key.eq_ignore_ascii_case("w") {
            self.close(self.active);
            return Ok(self.reap());
        }
        if ctrl && key == "tab" {
            self.active = (self.active + 1) % self.tabs.len();
            return Ok(false);
        }
        let t = &self.tabs[self.active];
        if shift {
            let scroll = match key {
                "pageup" => Some(Scroll::PageUp),
                "pagedown" => Some(Scroll::PageDown),
                "home" => Some(Scroll::Top),
                "end" => Some(Scroll::Bottom),
                _ => None,
            };
            if let Some(scroll) = scroll {
                t.screen.lock().unwrap().scroll_display(scroll);
                return Ok(false);
            }
        }
        let s = match key {
            "enter" => "\r",
            "backspace" => "\x7f",
            "tab" => "\t",
            "escape" => "\x1b",
            "space" => " ",
            "home" => "\x1b[H",
            "end" => "\x1b[F",
            "up" => "\x1b[A",
            "down" => "\x1b[B",
            "right" => "\x1b[C",
            "left" => "\x1b[D",
            k if ctrl && k.len() == 1 => {
                t.writer
                    .lock()
                    .unwrap()
                    .write_all(&[k.as_bytes()[0] & 31])?;
                return Ok(false);
            }
            k if k.chars().count() == 1 => k,
            _ => return Ok(false),
        };
        t.screen.lock().unwrap().scroll_display(Scroll::Bottom);
        t.writer.lock().unwrap().write_all(s.as_bytes())?;
        Ok(false)
    }
    fn lines(&self) -> Vec<String> {
        self.tabs[self.active].screen.lock().unwrap().lines()
    }
    fn header(&self, backend: &str) -> String {
        let mut s = format!(" LLAMP  /  {backend}     ");
        for i in 0..self.tabs.len() {
            s.push_str(&format!(
                "{}  bash {}    ",
                if i == self.active { "●" } else { "·" },
                i + 1
            ));
        }
        s
    }
}
fn main() -> Result<()> {
    match std::env::args().nth(1).as_deref() {
        Some("img") => inline::print_image(),
        Some("cpu") => cpu::run(false),
        Some("desktop") => {
            // Keep multi-MiB previews in independently releasable mappings.
            // glibc's dynamic threshold otherwise grows after the first page
            // and retains successive decoded bitmaps in worker thread arenas.
            #[cfg(all(target_os = "linux", target_env = "gnu"))]
            if std::env::var_os("MALLOC_MMAP_THRESHOLD_").is_none() {
                // SAFETY: integer-only allocator tuning, before worker threads.
                unsafe {
                    libc::mallopt(libc::M_MMAP_THRESHOLD, 256 * 1024);
                }
            }
            cpu::run(true)
        }
        #[cfg(feature = "gpui")]
        Some("gpui") => {
            gpu::run();
            Ok(())
        }
        _ => anyhow::bail!("usage: llamp-lab cpu | desktop | gpui"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alacritty_terminal::{
        Term,
        event::VoidListener,
        grid::Dimensions,
        index::{Column, Line},
        term::Config,
    };
    #[test]
    fn size_hint_before_the_first_pty() {
        let mut lab = Lab::empty(async_channel::bounded(1).0);
        lab.resize(500, 400);
        assert!(lab.pane(0).is_none());
        assert_eq!(lab.size.cols, 47);
    }
    #[test]
    fn interprets_split_utf8_and_control_sequences() {
        let mut term = Term::new(Config::default(), &TermSize::new(30, 5), VoidListener);
        let mut parser = Processor::<alacritty_terminal::vte::ansi::StdSyncHandler>::new();
        for b in "abc\r\x1b[2K\x1b[32màé\x1b[0m".as_bytes() {
            parser.advance(&mut term, &[*b]);
        }
        let row = &term.grid()[Line(0)];
        assert_eq!(
            (row[Column(0)].c, row[Column(1)].c, row[Column(2)].c),
            ('à', 'é', ' ')
        );
    }
    #[test]
    fn scrollback_survives_ten_thousand_lines() {
        let mut term = Term::new(Config::default(), &TermSize::new(127, 37), VoidListener);
        let mut parser = Processor::<alacritty_terminal::vte::ansi::StdSyncHandler>::new();
        for i in 1..=10000 {
            parser.advance(&mut term, format!("{i}\r\n").as_bytes());
        }
        assert_eq!(term.grid().history_size(), 10001 - 37);
        let row = &term.grid()[Line(35)];
        assert_eq!(
            (0..5).map(|i| row[Column(i)].c).collect::<String>(),
            "10000"
        );
    }
}
