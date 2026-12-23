//! Background work on a plain thread. Task C implements the bodies.
//! Public names and signatures are fixed.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};

use crate::Result;

pub enum JobUpdate<T> {
    Progress { done: usize, total: usize },
    Finished(Result<T>),
}

/// Held by the screen that started the job.
pub struct JobHandle<T> {
    updates: Receiver<JobUpdate<T>>,
    cancel: Arc<AtomicBool>,
}

impl<T> JobHandle<T> {
    /// Returns at once. Call every frame until `Finished` arrives.
    pub fn try_next(&self) -> Option<JobUpdate<T>> {
        self.updates.try_recv().ok()
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

/// Given to the running job.
pub struct JobContext {
    report: Box<dyn Fn(usize, usize) + Send>,
    cancel: Arc<AtomicBool>,
}

impl JobContext {
    pub fn progress(&self, done: usize, total: usize) {
        (self.report)(done, total);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

/// Runs `work` in the background. `wake` is called after every update so the
/// UI can repaint; this crate must not depend on the UI library.
pub fn spawn<T, W, K>(work: W, wake: K) -> JobHandle<T>
where
    T: Send + 'static,
    W: FnOnce(&JobContext) -> Result<T> + Send + 'static,
    K: Fn() + Send + Sync + 'static,
{
    // TODO(task C): run on a new thread. This placeholder blocks the caller.
    let (tx, rx): (Sender<JobUpdate<T>>, _) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let context = JobContext {
        report: Box::new(|_, _| {}),
        cancel: cancel.clone(),
    };
    let _ = tx.send(JobUpdate::Finished(work(&context)));
    wake();
    JobHandle {
        updates: rx,
        cancel,
    }
}
