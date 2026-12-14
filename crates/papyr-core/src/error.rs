use std::fmt;

/// Everything that can go wrong opening or rendering a document.
#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// The bytes are not a PDF papyr can read, even after recovery.
    Invalid,
    /// The document is encrypted and needs a password; none was given.
    PasswordRequired,
    /// The document is encrypted and the password given is wrong.
    WrongPassword,
    /// The document's encryption is malformed.
    InvalidEncryption,
    /// The document uses an encryption algorithm papyr does not support.
    UnsupportedEncryption,
    /// A configured limit was exceeded. `what` names the limit.
    LimitExceeded {
        /// Which limit.
        what: Limit,
        /// The configured limit.
        limit: u64,
        /// What the input would have needed.
        actual: u64,
    },
    /// A page index past the end of the document.
    PageOutOfRange {
        /// The index asked for, 0-based.
        index: usize,
        /// How many pages the document has.
        count: usize,
    },
    /// A scale that is not a positive, finite number.
    InvalidScale(f32),
    /// The render was cancelled before it started.
    Cancelled,
    /// The engine panicked on this input. The document stays usable.
    Internal(String),
}

/// The limits in [`crate::Limits`], named in [`Error::LimitExceeded`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Limit {
    /// [`crate::Limits::max_file_bytes`].
    FileBytes,
    /// [`crate::Limits::max_render_pixels`].
    RenderPixels,
    /// [`crate::Limits::max_scale`].
    Scale,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Invalid => write!(f, "not a readable PDF"),
            Error::PasswordRequired => write!(f, "the document needs a password"),
            Error::WrongPassword => write!(f, "the password is wrong"),
            Error::InvalidEncryption => write!(f, "the document's encryption is malformed"),
            Error::UnsupportedEncryption => write!(f, "the document's encryption is not supported"),
            Error::LimitExceeded {
                what,
                limit,
                actual,
            } => {
                write!(f, "{what:?} limit exceeded: {actual} > {limit}")
            }
            Error::PageOutOfRange { index, count } => {
                write!(f, "page index {index} is out of range for {count} pages")
            }
            Error::InvalidScale(s) => write!(f, "invalid scale {s}"),
            Error::Cancelled => write!(f, "cancelled"),
            Error::Internal(msg) => write!(f, "internal error: {msg}"),
        }
    }
}

impl std::error::Error for Error {}

/// A `Result` with papyr's [`Error`].
pub type Result<T> = std::result::Result<T, Error>;
