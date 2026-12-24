use std::path::{Path, PathBuf};
use std::{fmt, io};

/// Why a file could not be read or written. `Display` gives text for the user.
#[derive(Debug)]
pub enum ProjectError {
    Io {
        /// What was being attempted, as in "could not {action}".
        action: &'static str,
        path: PathBuf,
        source: io::Error,
    },
    /// The file is something else entirely.
    NotAProject(PathBuf),
    /// The file is of the right kind but its contents make no sense.
    Damaged(String),
    /// Written by a later version of the program.
    Newer {
        found: u64,
        supported: u32,
    },
    TooLarge(String),
    /// Refused because an archive or manifest names a file outside itself.
    UnsafePath(String),
    /// The project in memory breaks a rule, so it was not written.
    Invalid(String),
    /// A sound file that cannot be decoded.
    Audio {
        path: PathBuf,
        reason: String,
    },
    /// A MIDI file that cannot be used.
    Midi(String),
    /// The preset plays samples that were not supplied along with it.
    NeedsSample(String),
    /// A pattern that does not suit the track it was imported to.
    WrongTrack(String),
}

impl ProjectError {
    pub(crate) fn io(action: &'static str, path: &Path) -> impl Fn(io::Error) -> Self {
        move |source| Self::Io { action, path: path.to_owned(), source }
    }
}

fn file(p: &Path) -> std::borrow::Cow<'_, str> {
    p.file_name().unwrap_or(p.as_os_str()).to_string_lossy()
}

impl fmt::Display for ProjectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { action, path, source } => {
                write!(f, "Could not {action} \"{}\": ", path.display())?;
                match source.kind() {
                    io::ErrorKind::NotFound => write!(f, "the file or folder does not exist."),
                    io::ErrorKind::PermissionDenied => {
                        write!(
                            f,
                            "permission denied. Choose a folder you can write to, or check the file's permissions."
                        )
                    }
                    io::ErrorKind::StorageFull => write!(f, "the disk is full. Free some space and try again."),
                    _ => write!(f, "{source}."),
                }
            }
            Self::NotAProject(p) => write!(f, "\"{}\" is not a Pulsefern file.", file(p)),
            Self::Damaged(why) => {
                write!(f, "The file is damaged or incomplete ({why}). Try an earlier copy or the autosave.")
            }
            Self::Newer { found, supported } => write!(
                f,
                "This file was made with a newer version of Pulsefern (format {found}; this version reads up to \
                 {supported}). Update Pulsefern to open it."
            ),
            Self::TooLarge(what) => write!(f, "Too large: {what}."),
            Self::UnsafePath(name) => {
                write!(f, "The file was refused because it refers to an unsafe location ({name:?}).")
            }
            Self::Invalid(why) => write!(f, "The project could not be saved because it is inconsistent: {why}."),
            Self::Audio { path, reason } => {
                write!(f, "Could not import \"{}\": {reason}. WAV, FLAC, OGG and MP3 files are supported.", file(path))
            }
            Self::Midi(why) => write!(f, "Could not read the MIDI file: {why}."),
            Self::NeedsSample(name) => {
                write!(f, "\"{name}\" plays a sample that is not available, so it was not saved.")
            }
            Self::WrongTrack(why) => write!(f, "The pattern does not fit this track: {why}."),
        }
    }
}

impl std::error::Error for ProjectError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}
