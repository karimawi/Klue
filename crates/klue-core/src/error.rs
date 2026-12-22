use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::{Carrier, LineType};

/// Why a refresh failed. Serializable so it can be shown after a restart.
#[derive(Debug, Clone, PartialEq, thiserror::Error, Serialize, Deserialize)]
#[serde(tag = "type", content = "detail", rename_all = "snake_case")]
pub enum FetchError {
    /// Wrong number or password.
    #[error("the carrier rejected this number and password")]
    BadCredentials,
    /// The captcha couldn't be read.
    #[error("the carrier asked for a captcha that couldn't be read")]
    CaptchaUnsolved,
    /// The carrier rejected the captcha code.
    #[error("the carrier didn't accept the captcha code")]
    CaptchaRejected,
    /// Too many sign-ins: WE gives no captchas, or Orange's firewall rejects requests, until
    /// this time.
    #[error("the carrier is blocking sign-ins until {0}")]
    CaptchaBlocked(DateTime<Utc>),
    /// The account has no line of this type: an Orange account without an Orange mobile line,
    /// or without a linked landline (or linked to another one now).
    #[error("the account has no {0:?} line to read")]
    NoLine(LineType),
    /// A carrier error message we don't recognise.
    #[error("the carrier said: {0}")]
    Carrier(String),
    #[error("couldn't reach the carrier: {0}")]
    Network(String),
    #[error("unexpected response from the carrier: {0}")]
    Unexpected(String),
    #[error("this number format isn't supported: {0}")]
    InvalidNumber(String),
    #[error("this carrier or line type isn't supported yet")]
    Unsupported,
    /// The line is in Klue already, archived or not.
    #[error("this line is already in Klue")]
    AlreadyAdded { archived: bool },
    /// The line's saved password is gone.
    #[error("the saved password is missing")]
    NoPassword,
}

/// The detail of a network error when this computer has no internet at all (see
/// [`crate::net::internet`]). A detail rather than a kind of its own, so older apps and
/// servers still read it: they only see a network error.
const NO_INTERNET: &str = "this computer isn't connected to the internet";
/// The same, found by Klue Server while signing in for an app.
const SERVER_NO_INTERNET: &str = "Klue Server isn't connected to the internet";
/// The details when the carrier answers a home internet line with no quota at all. Worded as
/// they always were, so errors saved by older versions are known for what they are.
const WE_NO_QUOTA: &str = "WE returned no quota for this line";
const ORANGE_NO_QUOTA: &str = "Orange returned no quota for this landline";

impl FetchError {
    /// Errors where retrying soon won't help.
    pub fn is_auth_problem(&self) -> bool {
        matches!(self, FetchError::BadCredentials)
    }

    /// The carrier couldn't be reached because nothing can be: there's no internet here.
    pub fn no_internet() -> Self {
        FetchError::Network(NO_INTERNET.into())
    }

    pub fn is_no_internet(&self) -> bool {
        matches!(self, FetchError::Network(detail) if detail == NO_INTERNET)
    }

    /// [`FetchError::no_internet`] as an app tells it when the server found it.
    pub fn server_no_internet() -> Self {
        FetchError::Network(SERVER_NO_INTERNET.into())
    }

    /// The carrier has the line, but no quota on it: its package has most likely expired.
    pub(crate) fn empty_line(carrier: Carrier) -> Self {
        FetchError::Unexpected(if carrier == Carrier::Orange { ORANGE_NO_QUOTA } else { WE_NO_QUOTA }.into())
    }

    /// The carrier that found no quota on the line.
    pub fn no_quota(&self) -> Option<Carrier> {
        match self {
            FetchError::Unexpected(detail) if detail == WE_NO_QUOTA => Some(Carrier::We),
            FetchError::Unexpected(detail) if detail == ORANGE_NO_QUOTA => Some(Carrier::Orange),
            _ => None,
        }
    }

    pub fn is_server_no_internet(&self) -> bool {
        matches!(self, FetchError::Network(detail) if detail == SERVER_NO_INTERNET)
    }
}

impl From<wreq::Error> for FetchError {
    fn from(e: wreq::Error) -> Self {
        if e.is_decode() {
            FetchError::Unexpected(e.to_string())
        } else {
            FetchError::Network(e.to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_internet_is_still_a_network_error_on_the_wire() {
        let json = serde_json::to_string(&FetchError::no_internet()).unwrap();
        assert!(json.contains(r#""type":"network""#), "{json}");
        let back: FetchError = serde_json::from_str(&json).unwrap();
        assert!(back.is_no_internet());
        assert!(!FetchError::Network("connection reset".into()).is_no_internet());
        assert!(!FetchError::BadCredentials.is_no_internet());
        assert!(!FetchError::server_no_internet().is_no_internet());
        assert!(FetchError::server_no_internet().is_server_no_internet());
    }

    #[test]
    fn a_line_without_quota_is_known_from_older_versions_too() {
        let saved = r#"{"type":"unexpected","detail":"WE returned no quota for this line"}"#;
        let old: FetchError = serde_json::from_str(saved).unwrap();
        assert_eq!(old.no_quota(), Some(Carrier::We));
        assert_eq!(serde_json::to_string(&FetchError::empty_line(Carrier::We)).unwrap(), saved);
        assert_eq!(FetchError::empty_line(Carrier::Orange).no_quota(), Some(Carrier::Orange));
        assert_eq!(FetchError::Unexpected("missing token".into()).no_quota(), None);
    }
}
