use sone_core::ErrorKind;

pub fn describe_failure(kind: ErrorKind, message: &'static str) -> Option<&'static str> {
    match kind {
        ErrorKind::Interrupted => None,
        ErrorKind::SessionExpired => Some("Your TIDAL session expired. Sign in again."),
        ErrorKind::Conflict => Some("The playlist was changed elsewhere. Try again."),
        ErrorKind::RateLimited => Some("Too many requests. Try again in a moment."),
        ErrorKind::Network => Some("Unable to reach TIDAL. Check your internet connection."),
        ErrorKind::Server | ErrorKind::Rejected | ErrorKind::Internal => Some(message),
    }
}
