//! Long-running task coordination state.
//!
//! Tracks the running flag and cancellation signal shared between the
//! application services (install/update use cases) and the cancel command.
//! Implements the domain [`CancelHandle`] port so services never see
//! tokio primitives directly.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use tokio::sync::Notify;

use crate::domain::ports::{BoxFuture, CancelHandle};

/// Tracks the state of long-running async tasks (e.g. toolchain install/update).
pub struct TaskState {
    pub running: Mutex<bool>,
    pub cancel_flag: Arc<AtomicBool>,
    pub cancel_notify: Arc<Notify>,
}

impl TaskState {
    pub fn new() -> Self {
        Self {
            running: Mutex::new(false),
            cancel_flag: Arc::new(AtomicBool::new(false)),
            cancel_notify: Arc::new(Notify::new()),
        }
    }
}

impl CancelHandle for TaskState {
    fn is_cancelled(&self) -> bool {
        self.cancel_flag.load(Ordering::SeqCst)
    }

    fn cancelled(&self) -> BoxFuture<'_, ()> {
        Box::pin(self.cancel_notify.notified())
    }
}
