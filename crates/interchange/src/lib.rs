//! Readers for song files of other DAWs, turned into plain data the app can import.
//!
//! Nothing here knows the Atomik document: each reader returns its own description of the song
//! (ticks at [`PPQ`] per quarter note, names, note and audio clips), and the app maps it onto
//! the model in one undo step. Every reader treats its input as hostile: sizes are checked
//! against the file before anything is allocated, and a malformed file is an [`Error`], never a
//! panic.
//!
//! Supported so far: Reason 12 to 14 songs ([`reason`]) and DAWproject files from Bitwig Studio,
//! Studio One and Cubase ([`dawproject`]). Both readers return a [`reason::Song`] (the shared
//! description of a song: the name is from the reader that came first).

pub mod dawproject;
pub mod iff;
pub mod reason;
pub mod testing;
pub mod vstpreset;
pub mod x15;

/// Ticks per quarter note of every time value these readers return (the same as Atomik's).
pub const PPQ: i64 = 15_360;

/// Why a file could not be read.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The file could not be opened or read.
    #[error("{0}")]
    Io(#[from] std::io::Error),
    /// The file is not of the expected kind (wrong magic, unknown version).
    #[error("not a supported file: {0}")]
    Unsupported(String),
    /// The file is of the right kind but damaged or inconsistent.
    #[error("damaged file: {0}")]
    Format(String),
    /// The file asks for more than the reader's limits allow.
    #[error("too large: {0}")]
    TooLarge(String),
}

/// Result of the readers.
pub type Result<T> = std::result::Result<T, Error>;

pub(crate) fn bad<T>(msg: impl Into<String>) -> Result<T> {
    Err(Error::Format(msg.into()))
}
