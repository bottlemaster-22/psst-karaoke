use std::{error, fmt};

#[derive(Clone, Debug)]
pub enum Error {
    WebApiError(String),
    WebApiStatus(u16),
    /// Spotify said no, and said why.
    Refused(u16, String),
    /// Spotify says no to everything this account asks for.
    Barred(Barred),
}

/// Why Spotify turns an account away from everything. It goes by the developer app that the
/// Client ID belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Barred {
    /// Only the people on the app's user list get in, and this account isn't on it.
    NotListed,
    /// The account that made the app has no Premium, so Spotify switched the app off.
    OwnerWithoutPremium,
}

impl Barred {
    /// Reads it from an answer's body, which is a plain sentence here and not JSON as elsewhere.
    pub fn read(body: &str) -> Option<Self> {
        let said = body.to_ascii_lowercase();
        if said.contains("may not be registered") || said.contains("user not registered") {
            Some(Self::NotListed)
        } else if said.contains("premium") && said.contains("owner of the app") {
            Some(Self::OwnerWithoutPremium)
        } else {
            None
        }
    }

    /// What is the matter, and where to read on.
    pub fn why(self) -> &'static str {
        match self {
            Self::NotListed => {
                "Spotify turns this account away: it isn't on the user list of the developer app \
                 your Client ID belongs to. Home shows what to do."
            }
            Self::OwnerWithoutPremium => {
                "Spotify switched off the developer app your Client ID belongs to: the account \
                 that made it has no Premium. Home shows what to do."
            }
        }
    }
}

impl Error {
    /// The HTTP status Spotify answered with, if it answered.
    pub fn status(&self) -> Option<u16> {
        match self {
            Self::WebApiStatus(code) | Self::Refused(code, _) => Some(*code),
            Self::Barred(_) => Some(403),
            Self::WebApiError(_) => None,
        }
    }

    /// Spotify's own reason for refusing, in words a person can act on.
    pub fn reason(&self) -> Option<&str> {
        match self {
            Self::Refused(_, reason) => Some(reason),
            Self::Barred(barred) => Some(barred.why()),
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
            Self::Barred(barred) => f.write_str(barred.why()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_why_an_account_is_turned_away() {
        // As Spotify's documentation has it, and as people have been told.
        for said in [
            "Check settings on https://developer.spotify.com/dashboard, the user may not be registered.",
            "User not registered in the Developer Dashboard",
            r#"{"error":{"status":403,"message":"User not registered in the Developer Dashboard"}}"#,
        ] {
            assert_eq!(Barred::read(said), Some(Barred::NotListed), "{said}");
        }
        assert_eq!(
            Barred::read("Active premium subscription required for the owner of the app."),
            Some(Barred::OwnerWithoutPremium)
        );
        // These are about one request, or about the listener's own account.
        for said in [
            "",
            r#"{"error":{"status":403,"message":"Player command failed: Premium required","reason":"PREMIUM_REQUIRED"}}"#,
            r#"{"error":{"status":403,"message":"Player command failed: Restriction violated","reason":"UNKNOWN"}}"#,
            r#"{"error":{"status":404,"message":"Resource not found"}}"#,
        ] {
            assert_eq!(Barred::read(said), None, "{said}");
        }
    }
}
