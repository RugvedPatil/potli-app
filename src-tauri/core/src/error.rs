use std::fmt;

#[derive(Debug)]
pub enum Error {
    Db(rusqlite::Error),
    /// Input the user can fix; the message is shown as is.
    Invalid(String),
    NotFound,
    /// The preview fetch failed; the link itself is unaffected.
    Network(String),
    Internal(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Db(e) => write!(f, "database error: {e}"),
            Error::Invalid(msg) => write!(f, "{msg}"),
            Error::NotFound => write!(f, "not found"),
            Error::Network(msg) => write!(f, "could not fetch preview: {msg}"),
            Error::Internal(msg) => write!(f, "internal error: {msg}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Error::Db(e)
    }
}

// The UI only needs a readable message, so errors cross the bridge as strings.
impl serde::Serialize for Error {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}
