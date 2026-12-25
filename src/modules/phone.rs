use tdlib_rs::enums::PhoneNumberInfo;
use tdlib_rs::functions;

use crate::libs::tdlib;
use crate::libs::tdlib::call;

pub struct NumberInfo {
    pub country_code: Option<String>,
    pub formatted: String,
}

/// `None` when TDLib can't parse the prefix.
pub async fn info(prefix: &str) -> Option<NumberInfo> {
    let PhoneNumberInfo::PhoneNumberInfo(info) = call(functions::get_phone_number_info(
        prefix.to_owned(),
        tdlib::client_id(),
    ))
    .await
    .ok()?;

    // TDLib formats only the part after the calling code, with "-" for each missing digit.
    let national = info.formatted_phone_number.trim_end_matches(['-', ' ']);
    let parts = [info.country_calling_code.as_str(), national];
    let parts: Vec<_> = parts.into_iter().filter(|part| !part.is_empty()).collect();

    Some(NumberInfo {
        country_code: info.country.map(|country| country.country_code),
        formatted: parts.join(" "),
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
