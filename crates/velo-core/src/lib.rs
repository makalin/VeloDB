//! VeloDB Core — Zero-latency relational engine.
//!
//! Magma storage engine, wire protocol, and server.

pub mod catalog;
pub mod engine;
pub mod error;
pub mod magma;
pub mod protocol;
pub mod server;

pub use catalog::{Catalog, TableId, TableSchema};
pub use engine::{Engine, QueryResult};
pub use error::{Error, Result};
pub use magma::{Magma, MagmaConfig};
pub use protocol::Handler;
pub use server::VeloServer;
