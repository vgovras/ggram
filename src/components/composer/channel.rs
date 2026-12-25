//! The bar in place of the composer in a channel the user only reads.

use gettextrs::gettext;
use tdlib_rs::enums::{Chat, ChatType, SupergroupFullInfo};
use tdlib_rs::functions;
use tdlib_rs::types::Error;

use crate::libs::tdlib;

pub fn mute_label(is_muted: bool) -> String {
    if is_muted {
        gettext("Unmute")
    } else {
        gettext("Mute")
    }
}

pub fn mute_icon(is_muted: bool) -> &'static str {
    if is_muted {
        "ggram-bell-symbolic"
    } else {
        "ggram-muted-symbolic"
    }
}

/// The chat with the channel's admins, or `None` if the channel has turned it off.
pub async fn direct_messages_chat(channel: ChatType) -> Result<Option<i64>, Error> {
    let ChatType::Supergroup(channel) = channel else {
        return Ok(None);
    };
    let id = tdlib::client_id();
    let SupergroupFullInfo::SupergroupFullInfo(info) =
        functions::get_supergroup_full_info(channel.supergroup_id, id).await?;
    if info.direct_messages_chat_id == 0 {
        return Ok(None);
    }
    // Makes TDLib announce the chat, so it is in the store before it opens.
    let Chat::Chat(chat) = functions::get_chat(info.direct_messages_chat_id, id).await?;
    Ok(Some(chat.id))
}
