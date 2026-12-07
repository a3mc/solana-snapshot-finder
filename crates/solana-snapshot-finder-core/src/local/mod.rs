//! Local snapshot archives, read as Agave `snapshots/src/paths.rs` reads
//! them, and leftover `.partial` downloads. Does not delete or modify archives.

mod partial;
mod scan;

pub use partial::remove_partials;
pub use scan::{LocalArchives, scan};
