//! The thread `LanceDB`'s asynchronous API runs on.
//!
//! The `Vectors` trait is synchronous and its callers may be inside a Tokio
//! runtime, where waiting on a future directly is not allowed. One background
//! thread owns a single-threaded runtime and every connection; a caller sends
//! it a job and waits for the answer.

use std::collections::HashMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError, mpsc};
use std::thread;

use lancedb::Connection;
use tokio::runtime::{Builder, Handle, Runtime, RuntimeFlavor};

use crate::error::{AppError, Result};

type Job = Box<dyn FnOnce(&mut State) + Send>;

/// What the thread owns.
pub(super) struct State {
    runtime: Runtime,
    connections: HashMap<PathBuf, Connection>,
}

impl State {
    /// Wait for a future on the `LanceDB` runtime.
    pub(super) fn block_on<F: Future>(&self, future: F) -> F::Output {
        self.runtime.block_on(future)
    }

    /// The connection to a snapshot directory, opened once per directory.
    ///
    /// # Errors
    ///
    /// Returns an error when the path is not usable or the directory cannot
    /// be opened.
    pub(super) fn connection(&mut self, path: &Path) -> Result<Connection> {
        let key = key(path);
        if let Some(connection) = self.connections.get(&key) {
            return Ok(connection.clone());
        }
        let uri = path
            .to_str()
            .ok_or_else(|| AppError::internal("vectors_path", "the snapshot path is not UTF-8"))?;
        let connection = self
            .block_on(async { lancedb::connect(uri).execute().await })
            .map_err(|error| AppError::internal("vectors_open", error.to_string()))?;
        self.connections.insert(key, connection.clone());
        Ok(connection)
    }

    /// Drop the connection to a directory that is about to be deleted.
    pub(super) fn forget(&mut self, path: &Path) {
        self.connections.remove(&key(path));
    }
}

/// The name two handles of the same directory agree on, whatever path they
/// were given: the real parent directory plus the directory name.
fn key(path: &Path) -> PathBuf {
    let name = path.file_name().unwrap_or_default();
    path.parent()
        .and_then(|parent| std::fs::canonicalize(parent).ok())
        .map_or_else(|| path.to_path_buf(), |parent| parent.join(name))
}

static SENDER: OnceLock<Mutex<mpsc::Sender<Job>>> = OnceLock::new();

fn sender() -> &'static Mutex<mpsc::Sender<Job>> {
    SENDER.get_or_init(|| {
        let (sender, jobs) = mpsc::channel::<Job>();
        thread::Builder::new()
            .name("lancedb".to_owned())
            .spawn(move || {
                let runtime = Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .expect("a single-threaded runtime");
                let mut state = State {
                    runtime,
                    connections: HashMap::new(),
                };
                for job in jobs {
                    job(&mut state);
                }
            })
            .expect("the LanceDB thread");
        Mutex::new(sender)
    })
}

/// Whether anything has asked for the `LanceDB` thread yet.
pub(super) fn started() -> bool {
    SENDER.get().is_some()
}

/// Run `job` on the `LanceDB` thread and wait for its answer.
///
/// # Errors
///
/// Returns an error when the thread is gone or when the job fails.
pub(super) fn call<T: Send + 'static>(
    job: impl FnOnce(&mut State) -> Result<T> + Send + 'static,
) -> Result<T> {
    let (reply, answer) = mpsc::channel();
    let job: Job = Box::new(move |state| {
        let _ = reply.send(job(state));
    });
    sender()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .send(job)
        .map_err(|_| gone())?;
    let wait = || answer.recv().map_err(|_| gone());
    // Inside a multi-threaded runtime, waiting in place lets the runtime keep
    // serving other tasks; anywhere else the thread simply blocks.
    let in_runtime = Handle::try_current()
        .is_ok_and(|handle| handle.runtime_flavor() == RuntimeFlavor::MultiThread);
    if in_runtime {
        tokio::task::block_in_place(wait)
    } else {
        wait()
    }?
}

fn gone() -> AppError {
    AppError::internal("vectors_worker", "the LanceDB thread is gone")
}
