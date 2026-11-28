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
        "audio-input-microphone-symbolic"
    } else {
        "mail-send-symbolic"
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

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use tdlib_rs::enums::{InputFile, InputMessageContent};

    use super::{elapsed_label, voice_content};
    use crate::features::media::decode_waveform;
    use crate::libs::recorder::{Clip, WAVEFORM_SAMPLES};

    #[test]
    fn a_recording_is_sent_as_a_voice_note() {
        let clip = Clip {
            path: PathBuf::from("/tmp/voice.ogg"),
            seconds: 7,
            waveform: (0..WAVEFORM_SAMPLES)
                .map(|index| (index % 32) as u8)
                .collect(),
        };
        let InputMessageContent::InputMessageVoiceNote(note) = voice_content(&clip) else {
            panic!("expected a voice note");
        };
        let InputFile::Local(file) = note.voice_note else {
            panic!("expected a local file");
        };
        assert_eq!(file.path, "/tmp/voice.ogg");
        assert_eq!(note.duration, 7);
        assert_eq!(decode_waveform(&note.waveform), clip.waveform);
        assert!(note.caption.is_none());
    }

    #[test]
    fn the_timer_counts_whole_seconds() {
        assert_eq!(
            elapsed_label(std::time::Duration::from_millis(7_900)),
            "0:07"
        );
        assert_eq!(elapsed_label(std::time::Duration::from_secs(65)), "1:05");
    }
}
