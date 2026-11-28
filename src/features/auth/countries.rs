use tdlib_rs::types::CountryInfo;

pub(super) fn digits(text: &str) -> String {
    text.chars().filter(char::is_ascii_digit).collect()
}

/// "🇺🇦  Ukraine  +380": the flag is the two letters of the ISO code as regional indicators.
pub(super) fn country_label(country: &CountryInfo) -> String {
    let flag: String = country
        .country_code
        .chars()
        .filter(char::is_ascii_alphabetic)
        .filter_map(|c| char::from_u32(0x1F1E6 + (c.to_ascii_uppercase() as u32 - 'A' as u32)))
        .collect();
    format!("{flag}  {}  +{}", country.name, country.calling_codes[0])
}
