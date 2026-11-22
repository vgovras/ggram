//! What the user may do in a chat, from their member status.

use tdlib_rs::enums::{ChatMemberStatus, ChatType};
use tdlib_rs::types::{Chat, ChatPermissions};

pub fn status_can_pin(
    status: &ChatMemberStatus,
    permissions: &ChatPermissions,
    is_channel: bool,
) -> bool {
    match status {
        ChatMemberStatus::Creator(_) => true,
        // TDLib documents `can_pin_messages` for groups only: channels use `can_edit_messages`.
        ChatMemberStatus::Administrator(a) if is_channel => a.rights.can_edit_messages,
        ChatMemberStatus::Administrator(a) => a.rights.can_pin_messages,
        ChatMemberStatus::Member(_) => !is_channel && permissions.can_pin_messages,
        ChatMemberStatus::Restricted(r) => !is_channel && r.permissions.can_pin_messages,
        ChatMemberStatus::Left | ChatMemberStatus::Banned(_) => false,
    }
}

pub fn status_can_send(
    status: &ChatMemberStatus,
    permissions: &ChatPermissions,
    is_channel: bool,
) -> bool {
    match status {
        ChatMemberStatus::Creator(_) => true,
        ChatMemberStatus::Administrator(a) if is_channel => a.rights.can_post_messages,
        ChatMemberStatus::Administrator(_) => true,
        ChatMemberStatus::Member(_) => !is_channel && permissions.can_send_basic_messages,
        ChatMemberStatus::Restricted(r) => !is_channel && r.permissions.can_send_basic_messages,
        ChatMemberStatus::Left | ChatMemberStatus::Banned(_) => false,
    }
}

pub fn is_channel(chat: &Chat) -> bool {
    matches!(&chat.r#type, ChatType::Supergroup(t) if t.is_channel)
}
pub fn status_can_join(status: &ChatMemberStatus) -> bool {
    matches!(status, ChatMemberStatus::Left)
}

#[cfg(test)]
mod tests {
    use tdlib_rs::enums::ChatMemberStatus;
    use tdlib_rs::types::{
        ChatAdministratorRights, ChatMemberStatusAdministrator, ChatMemberStatusCreator,
        ChatMemberStatusMember, ChatMemberStatusRestricted, ChatPermissions,
    };

    use super::{status_can_join, status_can_pin, status_can_send};

    fn administrator(rights: ChatAdministratorRights) -> ChatMemberStatus {
        ChatMemberStatus::Administrator(ChatMemberStatusAdministrator {
            rights,
            ..Default::default()
        })
    }

    fn member() -> ChatMemberStatus {
        ChatMemberStatus::Member(ChatMemberStatusMember::default())
    }

    #[test]
    fn can_send_follows_status_and_chat_kind() {
        let open = ChatPermissions {
            can_send_basic_messages: true,
            ..Default::default()
        };
        let closed = ChatPermissions::default();
        let poster = ChatAdministratorRights {
            can_post_messages: true,
            ..Default::default()
        };
        let creator = ChatMemberStatus::Creator(ChatMemberStatusCreator::default());
        let restricted = |permissions| {
            ChatMemberStatus::Restricted(ChatMemberStatusRestricted {
                permissions,
                ..Default::default()
            })
        };

        assert!(status_can_send(&creator, &closed, true));
        assert!(status_can_send(
            &administrator(Default::default()),
            &closed,
            false
        ));
        assert!(status_can_send(
            &administrator(poster.clone()),
            &closed,
            true
        ));
        assert!(!status_can_send(
            &administrator(Default::default()),
            &closed,
            true
        ));
        assert!(status_can_send(&member(), &open, false));
        assert!(!status_can_send(&member(), &closed, false));
        assert!(!status_can_send(&member(), &open, true));
        assert!(status_can_send(&restricted(open.clone()), &closed, false));
        assert!(!status_can_send(&restricted(closed.clone()), &open, false));
        assert!(!status_can_send(&ChatMemberStatus::Left, &open, false));
    }

    #[test]
    fn can_pin_uses_edit_rights_in_channels() {
        let pinner = ChatAdministratorRights {
            can_pin_messages: true,
            ..Default::default()
        };
        let editor = ChatAdministratorRights {
            can_edit_messages: true,
            ..Default::default()
        };
        let allowed = ChatPermissions {
            can_pin_messages: true,
            ..Default::default()
        };

        assert!(status_can_pin(
            &administrator(pinner),
            &ChatPermissions::default(),
            false
        ));
        assert!(status_can_pin(
            &administrator(editor.clone()),
            &ChatPermissions::default(),
            true
        ));
        assert!(!status_can_pin(
            &administrator(editor),
            &ChatPermissions::default(),
            false
        ));
        assert!(status_can_pin(&member(), &allowed, false));
        assert!(!status_can_pin(&member(), &allowed, true));
        assert!(!status_can_pin(&ChatMemberStatus::Left, &allowed, false));
    }
    #[test]
    fn only_a_left_user_can_join() {
        assert!(status_can_join(&ChatMemberStatus::Left));
        assert!(!status_can_join(&member()));
    }
}
