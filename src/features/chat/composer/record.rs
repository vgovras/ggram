//! Voice messages: the content of a finished recording and the send button's mode.

use gettextrs::gettext;
use std::time::Duration;

use relm4::gtk::glib;
use tdlib_rs::enums::{InputFile, InputMessageContent};
use tdlib_rs::types::{InputFileLocal, InputMessageVoiceNote};

use crate::features::media::encode_waveform;
use crate::libs::format::format_duration;
use crate::libs::recorder::Clip;

pub fn voice_content(clip: &Clip) -> InputMessageContent {
    InputMessageContent::InputMessageVoiceNote(InputMessageVoiceNote {
        voice_note: InputFile::Local(InputFileLocal {
            path: clip.path.to_string_lossy().into_owned(),
        }),
        duration: clip.seconds,
        // TDLib's bytes travel as base64 text.
        waveform: glib::base64_encode(&encode_waveform(&clip.waveform)).into(),
        self_destruct_type: None,
        caption: None,
    })
}

/// The send button is a microphone while the composer is empty, Send otherwise.
pub fn send_icon(mic: bool) -> &'static str {
    if mic {
        "ggram-mic-symbolic"
    } else {
        "ggram-send-symbolic"
    }
}

pub fn send_label(mic: bool) -> String {
    if mic {
        gettext("Record Voice Message")
    } else {
        gettext("Send Message")
    }
}

/// "0:07" while recording.
pub fn elapsed_label(elapsed: Duration) -> String {
    format_duration(i32::try_from(elapsed.as_secs()).unwrap_or(i32::MAX))
}
