//! Foundation layer extracted from the product binary crate.
//!
//! Holds only dependency-light building blocks with a clean boundary:
//! record-kind vocabulary, JSON field names, runtime configuration, and
//! the local engine identity proof. Nothing here depends on the product
//! crate, so these modules can be reused or replaced independently.
pub mod admission;
pub mod arg_lattice;
pub mod budget_ledger;
pub mod classifier;
pub mod config;
pub mod coverage_store;
pub mod fields;
pub mod harness;
pub mod identity;
pub mod kinds;
pub mod payload_session;
pub mod secret_registry;
