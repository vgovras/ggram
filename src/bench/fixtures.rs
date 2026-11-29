use tdlib_rs::enums::{
    ChatAvailableReactions, ChatList, ChatType, MessageContent, MessageSender, UserStatus, UserType,
};
use tdlib_rs::types::{
    Chat, ChatPosition, ChatTypeBasicGroup, ChatTypePrivate, FormattedText, Message,
    MessageSenderUser, MessageText, User,
};

pub fn user(id: i64) -> User {
    User {
        id,
        first_name: "Test".into(),
        last_name: format!("User {id}"),
        usernames: None,
        phone_number: String::new(),
        status: UserStatus::Recently(Default::default()),
        profile_photo: None,
        accent_color_id: 0,
        background_custom_emoji_id: 0,
        upgraded_gift_colors: None,
        profile_accent_color_id: 0,
        profile_background_custom_emoji_id: 0,
        emoji_status: None,
        is_contact: true,
        is_mutual_contact: true,
        is_close_friend: false,
        verification_status: None,
        is_premium: false,
        is_support: false,
        restriction_info: None,
        active_story_state: None,
        restricts_new_chats: false,
        paid_message_star_count: 0,
        have_access: true,
        r#type: UserType::Regular,
        language_code: String::new(),
        added_to_attachment_menu: false,
    }
}

/// A private chat in the main list; its id is the user's id.
pub fn private_chat(user_id: i64) -> Chat {
    chat(
        user_id,
        ChatType::Private(ChatTypePrivate { user_id }),
        format!("Test User {user_id}"),
    )
}

pub fn basic_group_chat(group_id: i64) -> Chat {
    chat(
        -group_id,
        ChatType::BasicGroup(ChatTypeBasicGroup {
            basic_group_id: group_id,
        }),
        format!("Group {group_id}"),
    )
}

fn chat(id: i64, r#type: ChatType, title: String) -> Chat {
    Chat {
        id,
        r#type,
        title,
        photo: None,
        accent_color_id: 0,
        background_custom_emoji_id: 0,
        upgraded_gift_colors: None,
        profile_accent_color_id: 0,
        profile_background_custom_emoji_id: 0,
        permissions: Default::default(),
        positions: vec![ChatPosition {
            list: ChatList::Main,
            order: 1,
            is_pinned: false,
            source: None,
        }],
        last_read_outbox_message_id: 0,
        last_message: None,
        chat_lists: vec![ChatList::Main],
        message_sender_id: None,
        block_list: None,
        has_protected_content: false,
        is_translatable: false,
        is_marked_as_unread: false,
        view_as_topics: false,
        has_scheduled_messages: false,
        can_be_deleted_only_for_self: true,
        can_be_deleted_for_all_users: true,
        can_be_reported: false,
        default_disable_notification: false,
        unread_count: 0,
        last_read_inbox_message_id: 0,
        unread_mention_count: 0,
        unread_reaction_count: 0,
        notification_settings: Default::default(),
        available_reactions: ChatAvailableReactions::All(Default::default()),
        message_auto_delete_time: 0,
        emoji_status: None,
        background: None,
        theme: None,
        action_bar: None,
        business_bot_manage_bar: None,
        video_chat: Default::default(),
        pending_join_requests: None,
        reply_markup_message_id: 0,
        draft_message: None,
        client_data: String::new(),
    }
}

/// An incoming text message from the user with id `chat_id`.
pub fn message(chat_id: i64, id: i64, text: &str) -> Message {
    Message {
        id,
        sender_id: MessageSender::User(MessageSenderUser { user_id: chat_id }),
        chat_id,
        sending_state: None,
        scheduling_state: None,
        is_outgoing: false,
        is_pinned: false,
        is_from_offline: false,
        can_be_saved: true,
        has_timestamped_media: false,
        is_channel_post: false,
        is_paid_star_suggested_post: false,
        is_paid_ton_suggested_post: false,
        contains_unread_mention: false,
        date: 0,
        edit_date: 0,
        forward_info: None,
        import_info: None,
        interaction_info: None,
        unread_reactions: Vec::new(),
        fact_check: None,
        suggested_post_info: None,
        reply_to: None,
        topic_id: None,
        self_destruct_type: None,
        self_destruct_in: 0.0,
        auto_delete_in: 0.0,
        via_bot_user_id: 0,
        sender_business_bot_user_id: 0,
        sender_boost_count: 0,
        paid_message_star_count: 0,
        author_signature: String::new(),
        media_album_id: 0,
        effect_id: 0,
        restriction_info: None,
        summary_language_code: String::new(),
        content: MessageContent::MessageText(MessageText {
            text: FormattedText {
                text: text.into(),
                entities: Vec::new(),
            },
            link_preview: None,
            link_preview_options: None,
        }),
        reply_markup: None,
    }
}
