//! PTY threads only set flags. Visibility, notification policy and the state
//! exposed in the sidebar belong to the desktop thread.
use super::*;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};
const OUTPUT: u8 = 1;
const BELL: u8 = 2;
const INSPECT: u8 = 4;
#[derive(Clone, Default)]
pub struct Signals(Arc<AtomicU8>);
impl Signals {
    pub fn output(&self) {
        self.0.fetch_or(OUTPUT, Ordering::Relaxed);
    }
    pub fn bell(&self) {
        self.0.fetch_or(BELL, Ordering::Relaxed);
    }
    pub fn inspect(&self) {
        self.0.fetch_or(INSPECT, Ordering::Release);
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Workload {
    #[default]
    Shell,
    Codex,
    Claude,
    Gemini,
    OpenCode,
    Agent,
    Ssh,
    Sftp,
    Git,
    Node,
    Cargo,
    Python,
    Build,
    Editor,
    Command,
}
impl Workload {
    pub fn from_executable(name: &str) -> Self {
        match name.rsplit('/').next().unwrap_or(name) {
            "codex" | "codex-work" | "codex-personal" => Self::Codex,
            "claude" => Self::Claude,
            "gemini" => Self::Gemini,
            "opencode" => Self::OpenCode,
            "aider" | "kiro" | "kiro-cli" | "cursor-agent" | "copilot" => Self::Agent,
            "ssh" => Self::Ssh,
            "sftp" => Self::Sftp,
            "git" | "gh" | "glab" => Self::Git,
            "node" | "npm" | "pnpm" | "yarn" | "bun" => Self::Node,
            "cargo" | "rustc" => Self::Cargo,
            "python" | "python3" | "uv" | "pytest" => Self::Python,
            "make" | "cmake" | "ninja" => Self::Build,
            "vi" | "vim" | "nvim" | "nano" | "emacs" => Self::Editor,
            _ => Self::Command,
        }
    }
    pub fn agent(self) -> bool {
        matches!(
            self,
            Self::Codex | Self::Claude | Self::Gemini | Self::OpenCode | Self::Agent
        )
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Shell => "Bash",
            Self::Codex => "Codex",
            Self::Claude => "Claude",
            Self::Gemini => "Gemini",
            Self::OpenCode => "OpenCode",
            Self::Agent => "Agente",
            Self::Ssh => "SSH",
            Self::Sftp => "SFTP",
            Self::Git => "Git",
            Self::Node => "Node.js",
            Self::Cargo => "Cargo",
            Self::Python => "Python",
            Self::Build => "Tarea",
            Self::Editor => "Editor",
            Self::Command => "Comando",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Open,
    Ready,
    Running,
    Thinking,
    Working,
    Attention,
    Done,
    Failed,
}
impl State {
    pub fn label(self) -> &'static str {
        match self {
            Self::Open => "Sesión abierta",
            Self::Ready => "Listo para escribir",
            Self::Running => "En ejecución",
            Self::Thinking => "Pensando",
            Self::Working => "Trabajando",
            Self::Attention => "Requiere atención",
            Self::Done => "Finalizada",
            Self::Failed => "Finalizada con error",
        }
    }
    fn active(self) -> bool {
        matches!(self, Self::Running | Self::Thinking | Self::Working)
    }
}

fn agent_state(workload: Workload, lines: &[String], cursor: usize) -> State {
    let codex = workload == Workload::Codex;
    let mut activity = State::Open;
    for (i, line) in lines.iter().enumerate() {
        let line = line.trim().to_ascii_lowercase();
        let plain = line.trim_start_matches(|c: char| !c.is_alphabetic());
        if i <= cursor
            && [
                "would you like to run",
                "would you like to make",
                "press enter to confirm",
                "do you want to proceed",
                "¿quieres permitir",
                "pulsa intro para confirmar",
            ]
            .iter()
            .any(|marker| plain.starts_with(marker))
        {
            return State::Attention;
        }
        let interrupt = ["esc to interrupt", "esc to stop", "ctrl+c to interrupt"];
        let progress = [
            "working",
            "thinking",
            "running",
            "planning",
            "searching",
            "reading",
        ];
        let status = interrupt.iter().any(|key| line.contains(key))
            && (progress.iter().any(|word| plain.starts_with(word))
                || line.starts_with(['✻', '✶', '✳', '✢', '✽']));
        if status && (plain.starts_with("thinking") || line.contains("(thinking")) {
            activity = State::Thinking;
        } else if status {
            activity = State::Working;
        } else if i == cursor
            && activity == State::Open
            && (codex && (line.starts_with('›') || plain.starts_with("ask codex to do anything"))
                || workload == Workload::Claude && line.starts_with('❯'))
        {
            activity = State::Ready;
        }
    }
    activity
}

pub struct Session {
    pub signals: Signals,
    pub changed: bool,
    pub notice: bool,
    pub done: bool,
    pub last: Instant,
    pub workload: Workload,
    pub state: State,
    inspected: Option<Instant>,
    emitted: bool,
    notified: Option<Instant>,
}
impl Default for Session {
    fn default() -> Self {
        Self {
            signals: Signals::default(),
            changed: false,
            notice: false,
            done: false,
            last: Instant::now(),
            workload: Workload::default(),
            state: State::default(),
            inspected: None,
            emitted: false,
            notified: None,
        }
    }
}
#[derive(Default, Copy, Clone, PartialEq, Eq, Debug)]
pub enum Filter {
    #[default]
    All,
    Waiting,
    Active,
}
impl Tab {
    pub fn matches_filter(&self, filter: Filter) -> bool {
        match filter {
            Filter::All => true,
            Filter::Waiting => matches!(self.activity.state, State::Ready | State::Attention),
            Filter::Active => self.active_now(),
        }
    }
    fn active_now(&self) -> bool {
        !self.activity.done && self.activity.state.active()
    }
    pub fn age(&self) -> String {
        match self.activity.last.elapsed().as_secs() {
            0..5 => "ahora".into(),
            5..60 => "< 1m".into(),
            n => format!("{}m", n / 60),
        }
    }
    pub fn state_label(&self) -> &'static str {
        self.activity.state.label()
    }
    pub fn session_title(&self) -> &str {
        let generated = self.title == "Terminal"
            || self
                .title
                .strip_prefix("Terminal ")
                .is_some_and(|number| number.parse::<usize>().is_ok());
        if self.local
            && generated
            && !matches!(self.activity.workload, Workload::Shell | Workload::Command)
        {
            self.activity.workload.label()
        } else {
            &self.title
        }
    }
    fn inspect_agent(&self, workload: Workload) -> State {
        let screen = self.screen.lock().unwrap();
        let history = screen.history_len();
        let cursor = history + screen.term.grid().cursor.point.line.0.max(0) as usize;
        let start = cursor.saturating_sub(8).max(history);
        agent_state(
            workload,
            &screen.text(start, cursor - start + 3),
            cursor - start,
        )
    }
    pub fn update_activity(&mut self, visible: bool, dirty: &mut bool) -> Option<&'static str> {
        let flags = self.activity.signals.0.swap(0, Ordering::AcqRel);
        self.activity.changed = flags & OUTPUT != 0;
        if self.activity.changed {
            *dirty |= self.activity.last.elapsed().as_secs() >= 5;
            self.activity.emitted = true;
            self.activity.last = Instant::now();
        }
        let exit = self.status.get().copied();
        if exit.is_some() {
            self.attachment.take();
        }
        if self.activity.done {
            return None;
        }
        let previous = (self.activity.workload, self.activity.state);
        let mut alert = flags & BELL != 0;
        if let Some(exit) = exit {
            // Keep output and failures visible, including after the process has exited.
            self.activity.done =
                self.retain || self.agent && (self.activity.emitted || exit != 0 || !visible);
            self.activity.state = if exit == 0 {
                State::Done
            } else {
                State::Failed
            };
        } else if self.activity.changed || flags & INSPECT != 0 {
            let (workload, base) = if let Some(shell) = &self.shell {
                shell.activity()
            } else {
                let job = self.activity.workload;
                let state = if matches!(job, Workload::Ssh | Workload::Sftp) {
                    State::Open
                } else {
                    State::Running
                };
                (job, state)
            };
            let new_workload = workload != previous.0 || base == State::Ready;
            self.activity.workload = workload;
            if workload.agent() && base != State::Ready {
                if new_workload
                    || flags & INSPECT != 0
                    || self
                        .activity
                        .inspected
                        .is_none_or(|t| t.elapsed() >= Duration::from_millis(180))
                {
                    self.activity.state = self.inspect_agent(workload);
                    self.activity.inspected = Some(Instant::now());
                }
            } else {
                self.activity.state = base;
                self.activity.inspected = None;
            }
            alert |= self.activity.state == State::Attention && previous.1 != State::Attention;
        }
        *dirty |= previous != (self.activity.workload, self.activity.state);
        let message = if self.agent && exit.is_some() {
            "El agente ha terminado."
        } else if self.activity.workload.agent()
            && alert
            && self
                .activity
                .notified
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(10))
        {
            "El agente solicita tu atención."
        } else {
            return None;
        };
        if visible {
            return None;
        }
        self.activity.notice = true;
        self.activity.notified = Some(Instant::now());
        *dirty = true;
        Some(message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_states_require_a_visible_signal() {
        let state = |lines: &[&str]| {
            let rows = lines
                .iter()
                .map(|line| line.to_string())
                .collect::<Vec<_>>();
            agent_state(Workload::Codex, &rows, rows.len() - 1)
        };
        assert_eq!(
            state(&["Writing a guide: Esc to interrupt stops the request."]),
            State::Open
        );
        assert_eq!(state(&["› Ask Codex to do anything"]), State::Ready);
        assert_eq!(
            state(&["• Working (24s · esc to interrupt)", "›"]),
            State::Working
        );
        assert_eq!(
            state(&["• Thinking (2s · esc to interrupt)", "›"]),
            State::Thinking
        );
        assert_eq!(
            state(&["Would you like to run the following command?", "› 1. Yes"]),
            State::Attention
        );
    }
}
