//! Background work. A job runs on a pool thread and returns a closure that the interface
//! thread applies to the app, so results never need locks or message types.

use crossbeam_channel::{Receiver, Sender};
use threadpool::ThreadPool;

use super::App;

pub type Apply = Box<dyn FnOnce(&mut App) + Send>;

#[derive(Clone)]
pub struct Jobs {
    api: ThreadPool,
    images: ThreadPool,
    background: ThreadPool,
    tx: Sender<Apply>,
    ctx: egui::Context,
}

impl Jobs {
    pub fn new(ctx: egui::Context) -> (Self, Receiver<Apply>) {
        let (tx, rx) = crossbeam_channel::unbounded();
        let jobs = Self {
            api: ThreadPool::with_name("psst-api".into(), 4),
            images: ThreadPool::with_name("psst-images".into(), 3),
            background: ThreadPool::with_name("psst-background".into(), 1),
            tx,
            ctx,
        };
        (jobs, rx)
    }

    fn run_on(&self, pool: &ThreadPool, job: impl FnOnce() -> Apply + Send + 'static) {
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        pool.execute(move || {
            if tx.send(guarded(job)).is_ok() {
                ctx.request_repaint();
            }
        });
    }

    /// Web API calls and other quick work.
    pub fn spawn(&self, job: impl FnOnce() -> Apply + Send + 'static) {
        self.run_on(&self.api, job);
    }

    /// Image downloads and decoding, kept apart so they never hold up a page.
    pub fn spawn_image(&self, job: impl FnOnce() -> Apply + Send + 'static) {
        self.run_on(&self.images, job);
    }

    /// Long, low-priority work, one thing at a time (Dynamic Lyrics processing).
    pub fn spawn_background(&self, job: impl FnOnce() -> Apply + Send + 'static) {
        self.run_on(&self.background, job);
    }

    /// Work on a thread of its own, for what must not wait behind a pool, or hold one up:
    /// starting the player, deleting caches, measuring the disk.
    pub fn spawn_thread(&self, name: &str, job: impl FnOnce() -> Apply + Send + 'static) {
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let spawned = std::thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                if tx.send(guarded(job)).is_ok() {
                    ctx.request_repaint();
                }
            });
        if let Err(err) = spawned {
            log::error!("cannot start a thread for {name}: {err}");
        }
    }

    /// Something for the interface thread from anywhere.
    pub fn send(&self, apply: Apply) {
        if self.tx.send(apply).is_ok() {
            self.ctx.request_repaint();
        }
    }

    pub fn sender(&self) -> Sender<Apply> {
        self.tx.clone()
    }

    pub fn ctx(&self) -> &egui::Context {
        &self.ctx
    }
}

/// Runs a job, and if it panics, hands back a fix-up instead of nothing, so a page
/// waiting on it shows an error rather than loading forever.
fn guarded(job: impl FnOnce() -> Apply) -> Apply {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(job)) {
        Ok(apply) => apply,
        Err(panic) => {
            let what = panic
                .downcast_ref::<&str>()
                .map(|s| s.to_string())
                .or_else(|| panic.downcast_ref::<String>().cloned())
                .unwrap_or_default();
            log::error!("a background job panicked: {what}");
            Box::new(|app: &mut App| app.job_failed())
        }
    }
}
