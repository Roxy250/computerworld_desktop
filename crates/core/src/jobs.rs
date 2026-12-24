//! Background work on a plain thread. Task C implements the bodies.
//! Public names and signatures are fixed.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};

use crate::{AppError, Result};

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
    let (tx, rx): (Sender<JobUpdate<T>>, _) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let wake = Arc::new(wake);

    let progress_tx = tx.clone();
    let progress_wake = Arc::clone(&wake);
    let context = JobContext {
        report: Box::new(move |done, total| {
            let _ = progress_tx.send(JobUpdate::Progress { done, total });
            progress_wake.as_ref()();
        }),
        cancel: Arc::clone(&cancel),
    };

    let finished_tx = tx.clone();
    let finished_wake = Arc::clone(&wake);

    let spawn_result = std::thread::Builder::new().spawn(move || {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&context)));
        let finished = match result {
            Ok(result) => result,
            Err(_) => Err(AppError::InvalidInput(
                "The background job failed unexpectedly.".to_string(),
            )),
        };

        let _ = finished_tx.send(JobUpdate::Finished(finished));
        finished_wake.as_ref()();
    });

    if let Err(error) = spawn_result {
        let _ = tx.send(JobUpdate::Finished(Err(AppError::Io(error))));
        wake.as_ref()();
    }

    JobHandle {
        updates: rx,
        cancel,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const WAIT: Duration = Duration::from_secs(5);

    fn next<T>(handle: &JobHandle<T>) -> JobUpdate<T> {
        handle.updates.recv_timeout(WAIT).expect("no update")
    }

    #[test]
    fn returns_at_once_then_reports_progress_and_one_result() {
        let (go, wait) = mpsc::channel::<()>();
        let (woke, wakes) = mpsc::channel::<()>();
        let handle = spawn(
            move |job| {
                wait.recv_timeout(WAIT).expect("spawn blocked");
                job.progress(1, 2);
                Ok(7)
            },
            move || {
                let _ = woke.send(());
            },
        );
        assert!(handle.try_next().is_none());
        go.send(()).unwrap();
        assert!(matches!(
            next(&handle),
            JobUpdate::Progress { done: 1, total: 2 }
        ));
        assert!(matches!(next(&handle), JobUpdate::Finished(Ok(7))));
        assert!(handle.updates.recv_timeout(WAIT).is_err());
        assert_eq!(wakes.try_iter().count(), 2);
    }

    #[test]
    fn cancel_is_seen_by_the_job() {
        let (go, wait) = mpsc::channel::<()>();
        let handle = spawn(
            move |job| {
                wait.recv_timeout(WAIT).expect("no signal");
                Ok(job.is_cancelled())
            },
            || {},
        );
        handle.cancel();
        go.send(()).unwrap();
        assert!(matches!(next(&handle), JobUpdate::Finished(Ok(true))));
    }

    #[test]
    fn a_panic_becomes_an_error() {
        let handle = spawn(|_| -> Result<()> { panic!("test panic") }, || {});
        assert!(matches!(
            next(&handle),
            JobUpdate::Finished(Err(AppError::InvalidInput(_)))
        ));
    }

    #[test]
    fn dropping_the_handle_does_not_stop_the_job() {
        let (go, wait) = mpsc::channel::<()>();
        let (done, finished) = mpsc::channel::<()>();
        let handle = spawn(
            move |job| {
                wait.recv_timeout(WAIT).expect("no signal");
                job.progress(1, 1);
                done.send(()).expect("test ended");
                Ok(())
            },
            || {},
        );
        drop(handle);
        go.send(()).unwrap();
        finished.recv_timeout(WAIT).unwrap();
    }
}
