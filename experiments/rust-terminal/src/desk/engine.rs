//! Serialized history writes, manifest discovery and fuzzy command queries.
//! The connection is created on demand and never touched by the X11 thread.
use super::*;
use rusqlite::Connection as Database;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::mpsc::{self, SyncSender};
use std::time::{Duration, Instant};
type Task = Box<dyn FnOnce(&mut Context, &jobs::Sender) -> Result<()> + Send>;
pub struct Context {
    pub(super) db: Database,
    discovery: Option<(PathBuf, Instant, Vec<String>)>,
}
impl Context {
    fn connect() -> Result<Self> {
        let db = Database::open(workspace::history_path()?)?;
        termy_quota::init(&db)?;
        db.execute_batch("PRAGMA cache_size=-128; PRAGMA temp_store=MEMORY;")?;
        Ok(Self {
            db,
            discovery: None,
        })
    }
    pub fn query(&self, args: Value) -> Result<Value> {
        Ok(termy_quota::handle(&self.db, &args)?)
    }
    pub fn discover(&mut self, cwd: PathBuf, force: bool) -> &[String] {
        if force
            || self.discovery.as_ref().is_none_or(|(dir, time, _)| {
                *dir != cwd || time.elapsed() > Duration::from_secs(12)
            })
        {
            let names = termy_quota::discover(&cwd);
            self.discovery = Some((cwd, Instant::now(), names));
        }
        &self.discovery.as_ref().unwrap().2
    }
}
#[derive(Default)]
pub struct Engine {
    tx: Option<SyncSender<Task>>,
    handle: Option<std::thread::JoinHandle<()>>,
}
impl Engine {
    fn start(&mut self, sender: jobs::Sender) {
        let (tx, rx) = mpsc::sync_channel::<Task>(64);
        self.tx = Some(tx);
        self.handle = Some(thread::spawn(move || {
            let mut context = None;
            let mut warned = false;
            while let Ok(job) = rx.recv() {
                let result = (|| -> Result<()> {
                    if context.is_none() {
                        context = Some(Context::connect()?);
                    }
                    job(context.as_mut().unwrap(), &sender)
                })();
                if let Err(error) = result {
                    if !warned {
                        sender.post(move |d, _| d.error(format!("Historial local · {error}")));
                    }
                    warned = true;
                } else {
                    warned = false;
                }
            }
        }));
    }
}
impl Drop for Engine {
    fn drop(&mut self) {
        self.tx.take();
        if let Some(worker) = self.handle.take() {
            let _ = worker.join();
        }
    }
}
impl Desk {
    pub fn task(
        &mut self,
        query: impl FnOnce(&mut Context, &jobs::Sender) -> Result<()> + Send + 'static,
    ) {
        if self.engine.tx.is_none() {
            self.engine.start(self.jobs.sender.clone());
        }
        if self
            .engine
            .tx
            .as_ref()
            .unwrap()
            .try_send(Box::new(query))
            .is_err()
        {
            self.error("El historial está ocupado. Vuelve a intentarlo.");
        }
    }
    pub fn record(&mut self, lab: &Lab) {
        for t in &lab.tabs {
            let Some(shell) = &t.shell else { continue };
            let batch = shell.drain();
            if batch.is_empty() {
                continue;
            }
            let Some(project) = self
                .workspace
                .projects
                .get(t.project)
                .map(|p| p.path.clone())
            else {
                continue;
            };
            self.task(move |ctx, _| {
                let tx = ctx.db.transaction()?;
                for cmd in batch {
                    termy_quota::handle(&tx, &json!({"op":"record","project":project,"q":cmd}))?;
                }
                tx.commit()?;
                Ok(())
            });
        }
    }
}
