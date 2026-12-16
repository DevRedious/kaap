//! Synchronization orchestration boundary.
//!
//! Durable cursors, provider event processing, retries, deduplication, and
//! recovery are specified in docs/architecture/SYNC_ENGINE.md but not yet
//! implemented.

/// Synchronization lifecycle state.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyncStatus {
    /// No synchronization operation is active.
    Idle,
    /// Synchronization implementation is not yet available.
    NotImplemented,
}
