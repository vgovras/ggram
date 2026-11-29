use gettextrs::gettext;
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Special {
    SavedMessages,
    Replies,
    DeletedAccount,
}

impl Special {
    pub fn name(self) -> String {
        match self {
            Special::SavedMessages => gettext("Saved Messages"),
            Special::Replies => gettext("Replies"),
            Special::DeletedAccount => gettext("Deleted Account"),
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Special::SavedMessages => "ggram-star-symbolic",
            Special::Replies => "ggram-reply-symbolic",
            Special::DeletedAccount => "ggram-person-symbolic",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Identity {
    Fake,
    Scam,
    Premium,
    Verified,
}

pub fn identity_of(
    status: Option<&tdlib_rs::types::VerificationStatus>,
    is_premium: bool,
) -> Option<Identity> {
    match status {
        Some(s) if s.is_fake => Some(Identity::Fake),
        Some(s) if s.is_scam => Some(Identity::Scam),
        _ if is_premium => Some(Identity::Premium),
        Some(s) if s.is_verified => Some(Identity::Verified),
        _ => None,
    }
}
