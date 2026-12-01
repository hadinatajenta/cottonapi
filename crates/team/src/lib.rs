pub mod error;
pub mod id;

pub use error::{TeamError, TeamResult};
pub use id::{ensure_id, new_id};
