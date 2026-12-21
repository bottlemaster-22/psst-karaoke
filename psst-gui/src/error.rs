use std::{error, fmt};

#[derive(Clone, Debug)]
pub enum Error {
    WebApiError(String),
    WebApiStatus(u16),
    /// Spotify said no, and said why.
    Refused(u16, String),
}

impl Error {
    /// The HTTP status Spotify answered with, if it answered.
    pub fn status(&self) -> Option<u16> {
        match self {
            Self::WebApiStatus(code) | Self::Refused(code, _) => Some(*code),
            Self::WebApiError(_) => None,
        }
    }

    /// Spotify's own reason for refusing, in words a person can act on.
    pub fn reason(&self) -> Option<&str> {
        match self {
            Self::Refused(_, reason) => Some(reason),
            _ => None,
        }
    }
}

impl error::Error for Error {}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::WebApiError(err) => f.write_str(err),
            Self::WebApiStatus(code) => write!(f, "Spotify responded with HTTP status {code}"),
            Self::Refused(code, reason) => write!(f, "Spotify refused (HTTP {code}): {reason}"),
        }
    }
}
