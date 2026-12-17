//! Post results onto the X11 thread through the existing PTY wake-up.
use super::*;
use std::sync::mpsc;
type Update = Box<dyn FnOnce(&mut Desk, &mut Lab) + Send>;
#[derive(Clone)]
pub struct Sender {
    tx: mpsc::Sender<Update>,
    wake: async_channel::Sender<()>,
}
impl Sender {
    pub fn post(&self, f: impl FnOnce(&mut Desk, &mut Lab) + Send + 'static) {
        if self.tx.send(Box::new(f)).is_ok() {
            let _ = self.wake.try_send(());
        }
    }
}
pub struct Jobs {
    pub sender: Sender,
    rx: mpsc::Receiver<Update>,
}
impl Jobs {
    pub fn new(lab: &Lab) -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            sender: Sender {
                tx,
                wake: lab.wake.clone(),
            },
            rx,
        }
    }
}
impl Desk {
    pub fn poll(&mut self, lab: &mut Lab) {
        while let Ok(update) = self.jobs.rx.try_recv() {
            update(self, lab);
        }
    }
}
