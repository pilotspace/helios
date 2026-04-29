//! T9 — Inbound whitelist routing and task queue.
//!
//! Inbound Telegram messages pass through two gates:
//!
//! 1. **Whitelist check** — `is_allowed(sender_id, allowed)` returns `true`
//!    only when `sender_id` matches the configured `allowed_user_id` (or when
//!    no whitelist is configured).
//!
//! 2. **Enqueue** — passing messages are converted to [`QueuedTask`] entries
//!    held in an `Arc<InboundQueue>` that the schedule loop drains.
//!
//! # Design
//!
//! The queue is a bounded `tokio::sync::mpsc` channel.  The Telegram worker
//! produces entries; the schedule loop (or a dedicated task runner) consumes
//! them.  A bounded channel applies natural back-pressure: if the consumer
//! falls behind, `try_enqueue` returns `Err(QueueFull)` and the worker drops
//! the message (logging a warning) rather than buffering unboundedly.
//!
//! Capacity is set to 128 by default, configurable via [`InboundQueue::with_capacity`].

use std::sync::Arc;
use tokio::sync::mpsc;
use uuid::Uuid;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// Errors from the inbound queue.
#[derive(Debug, thiserror::Error)]
pub enum QueueError {
    /// The queue is at capacity.
    #[error("inbound task queue is full")]
    QueueFull,
    /// The receiver end was dropped.
    #[error("inbound queue receiver closed")]
    ReceiverClosed,
}

/// Result type for queue operations.
pub type QueueResult<T> = Result<T, QueueError>;

// ---------------------------------------------------------------------------
// QueuedTask
// ---------------------------------------------------------------------------

/// A task that arrived via Telegram and is waiting to be executed.
#[derive(Debug, Clone)]
pub struct QueuedTask {
    /// Globally unique task ID (UUID v7, sortable by arrival time).
    pub task_id: String,
    /// Prompt / command text extracted from the Telegram message.
    pub prompt: String,
    /// Telegram chat ID to reply to when the task completes.
    pub reply_chat_id: i64,
    /// Telegram user ID of the sender.
    pub sender_id: i64,
}

// ---------------------------------------------------------------------------
// Whitelist predicate
// ---------------------------------------------------------------------------

/// Returns `true` if `sender_id` is allowed to enqueue tasks.
///
/// When `allowed_user_id` is `None` (no whitelist configured), all senders
/// are permitted.  When it is `Some(id)`, only that exact `id` passes.
///
/// Non-whitelisted messages are dropped silently by the caller.
#[must_use]
pub fn is_allowed(sender_id: i64, allowed_user_id: Option<i64>) -> bool {
    match allowed_user_id {
        None => true,
        Some(id) => sender_id == id,
    }
}

// ---------------------------------------------------------------------------
// InboundQueue
// ---------------------------------------------------------------------------

/// Default capacity for the inbound task queue.
const DEFAULT_CAPACITY: usize = 128;

/// Bounded channel wrapper that decouples the Telegram worker (producer) from
/// the task runner (consumer).
pub struct InboundQueue {
    tx: mpsc::Sender<QueuedTask>,
    rx: tokio::sync::Mutex<mpsc::Receiver<QueuedTask>>,
}

impl std::fmt::Debug for InboundQueue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InboundQueue").finish_non_exhaustive()
    }
}

impl InboundQueue {
    /// Create a new `InboundQueue` with the default capacity (128).
    #[must_use]
    pub fn new() -> Arc<Self> {
        Self::with_capacity(DEFAULT_CAPACITY)
    }

    /// Create a new `InboundQueue` with a specific capacity.
    #[must_use]
    pub fn with_capacity(capacity: usize) -> Arc<Self> {
        let (tx, rx) = mpsc::channel(capacity);
        Arc::new(Self {
            tx,
            rx: tokio::sync::Mutex::new(rx),
        })
    }

    /// Try to enqueue a task without blocking.
    ///
    /// Returns `Err(QueueError::QueueFull)` if the channel is at capacity.
    /// Returns `Err(QueueError::ReceiverClosed)` if the consumer was dropped.
    ///
    /// # Errors
    ///
    /// See above.
    pub fn try_enqueue(&self, task: QueuedTask) -> QueueResult<()> {
        self.tx.try_send(task).map_err(|e| match e {
            mpsc::error::TrySendError::Full(_) => QueueError::QueueFull,
            mpsc::error::TrySendError::Closed(_) => QueueError::ReceiverClosed,
        })
    }

    /// Receive the next queued task, waiting until one is available.
    ///
    /// Returns `None` if all senders have been dropped.
    pub async fn recv(&self) -> Option<QueuedTask> {
        self.rx.lock().await.recv().await
    }

    /// Returns the current number of pending tasks.
    pub fn len(&self) -> usize {
        self.tx.max_capacity() - self.tx.capacity()
    }

    /// Returns `true` if the queue contains no pending tasks.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl Default for InboundQueue {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel(DEFAULT_CAPACITY);
        Self {
            tx,
            rx: tokio::sync::Mutex::new(rx),
        }
    }
}

// ---------------------------------------------------------------------------
// Helper: build a QueuedTask from inbound fields
// ---------------------------------------------------------------------------

/// Build a [`QueuedTask`] from a validated inbound Telegram message.
///
/// Generates a UUID v7 task ID. Callers must have already applied the
/// whitelist check with [`is_allowed`].
#[must_use]
pub fn make_task(prompt: &str, reply_chat_id: i64, sender_id: i64) -> QueuedTask {
    QueuedTask {
        task_id: Uuid::new_v7(uuid::Timestamp::now(uuid::NoContext)).to_string(),
        prompt: prompt.to_string(),
        reply_chat_id,
        sender_id,
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    // ------------------------------------------------------------------ whitelist

    /// No whitelist configured → all senders allowed.
    #[test]
    fn test_is_allowed_no_whitelist() {
        assert!(is_allowed(12345, None));
        assert!(is_allowed(99999, None));
    }

    /// Configured whitelist → only matching sender allowed.
    #[test]
    fn test_is_allowed_whitelist_match() {
        assert!(is_allowed(111, Some(111)));
    }

    /// Non-whitelisted sender is denied.
    #[test]
    fn test_is_allowed_whitelist_denied() {
        assert!(!is_allowed(999, Some(111)));
        assert!(!is_allowed(0, Some(111)));
    }

    // ------------------------------------------------------------------ queue

    /// Enqueued task can be received.
    #[tokio::test]
    async fn test_enqueue_and_recv() {
        let q = InboundQueue::new();
        let task = make_task("run tests", 42, 111);
        let task_id = task.task_id.clone();

        q.try_enqueue(task).expect("enqueue should succeed");
        let received = q.recv().await.expect("should receive task");
        assert_eq!(received.task_id, task_id);
        assert_eq!(received.prompt, "run tests");
        assert_eq!(received.reply_chat_id, 42);
        assert_eq!(received.sender_id, 111);
    }

    /// Queue reports correct length after enqueues.
    #[tokio::test]
    async fn test_queue_len() {
        let q = InboundQueue::with_capacity(8);
        assert!(q.is_empty());

        q.try_enqueue(make_task("a", 1, 1)).unwrap();
        q.try_enqueue(make_task("b", 1, 1)).unwrap();
        assert_eq!(q.len(), 2);

        q.recv().await;
        assert_eq!(q.len(), 1);
    }

    /// Enqueuing beyond capacity returns `QueueFull`.
    #[tokio::test]
    async fn test_queue_full_returns_error() {
        let q = InboundQueue::with_capacity(2);
        q.try_enqueue(make_task("a", 1, 1)).unwrap();
        q.try_enqueue(make_task("b", 1, 1)).unwrap();
        // Third enqueue should fail.
        let result = q.try_enqueue(make_task("c", 1, 1));
        assert!(
            matches!(result, Err(QueueError::QueueFull)),
            "expected QueueFull, got {result:?}"
        );
    }

    /// make_task generates a unique task_id on each call.
    #[test]
    fn test_make_task_unique_ids() {
        let t1 = make_task("prompt", 1, 1);
        let t2 = make_task("prompt", 1, 1);
        assert_ne!(t1.task_id, t2.task_id, "task IDs must be unique");
    }

    /// Non-whitelisted message — enqueue NOT called; whitelist check stands alone.
    #[test]
    fn test_non_whitelisted_not_enqueued() {
        // Simulate the gating logic: if not allowed, we never call try_enqueue.
        let q = InboundQueue::with_capacity(4);
        let sender = 999i64;
        let whitelist = Some(111i64);

        if is_allowed(sender, whitelist) {
            q.try_enqueue(make_task("sneaky", sender, sender)).unwrap();
        }

        assert!(
            q.is_empty(),
            "non-whitelisted sender should not add to queue"
        );
    }
}
