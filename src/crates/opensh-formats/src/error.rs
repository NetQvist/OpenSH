/// Error from a format parser. Offsets are byte offsets into the parsed buffer.
#[derive(Debug, thiserror::Error)]
pub enum FormatError {
    /// The data ends before a field that must be there.
    #[error("unexpected end of data at offset {offset}: need {needed} bytes, {available} left")]
    Truncated {
        /// Where the field starts.
        offset: usize,
        /// Bytes the field needs.
        needed: usize,
        /// Bytes left in the buffer (or record).
        available: usize,
    },
    /// The data is structurally wrong or uses an unsupported variant.
    #[error("invalid data at offset {offset}: {message}")]
    Invalid {
        /// Where the problem was found.
        offset: usize,
        /// What is wrong.
        message: String,
    },
}

impl FormatError {
    pub(crate) fn invalid(offset: usize, message: impl Into<String>) -> Self {
        FormatError::Invalid {
            offset,
            message: message.into(),
        }
    }
}
