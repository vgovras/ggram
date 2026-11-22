//! Names, icons and marks that replace or accompany a chat's own title and photo.

/// A chat shown with an icon and its own title instead of the photo (Unigram's `ProfilePicture` glyphs).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Special {
    SavedMessages,
    Replies,
    DeletedAccount,
}

impl Special {
    pub fn name(self) -> &'static str {
        match self {
            Special::SavedMessages => "Saved Messages",
            Special::Replies => "Replies",
            Special::DeletedAccount => "Deleted Account",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Special::SavedMessages => "user-bookmarks-symbolic",
            Special::Replies => "mail-reply-sender-symbolic",
            Special::DeletedAccount => "avatar-default-symbolic",
        }
    }
}

/// Mark next to a name, in Unigram's priority order (`IdentityIcon.cs`).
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
#[cfg(test)]
mod tests {
    use tdlib_rs::types::VerificationStatus;

    use super::{Identity, identity_of};

    #[test]
    fn identity_priority_is_fake_scam_premium_verified() {
        let status = |is_verified, is_scam, is_fake| VerificationStatus {
            is_verified,
            is_scam,
            is_fake,
            ..Default::default()
        };

        assert_eq!(identity_of(None, false), None);
        assert_eq!(identity_of(Some(&status(false, false, false)), false), None);
        assert_eq!(
            identity_of(Some(&status(true, true, true)), true),
            Some(Identity::Fake)
        );
        assert_eq!(
            identity_of(Some(&status(true, true, false)), true),
            Some(Identity::Scam)
        );
        assert_eq!(
            identity_of(Some(&status(true, false, false)), true),
            Some(Identity::Premium)
        );
        assert_eq!(identity_of(None, true), Some(Identity::Premium));
        assert_eq!(
            identity_of(Some(&status(true, false, false)), false),
            Some(Identity::Verified)
        );
    }
}
