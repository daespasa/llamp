//! Track prompt boundaries inside the PTY reader. The grid can scroll out
//! between two UI frames, and even a single read can contain multiple commands.
use super::*;
use alacritty_terminal::term::TermMode;
use std::{collections::VecDeque, fs::File, os::fd::AsRawFd, path::PathBuf};
const MAX_OUTPUT: usize = 32768;
pub struct Block {
    pub command: String,
    pub status: u8,
    pub millis: u64,
    output: Vec<u8>,
}
impl Block {
    pub fn output(&self) -> String {
        if self.output.is_empty() {
            String::new()
        } else {
            String::from_utf8_lossy(&codec::unpack(&self.output)).into_owned()
        }
    }
}
enum Mark {
    Running,
    Ready(u64, u8, u64),
}
impl Mark {
    fn parse(value: &str) -> Option<Self> {
        if value == "running" {
            return Some(Self::Running);
        }
        let mut parts = value.split(':');
        let mut number = || {
            parts
                .next()
                .filter(|v| v.bytes().all(|b| b.is_ascii_digit()))
        };
        let seq = number()?.parse().ok()?;
        let status = number()?.parse().ok()?;
        let duration = number()?.parse().ok()?;
        parts
            .next()
            .is_none()
            .then_some(Self::Ready(seq, status, duration))
    }
}
#[derive(Default)]
struct State {
    pending: Option<Mark>,
    ready: bool,
    sequence: Option<u64>,
    start: Option<(String, usize)>,
    workload: Option<Workload>,
    blocks: VecDeque<Arc<Block>>,
    records: VecDeque<String>,
}
#[derive(Clone)]
pub struct Shell {
    key: Arc<str>,
    state: Arc<Mutex<State>>,
}
fn row(s: &Screen<Reply>) -> usize {
    s.history_len() + s.term.grid().cursor.point.line.0.max(0) as usize
}
fn command(text: &str) -> Option<String> {
    let s = text.split_once("❯ ")?.1;
    (!s.is_empty() && !s.starts_with(' ') && s.len() <= 16384 && !s.chars().any(char::is_control))
        .then(|| s.to_owned())
}
fn workload(input: &str) -> Workload {
    let Some((_, line)) = input.split_once("❯ ") else {
        return Workload::Command;
    };
    let mut words = shlex::Shlex::new(line);
    words
        .find(|word| {
            !matches!(word.as_str(), "command" | "exec" | "env")
                && !word.split_once('=').is_some_and(|(key, _)| {
                    !key.is_empty() && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                })
        })
        .map_or(Workload::Command, |name| Workload::from_executable(&name))
}
impl Shell {
    pub fn activity(&self) -> (Workload, crate::activity::State) {
        use crate::activity::State;
        let state = self.state.lock().unwrap();
        if let Some(job) = state.workload {
            (job, State::Running)
        } else if state.ready {
            (Workload::Shell, State::Ready)
        } else {
            (Workload::Shell, State::Open)
        }
    }
    pub fn configure(rc: &mut Option<File>, cmd: &mut CommandBuilder) -> Result<Self> {
        let mut rng = [0; 16];
        File::open("/dev/urandom")?.read_exact(&mut rng)?;
        let key = format!("llamp-{:032x}", u128::from_ne_bytes(rng));
        // A single anonymous file shared by the desktop. Each Bash opens its
        // own reader at offset zero. No shell code is read from the project.
        if rc.is_none() {
            let mut file = tempfile::tempfile()?;
            file.write_all(include_bytes!("shell.bash"))?;
            *rc = Some(file);
        }
        let fd = rc.as_ref().unwrap().as_raw_fd();
        cmd.arg("--rcfile");
        cmd.arg(format!("/proc/{}/fd/{fd}", std::process::id()));
        cmd.env("LLAMP_MARKER", &key);
        cmd.env("LLAMP_IMAGE_TOOL", std::env::current_exe()?);
        Ok(Self {
            key: key.into(),
            state: Default::default(),
        })
    }
    pub fn title(&self, value: &str) {
        if let Some(mark) = value
            .strip_prefix(self.key.as_ref())
            .and_then(|s| s.strip_prefix(':'))
            .and_then(Mark::parse)
        {
            self.state.lock().unwrap().pending = Some(mark);
        }
    }
    pub fn advance(&self, s: &mut Screen<Reply>, parser: &mut Processor, bytes: &[u8]) {
        if !bytes.contains(&7) {
            s.advance(parser, bytes);
            return;
        }
        for part in bytes.split_inclusive(|&b| b == 7) {
            s.advance(parser, part);
            if part.last() == Some(&7) {
                self.boundary(s);
            }
        }
    }
    fn boundary(&self, s: &Screen<Reply>) {
        let mut state = self.state.lock().unwrap();
        let Some(event) = state.pending.take() else {
            return;
        };
        let cursor = row(s);
        let absolute = s.discarded + cursor;
        match event {
            Mark::Running => {
                state.ready = false;
                // PS0 is emitted after Readline advances to a new line. Stop
                // at the first unwrapped row to avoid recording previous output.
                let mut start = cursor.saturating_sub(1);
                while start > 0 && cursor - start < 128 && s.visual(start - 1).wraps() {
                    start -= 1;
                }
                let input = s.text(start, cursor - start).concat();
                state.workload = Some(workload(&input));
                state.start = command(&input).map(|name| (name, absolute));
            }
            Mark::Ready(seq, status, millis) => {
                state.ready = true;
                state.workload = None;
                let last = state.sequence.replace(seq);
                if let Some((name, start)) = state.start.take()
                    && last.and_then(|s| s.checked_add(1)) == Some(seq)
                {
                    let end = cursor + usize::from(s.term.grid().cursor.point.column.0 > 0);
                    let begin = start
                        .saturating_sub(s.discarded)
                        .max(end.saturating_sub(300))
                        .min(end);
                    let mut text = s.text(begin, end - begin).join("\n");
                    if text.len() > MAX_OUTPUT {
                        text.drain(..text.ceil_char_boundary(text.len() - MAX_OUTPUT));
                    }
                    let output = if text.is_empty() {
                        vec![]
                    } else {
                        codec::pack(text.as_bytes())
                    };
                    state.records.push_back(name.clone());
                    if state.records.len() > 256 {
                        state.records.pop_front();
                    }
                    state.blocks.push_front(Arc::new(Block {
                        command: name,
                        status,
                        millis,
                        output,
                    }));
                    state.blocks.truncate(50);
                }
            }
        }
    }
    pub fn blocks(&self) -> Vec<Arc<Block>> {
        self.state.lock().unwrap().blocks.iter().cloned().collect()
    }
    pub fn drain(&self) -> VecDeque<String> {
        std::mem::take(&mut self.state.lock().unwrap().records)
    }
}
impl Tab {
    pub fn cwd(&self) -> Option<PathBuf> {
        self.pid
            .filter(|_| self.local && self.status.get().is_none())
            .and_then(|pid| std::fs::read_link(format!("/proc/{pid}/cwd")).ok())
            .or_else(|| self.path.clone())
    }
    pub fn foreground(&self) -> bool {
        self.status.get().is_none()
            && self
                .shell
                .as_ref()
                .is_some_and(|s| s.state.lock().unwrap().ready)
            && self
                .master
                .process_group_leader()
                .is_some_and(|p| Some(p as u32) == self.pid)
            && !self.mode().contains(TermMode::ALT_SCREEN)
    }
    pub fn prompt_line(&self) -> Option<String> {
        if !self.foreground() {
            return None;
        }
        let s = self.screen.lock().unwrap();
        let g = s.term.grid();
        if s.offset != 0 {
            return None;
        }
        let cursor = g.cursor.point;
        let line = &g[cursor.line][..];
        if cursor.column.0 >= line.len() || line[cursor.column.0..].iter().any(|c| c.c != ' ') {
            return None;
        }
        let mut value = String::new();
        for cell in &line[..cursor.column.0] {
            if cell
                .flags
                .contains(alacritty_terminal::term::cell::Flags::WIDE_CHAR_SPACER)
            {
                continue;
            }
            value.push(cell.c);
            if let Some(z) = cell.zerowidth() {
                value.extend(z);
            }
        }
        Some(value.split_once("❯ ")?.1.to_owned())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ignore_forged_boundaries_and_private_input() {
        let shell = Shell {
            key: "secret".into(),
            state: Default::default(),
        };
        shell.title("other:1:0:12");
        shell.title("secret:18446744073709551616:0:0");
        shell.title("secret:1:0:0:extra");
        assert!(shell.state.lock().unwrap().pending.is_none());
        assert_eq!(command("demo ❯  echo private"), None);
        assert_eq!(command("demo ❯ echo ✓").as_deref(), Some("echo ✓"));
    }

    #[test]
    fn activity_only_uses_the_executable() {
        assert_eq!(workload("demo ❯ /usr/bin/ssh workstation"), Workload::Ssh);
        assert_eq!(
            workload("demo ❯ VAR=example codex-work --model demo"),
            Workload::Codex
        );
        assert_eq!(workload("demo ❯ printf codex"), Workload::Command);
    }
}
