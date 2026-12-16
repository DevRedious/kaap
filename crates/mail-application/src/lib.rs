//! Application service boundary.
//!
//! Presentation code must call application services rather than provider
//! adapters or storage implementations directly.

/// Current scaffold status for diagnostics and the desktop shell.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ApplicationStatus {
    /// Architecture scaffold; no mail operations are implemented yet.
    Scaffold,
}
