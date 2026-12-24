//! Everything Pulsefern reads from or writes to disk: project packages,
//! samples, WAV export, MIDI files, crash recovery, and the user's presets and patterns.
//!
//! Every file is treated as untrusted. Sizes are checked while reading, never
//! taken from headers, and [`pf_model::Project::validate`] has the last word.
//! The formats are described in `docs/project-format.md`.
mod asset;
mod disk;
mod error;
mod import;
mod midi;
mod package;
mod user;
mod wav;

pub use asset::{make_asset, sha256_hex};
pub use error::ProjectError;
pub use import::import_sample;
pub use midi::*;
pub use package::{Loaded, load, save, save_folder};
pub use user::*;
pub use wav::{WavFormat, WavReport, WavWriter, write_wav};

/// File name extension of a project package.
pub const EXTENSION: &str = "pulsefern";

/// Largest package or sample file that is opened.
pub const MAX_FILE_BYTES: u64 = 1152 << 20;
/// Largest manifest, before compression.
pub const MAX_MANIFEST_BYTES: u64 = 64 << 20;
/// Most decoded audio one project may hold, as stored bytes.
pub const MAX_AUDIO_BYTES: u64 = 1 << 30;
