//! Foundation layer extracted from the product binary crate.
//!
//! Holds only dependency-light building blocks with a clean boundary:
//! record-kind vocabulary, JSON field names, runtime configuration, and
//! the local engine identity proof. Nothing here depends on the product
//! crate, so these modules can be reused or replaced independently.
pub mod config;
pub mod fields;
pub mod harness;
pub mod identity;
pub mod kinds;
