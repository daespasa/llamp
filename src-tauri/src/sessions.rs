//! PTY lifecycle for the Tauri desktop. ConPTY can keep its output pipe open
//! until the master is dropped. A waiter must be able to release that master
//! while another thread is still draining the last bytes of the program.
use crate::pty_queue;
use portable_pty::{native_pty_system, ChildKiller, CommandBuilder, MasterPty, PtySize};
use std::{
    collections::HashMap,
    io::{ErrorKind, Read},
    sync::{mpsc, Arc, Condvar, Mutex},
    thread,
    time::Duration,
};

struct Session {
    master: Arc<Mutex<Box<dyn MasterPty + Send>>>,
    writer: pty_queue::Writer,
    kill: Option<Box<dyn ChildKiller + Send + Sync>>,
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Some(mut kill) = self.kill.take() {
            let _ = kill.kill();
        }
    }
}

struct Slot {
    generation: u64,
    live: Option<Session>,
}
#[derive(Default)]
struct State {
    stopping: bool,
    serial: u64,
    active: usize,
    slots: HashMap<u32, Slot>,
}
#[derive(Default)]
struct Registry {
    state: Mutex<State>,
    closed: Condvar,
}
#[derive(Default, Clone)]
pub struct Sessions(Arc<Registry>);

// Reserve an ID before spawning. A close racing with startup invalidates the
// reservation. An old waiter cannot remove a new process reusing the same ID.
struct Ticket {
    registry: Sessions,
    id: u32,
    serial: u64,
}
impl Drop for Ticket {
    fn drop(&mut self) {
        let retired = self.registry.detach(self.id, Some(self.serial));
        drop(retired);
        let mut state = self.registry.0.state.lock().unwrap();
        state.active -= 1;
        if state.active == 0 {
            self.registry.0.closed.notify_all();
        }
    }
}
fn dimensions(rows: u16, cols: u16) -> PtySize {
    PtySize {
        rows: rows.clamp(2, 500),
        cols: cols.clamp(2, 1000),
        pixel_width: 0,
        pixel_height: 0,
    }
}
impl Sessions {
    fn reserve(&self, id: u32) -> Result<Ticket, String> {
        let mut state = self.0.state.lock().unwrap();
        if state.stopping || state.slots.contains_key(&id) {
            return Err("Sesión no disponible".into());
        }
        state.serial += 1;
        let serial = state.serial;
        state.slots.insert(
            id,
            Slot {
                generation: serial,
                live: None,
            },
        );
        state.active += 1;
        Ok(Ticket {
            registry: self.clone(),
            id,
            serial,
        })
    }
    fn detach(&self, id: u32, generation: Option<u64>) -> Option<Session> {
        let mut state = self.0.state.lock().unwrap();
        let slot = state.slots.get(&id)?;
        if generation.is_some_and(|serial| serial != slot.generation) {
            return None;
        }
        state.slots.remove(&id)?.live
    }

    pub fn start(
        &self,
        id: u32,
        cmd: CommandBuilder,
        rows: u16,
        cols: u16,
        mut output: impl FnMut(Vec<u8>) -> bool + Send + 'static,
    ) -> Result<(), String> {
        let ticket = self.reserve(id)?;
        let serial = ticket.serial;
        let pair = native_pty_system()
            .openpty(dimensions(rows, cols))
            .map_err(|e| e.to_string())?;
        let writer = pair.master.take_writer().map_err(|e| e.to_string())?;
        let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
        let mut child = pair.slave.spawn_command(cmd).map_err(|e| e.to_string())?;
        drop(pair.slave);
        let (input, drain) = pty_queue::channel();
        let session = Session {
            master: Arc::new(Mutex::new(pair.master)),
            writer: input,
            kill: Some(child.clone_killer()),
        };
        {
            let mut state = self.0.state.lock().unwrap();
            let Some(slot) = state.slots.get_mut(&id).filter(|s| s.generation == serial) else {
                drop(state);
                drop(reader);
                drop(writer);
                drop(session);
                let _ = child.wait();
                return Err("Sesión cancelada".into());
            };
            slot.live = Some(session);
        }
        #[cfg(windows)]
        let mut startup = crate::conpty::Startup::attach(writer, drain);
        #[cfg(not(windows))]
        thread::spawn(move || drain.run(writer, || {}));

        let (complete, wait_for_exit) = mpsc::channel();
        let owner = self.clone();
        thread::spawn(move || {
            let mut buffer = [0; 16384];
            let connected = loop {
                match reader.read(&mut buffer) {
                    Ok(0) => break true,
                    Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                    Err(_) => break true,
                    Ok(n) => {
                        #[cfg(windows)]
                        let frame = startup.packet(&buffer[..n]);
                        #[cfg(not(windows))]
                        let frame = buffer[..n].to_vec();
                        if !frame.is_empty() && !output(frame) {
                            break false;
                        }
                    }
                }
            };
            drop(reader);
            #[cfg(test)]
            eprintln!("PTY {id} output drained, receiver={connected}");
            #[cfg(windows)]
            let connected = {
                let pending = startup.finish();
                connected && (pending.is_empty() || output(pending))
            };
            if !connected {
                drop(owner.detach(id, Some(serial)));
                return;
            }
            // One final empty packet, in order, even for short-lived programs.
            let _ = wait_for_exit.recv();
            output(Vec::new());
        });
        thread::spawn(move || {
            let exited = child.wait().is_ok();
            #[cfg(test)]
            eprintln!("PTY {id} child reaped={exited}");
            if let Some(mut finished) = ticket.registry.detach(id, Some(serial)) {
                if exited {
                    // A reaped Unix PID may already belong to another process.
                    finished.kill = None;
                }
                // Close the master outside the global lock, with the reader alive.
                drop(finished);
            }
            drop(ticket);
            #[cfg(test)]
            eprintln!("PTY {id} handles closed");
            let _ = complete.send(());
        });
        Ok(())
    }

    pub fn io(
        &self,
        id: u32,
        data: Option<String>,
        size: Option<(u16, u16)>,
    ) -> Result<(), String> {
        if data.is_none() && size.is_none() {
            drop(self.detach(id, None));
            return Ok(());
        }
        let state = self.0.state.lock().unwrap();
        let Some(session) = state.slots.get(&id).and_then(|s| s.live.as_ref()) else {
            return Ok(());
        };
        if let Some(s) = data {
            // Moving a paste onto the queue preserves ordering without waiting
            // for a program that isn't reading stdin.
            session.writer.paste(s.into_bytes());
            if session.writer.overflow() {
                return Err("Entrada demasiado grande o terminal ocupada".into());
            }
        } else if let Some((r, c)) = size {
            let master = session.master.clone();
            drop(state);
            master
                .lock()
                .unwrap()
                .resize(dimensions(r, c))
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn shutdown(&self) {
        let slots = {
            let mut state = self.0.state.lock().unwrap();
            state.stopping = true;
            std::mem::take(&mut state.slots)
        };
        drop(slots);
        let state = self.0.state.lock().unwrap();
        // Wait only on application shutdown. The process waiters don't need
        // the UI event loop or a WebView callback to signal completion.
        let _wait = self
            .0
            .closed
            .wait_timeout_while(state, Duration::from_secs(2), |s| s.active != 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, io::Write};
    #[test]
    fn child_fixture() {
        match env::var("LLAMP_TEST_PTY_CHILD").as_deref() {
            Ok("print") => {
                let mut out = std::io::stdout().lock();
                for i in 0..3000 {
                    writeln!(out, "{i} The test output must be drained before closure.").unwrap();
                }
                writeln!(out, "LLAMP_PTY_FINAL_42").unwrap();
                out.flush().unwrap();
            }
            Ok("idle") => thread::sleep(Duration::from_secs(25)),
            _ => {}
        }
    }
    fn start(store: &Sessions, id: u32, mode: &str) -> mpsc::Receiver<Vec<u8>> {
        let mut cmd = CommandBuilder::new(env::current_exe().unwrap());
        cmd.env("LLAMP_TEST_PTY_CHILD", mode);
        cmd.args([
            "--exact",
            "sessions::tests::child_fixture",
            "--nocapture",
            "--test-threads=1",
        ]);
        let (tx, rx) = mpsc::channel();
        store
            .start(id, cmd, 25, 100, move |chunk| tx.send(chunk).is_ok())
            .unwrap();
        rx
    }
    fn drain(rx: mpsc::Receiver<Vec<u8>>) -> String {
        let mut out = Vec::new();
        loop {
            let chunk = rx
                .recv_timeout(Duration::from_secs(12))
                .unwrap_or_else(|e| panic!("PTY did not close ({e:?}) after {} bytes", out.len()));
            if chunk.is_empty() {
                break;
            }
            out.extend_from_slice(&chunk);
        }
        assert!(rx.recv_timeout(Duration::from_secs(1)).is_err());
        String::from_utf8_lossy(&out).into_owned()
    }
    #[test]
    fn drains_final_output_then_releases_session() {
        let store = Sessions::default();
        for _ in 0..2 {
            assert!(drain(start(&store, 7, "print")).contains("LLAMP_PTY_FINAL_42"));
            assert!(store.0.state.lock().unwrap().slots.is_empty());
        }
        store.shutdown();
    }
    #[test]
    fn stalled_input_cannot_prevent_another_session_or_shutdown() {
        let store = Sessions::default();
        let blocked = start(&store, 8, "idle");
        let (tx, rx) = mpsc::channel();
        let writer = store.clone();
        thread::spawn(move || {
            writer.io(8, Some("x".repeat(512 * 1024)), None).unwrap();
            tx.send(()).unwrap();
        });
        rx.recv_timeout(Duration::from_secs(2))
            .expect("Blocked writer");
        assert!(drain(start(&store, 9, "print")).contains("LLAMP_PTY_FINAL_42"));
        store.shutdown();
        drain(blocked);
        assert!(store.0.state.lock().unwrap().slots.is_empty());
        assert!(store.reserve(9).is_err());
    }
    #[test]
    fn cancellation_cannot_remove_a_replacement() {
        let store = Sessions::default();
        let first = store.reserve(2).unwrap();
        assert!(store.reserve(2).is_err());
        store.io(2, None, None).unwrap();
        let other = store.reserve(2).unwrap();
        drop(first);
        assert_eq!(
            store.0.state.lock().unwrap().slots[&2].generation,
            other.serial
        );
    }
}
