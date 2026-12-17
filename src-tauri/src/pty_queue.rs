//! Batch writes away from the screen lock and the X11 thread. The same worker
//! handles deferred history trimming, with no extra thread per terminal.
use std::{
    io::Write,
    sync::{
        Arc, Mutex,
        mpsc::{self, RecvTimeoutError},
    },
    time::Duration,
};

const LIMIT: usize = 16 * 1024 * 1024 + 64 * 1024;
#[derive(Default)]
struct Pending {
    bytes: Vec<u8>,
    inflight: usize,
    trim: bool,
    overflow: bool,
}
#[derive(Clone)]
pub struct Writer {
    state: Arc<Mutex<Pending>>,
    notify: mpsc::SyncSender<()>,
}
pub struct Drain {
    state: Arc<Mutex<Pending>>,
    rx: mpsc::Receiver<()>,
}
pub fn channel() -> (Writer, Drain) {
    let state = Arc::new(Mutex::new(Pending::default()));
    let (notify, rx) = mpsc::sync_channel(1);
    (
        Writer {
            state: state.clone(),
            notify,
        },
        Drain { state, rx },
    )
}
impl Writer {
    pub fn send(&self, bytes: &[u8]) {
        self.enqueue(std::borrow::Cow::Borrowed(bytes));
    }
    pub fn paste(&self, bytes: Vec<u8>) {
        self.enqueue(std::borrow::Cow::Owned(bytes));
    }
    fn enqueue(&self, bytes: std::borrow::Cow<'_, [u8]>) {
        if bytes.is_empty() {
            return;
        }
        let mut p = self.state.lock().unwrap();
        if bytes.len() > LIMIT.saturating_sub(p.bytes.len() + p.inflight) {
            p.overflow = true;
            return;
        }
        // Keep a paste atomic with respect to keyboard and terminal replies.
        if p.bytes.is_empty() && matches!(bytes, std::borrow::Cow::Owned(_)) {
            p.bytes = bytes.into_owned();
        } else {
            p.bytes.extend_from_slice(&bytes);
        }
        drop(p);
        let _ = self.notify.try_send(());
    }
    pub fn overflow(&self) -> bool {
        std::mem::take(&mut self.state.lock().unwrap().overflow)
    }
    pub fn trim_later(&self) {
        self.state.lock().unwrap().trim = true;
        let _ = self.notify.try_send(());
    }
}
impl Drain {
    pub fn run(self, mut destination: impl Write, on_idle: impl Fn()) {
        let mut trim = false;
        let mut buffer = Vec::new();
        loop {
            if trim {
                match self.rx.recv_timeout(Duration::from_millis(350)) {
                    Err(RecvTimeoutError::Disconnected) => break,
                    Err(RecvTimeoutError::Timeout) => {
                        on_idle();
                        trim = false;
                        continue;
                    }
                    Ok(()) => (),
                }
            } else if self.rx.recv().is_err() {
                break;
            }
            {
                let mut p = self.state.lock().unwrap();
                trim |= std::mem::take(&mut p.trim);
                if p.bytes.is_empty() {
                    continue;
                }
                std::mem::swap(&mut p.bytes, &mut buffer);
                p.inflight = buffer.len();
            }
            // Never hold the queue or screen mutex across a blocking syscall.
            let result = destination.write_all(&buffer);
            self.state.lock().unwrap().inflight = 0;
            if result.is_err() {
                break;
            }
            if buffer.capacity() > 8192 {
                buffer = Vec::new();
            } else {
                buffer.clear();
            }
        }
        if trim {
            on_idle();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_and_ordered_without_partial_paste() {
        let (w, rx) = channel();
        w.send(b"a");
        w.paste(b"big".to_vec());
        w.send(b"z");
        w.paste(vec![0; LIMIT]);
        assert!(w.overflow());
        assert!(!w.overflow());
        drop(w);
        let mut output = Vec::new();
        rx.run(&mut output, || {});
        assert_eq!(output, b"abigz");
    }
}
