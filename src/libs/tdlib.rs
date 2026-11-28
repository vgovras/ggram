use std::fmt;
use std::future::Future;

use relm4::gtk::glib;

/// TDLib treats a mute longer than 366 days as "forever".
pub const MUTE_FOREVER_S: i32 = i32::MAX;
pub const PRIORITY_PREFETCH: i32 = 1;
pub const PRIORITY_USER: i32 = 30;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TdError {
    NotFound,
    RateLimited { retry_after_s: u32 },
    Unauthorized,
    Other { code: i32, message: String },
}

impl From<tdlib_rs::types::Error> for TdError {
    fn from(error: tdlib_rs::types::Error) -> Self {
        match error.code {
            404 => TdError::NotFound,
            401 => TdError::Unauthorized,
            429 => TdError::RateLimited {
                retry_after_s: retry_after(&error.message),
            },
            code => TdError::Other {
                code,
                message: error.message,
            },
        }
    }
}

/// "Too Many Requests: retry after 5" → 5.
fn retry_after(message: &str) -> u32 {
    message
        .rsplit("retry after ")
        .next()
        .filter(|rest| *rest != message)
        .and_then(|rest| rest.trim().parse().ok())
        .unwrap_or_default()
}

impl fmt::Display for TdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TdError::NotFound => write!(f, "Not found"),
            TdError::RateLimited { retry_after_s } => {
                write!(f, "Too many requests, try again in {retry_after_s} s")
            }
            TdError::Unauthorized => write!(f, "Not authorized"),
            TdError::Other { message, .. } => write!(f, "{message}"),
        }
    }
}

pub async fn call<T>(
    request: impl Future<Output = Result<T, tdlib_rs::types::Error>>,
) -> Result<T, TdError> {
    request.await.map_err(TdError::from)
}

pub async fn run<T, E: Into<TdError>>(request: impl Future<Output = Result<T, E>>) {
    if let Err(error) = request.await {
        glib::g_warning!("ggram", "TDLib request failed: {}", error.into());
    }
}

/// A background action: no toast, the failure goes to the log.
pub fn fire<T, E>(request: impl Future<Output = Result<T, E>> + Send + 'static)
where
    T: Send + 'static,
    E: Into<TdError> + Send + 'static,
{
    glib::spawn_future(run(request));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error(code: i32, message: &str) -> tdlib_rs::types::Error {
        tdlib_rs::types::Error {
            code,
            message: message.into(),
        }
    }

    #[test]
    fn known_codes_map_to_their_variants() {
        assert_eq!(TdError::from(error(404, "Not Found")), TdError::NotFound);
        assert_eq!(
            TdError::from(error(401, "Unauthorized")),
            TdError::Unauthorized
        );
    }

    #[test]
    fn rate_limit_carries_the_wait_from_the_message() {
        assert_eq!(
            TdError::from(error(429, "Too Many Requests: retry after 17")),
            TdError::RateLimited { retry_after_s: 17 }
        );
        assert_eq!(
            TdError::from(error(429, "Too Many Requests")),
            TdError::RateLimited { retry_after_s: 0 }
        );
    }

    #[test]
    fn other_errors_keep_their_code_and_message() {
        let mapped = TdError::from(error(400, "Chat not found"));

        assert_eq!(
            mapped,
            TdError::Other {
                code: 400,
                message: "Chat not found".into()
            }
        );
        assert_eq!(mapped.to_string(), "Chat not found");
    }

    #[test]
    fn display_is_ready_for_a_toast() {
        assert_eq!(
            TdError::RateLimited { retry_after_s: 3 }.to_string(),
            "Too many requests, try again in 3 s"
        );
    }
}
