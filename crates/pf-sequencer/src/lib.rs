//! Turns the authoring model into an immutable playback snapshot and walks it
//! with an integer sample clock. Nothing in [`Sequencer::advance`] allocates,
//! locks or performs unbounded work.
mod compile;
mod sched;

pub use compile::*;
pub use sched::*;
