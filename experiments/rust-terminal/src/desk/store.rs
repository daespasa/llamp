//! Atomic profile writes must not stall keyboard or PTY processing. One worker
//! writes revisions in order. A newer pending snapshot supersedes older ones.
use super::{Desk, jobs, workspace::Snapshot};
use anyhow::{Result, anyhow};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::{self, JoinHandle};

#[derive(Default)]
pub(super) struct Store(Option<Writer>);

struct Writer {
    pending: Arc<Mutex<Option<Snapshot>>>,
    wake: mpsc::SyncSender<()>,
    handle: JoinHandle<Result<()>>,
}

impl Writer {
    fn start(mut write: impl FnMut(Snapshot) -> Result<()> + Send + 'static) -> Result<Self> {
        let pending = Arc::new(Mutex::new(None));
        let next = Arc::clone(&pending);
        let (wake, rx) = mpsc::sync_channel(1);
        let handle = thread::Builder::new()
            .name("llamp-profile".into())
            .spawn(move || {
                let mut last = Ok(());
                while rx.recv().is_ok() {
                    let snapshot = next.lock().unwrap().take();
                    if let Some(snapshot) = snapshot {
                        last = write(snapshot);
                    }
                }
                last
            })?;
        Ok(Self {
            pending,
            wake,
            handle,
        })
    }

    fn submit(&self, snapshot: Snapshot) -> Result<()> {
        self.pending.lock().unwrap().replace(snapshot);
        match self.wake.try_send(()) {
            Ok(()) | Err(mpsc::TrySendError::Full(_)) => Ok(()),
            Err(mpsc::TrySendError::Disconnected(_)) => {
                Err(anyhow!("No se pudo guardar el perfil"))
            }
        }
    }

    fn finish(self) -> Result<()> {
        drop(self.wake);
        self.handle
            .join()
            .map_err(|_| anyhow!("No se pudo guardar el perfil"))?
    }
}

impl Store {
    fn submit(&mut self, snapshot: Snapshot, sender: &jobs::Sender) -> Result<()> {
        if self.0.is_none() {
            let sender = sender.clone();
            self.0 = Some(Writer::start(move |snapshot| {
                let result = snapshot.write();
                if let Err(e) = &result {
                    let msg = format!("No se pudo guardar el perfil · {e}");
                    sender.post(move |d, _| d.error(msg));
                }
                result
            })?);
        }
        self.0.as_ref().unwrap().submit(snapshot)
    }
}

impl Drop for Store {
    fn drop(&mut self) {
        if let Some(writer) = self.0.take()
            && let Err(error) = writer.finish()
        {
            eprintln!("Llamp: {error}");
        }
    }
}

impl Desk {
    pub(super) fn save_profile(&mut self) -> Result<()> {
        self.store
            .submit(self.workspace.snapshot()?, &self.jobs.sender)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desk::Workspace;
    #[test]
    fn slow_disk_keeps_only_the_last_pending_edit_and_joins_on_close() {
        let home = tempfile::tempdir().unwrap();
        let mut w = Workspace {
            location: home.path().join("workspace.json"),
            ..Default::default()
        };
        let (ready, started) = mpsc::channel();
        let (release, wait) = mpsc::channel();
        let (record, writes) = mpsc::channel();
        let mut first = true;
        let worker = Writer::start(move |snapshot| {
            if first {
                first = false;
                ready.send(()).unwrap();
                wait.recv_timeout(std::time::Duration::from_secs(3))
                    .unwrap();
            }
            snapshot.write()?;
            record.send(()).unwrap();
            Ok(())
        })
        .unwrap();
        worker.submit(w.snapshot().unwrap()).unwrap();
        started.recv().unwrap();
        for n in 1..=64 {
            w.user = format!("change {n}");
            worker.submit(w.snapshot().unwrap()).unwrap();
        }
        assert!(!w.location.exists());
        release.send(()).unwrap();
        worker.finish().unwrap();
        assert_eq!(writes.iter().count(), 2);
        let data: Workspace = serde_json::from_slice(&std::fs::read(w.location).unwrap()).unwrap();
        assert_eq!(data.user, "change 64");
    }
    #[test]
    fn writer_propagates_final_failure() {
        let worker = Writer::start(|_| Err(anyhow!("disk full"))).unwrap();
        worker
            .submit(Workspace::default().snapshot().unwrap())
            .unwrap();
        assert_eq!(worker.finish().unwrap_err().to_string(), "disk full");
    }
}
