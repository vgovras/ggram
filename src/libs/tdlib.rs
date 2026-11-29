use gettextrs::gettext;
use std::fmt;
use std::future::Future;
use std::sync::atomic::{AtomicI32, Ordering};

use relm4::gtk::glib;
use tdlib_rs::enums::Update;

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
            TdError::NotFound => write!(f, "{}", gettext("Not found")),
            TdError::RateLimited { retry_after_s } => {
                let template = gettext("Too many requests, try again in {seconds} s");
                write!(
                    f,
                    "{}",
                    template.replace("{seconds}", &retry_after_s.to_string())
                )
            }
            TdError::Unauthorized => write!(f, "{}", gettext("Not authorized")),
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

static CLIENT_ID: AtomicI32 = AtomicI32::new(-1);

pub fn client_id() -> i32 {
    CLIENT_ID.load(Ordering::Relaxed)
}

/// Creates a TDLib client and sends the first request, which starts its update stream.
pub fn create_client() {
    let id = tdlib_rs::create_client();
    CLIENT_ID.store(id, Ordering::Relaxed);

    relm4::spawn(async move {
        let _ = tdlib_rs::functions::set_log_verbosity_level(1, id).await;
    });
}

/// Runs `tdlib_rs::receive` on its own thread. It also resolves pending request futures.
pub fn spawn_receiver(on_update: impl Fn(Update) + Send + 'static) {
    std::thread::spawn(move || {
        loop {
            let Some((update, id)) = tdlib_rs::receive() else {
                continue;
            };

            if id != client_id() {
                continue;
            }

            on_update(update);
        }
    });
}
