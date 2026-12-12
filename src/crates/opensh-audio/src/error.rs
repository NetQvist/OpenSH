use opensh_formats::FormatError;

/// Errors from loading, decoding or playing sounds.
#[derive(Debug, thiserror::Error)]
pub enum AudioError {
    /// A sound file is malformed or uses an unsupported encoding.
    #[error("cannot decode {path}: {message}")]
    Decode {
        /// Virtual path of the file (or `<memory>`).
        path: String,
        /// What is wrong.
        message: String,
    },
    /// The sound table could not be parsed.
    #[error("sound table: {0}")]
    Table(#[from] FormatError),
    /// No sound table (`data/Sound/*.sdl`) in the data roots.
    #[error("no sound table found under data/Sound")]
    NoTable,
    /// No record with this name in the sound table.
    #[error("unknown sound {0:?}")]
    UnknownSound(String),
    /// The record is a folder node or its file is missing from the data.
    #[error("sound {name:?} has no playable file ({wave:?})")]
    NoFile {
        /// Record name.
        name: String,
        /// The record's `WaveName`.
        wave: String,
    },
    /// A file named by the caller does not exist.
    #[error("sound file not found: {0}")]
    FileNotFound(String),
    /// The command queue to the audio thread is full (the mixer is not running or stalled).
    #[error("audio command queue is full")]
    QueueFull,
    /// The audio output device could not be opened.
    #[error("audio device: {0}")]
    Device(String),
}
