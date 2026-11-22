//! Phone numbers as TDLib knows them.

use tdlib_rs::enums::PhoneNumberInfo;
use tdlib_rs::functions;

use crate::td;

pub struct NumberInfo {
    /// ISO code of the number's country, when TDLib recognises the prefix.
    pub country_code: Option<String>,
    /// Digits grouped the way the country writes them, without the plus.
    pub formatted: String,
}

/// `None` when TDLib can't parse the prefix.
pub async fn info(prefix: &str) -> Option<NumberInfo> {
    let PhoneNumberInfo::PhoneNumberInfo(info) =
        functions::get_phone_number_info(prefix.to_owned(), td::client_id())
            .await
            .ok()?;

    Some(NumberInfo {
        country_code: info.country.map(|country| country.country_code),
        formatted: info.formatted_phone_number,
    })
}

/// "+380671234567" → "+380 67 123 45 67"; the number as given when TDLib can't format it.
pub async fn format(number: &str) -> String {
    let digits: String = number.chars().filter(char::is_ascii_digit).collect();
    match info(&digits).await {
        Some(info) if !info.formatted.is_empty() => format!("+{}", info.formatted),
        _ => number.to_owned(),
    }
}
