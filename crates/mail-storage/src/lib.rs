//! Local persistence boundary.
//!
//! SQLite, migrations, encryption, and attachment storage are not implemented
//! in this scaffold. Their contracts and security requirements are documented
//! before production dependencies are selected.

/// Storage implementation status.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StorageStatus {
    /// Persistence has not yet been implemented.
    NotImplemented,
}
