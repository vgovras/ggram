//! Microphone recording to an Ogg Opus file for voice messages (GStreamer).
//!
//! The pipeline's bus is watched on the main loop: stopping sends EOS and the end arrives as a
//! bus message, so nothing waits on the main thread.

use gettextrs::gettext;
use std::path::PathBuf;
use std::time::Duration;

use gstreamer as gst;
use gstreamer::prelude::*;
use relm4::gtk::glib;

/// Samples of a voice message's waveform.
pub const WAVEFORM_SAMPLES: usize = 100;
/// Largest sample value: waveforms are 5-bit.
pub const MAX_SAMPLE: u8 = 31;

/// Source elements in order of preference: PulseAudio, then autodetection, then PipeWire.
const SOURCES: [&str; 3] = ["pulsesrc", "autoaudiosrc", "pipewiresrc"];

#[derive(Debug)]
pub enum Event {
    /// A meter reading and the time recorded so far.
    Level {
        level: u8,
        elapsed: Duration,
    },
    /// The file is complete after `stop`.
    Done(Clip),
    Failed(String),
}

/// A finished recording: the Ogg Opus file, its length in whole seconds and the waveform.
#[derive(Debug)]
pub struct Clip {
    pub path: PathBuf,
    pub seconds: i32,
    pub waveform: Vec<u8>,
}

/// A recording in progress. Dropping it stops the pipeline; `cancel` also deletes the file.
pub struct Recorder {
    pipeline: gst::Pipeline,
    path: PathBuf,
    _watch: gst::bus::BusWatchGuard,
}

impl Recorder {
    /// Starts recording; `on_event` gets the meter readings and the end, on the main loop.
    pub fn start(on_event: impl Fn(Event) + 'static) -> Result<Self, String> {
        gst::init().map_err(|error| error.to_string())?;
        let path = voice_file()?;
        let location = path.to_string_lossy().into_owned();

        let sink = make("filesink")?;
        sink.set_property("location", &location);
        let elements = [
            source()?,
            make("audioconvert")?,
            make("audioresample")?,
            make("level")?,
            make("opusenc")?,
            make("oggmux")?,
            sink,
        ];
        let pipeline = gst::Pipeline::new();
        pipeline
            .add_many(&elements)
            .map_err(|error| error.to_string())?;
        gst::Element::link_many(&elements).map_err(|error| error.to_string())?;

        let bus = pipeline
            .bus()
            .ok_or_else(|| gettext("The recording pipeline has no bus"))?;
        let watch = watch_bus(&bus, path.clone(), on_event).map_err(|error| error.to_string())?;
        let recorder = Self {
            pipeline,
            path,
            _watch: watch,
        };
        // On failure `recorder` drops and sets the pipeline to Null.
        recorder
            .pipeline
            .set_state(gst::State::Playing)
            .map_err(|_| gettext("Could not start recording"))?;
        Ok(recorder)
    }

    /// Ends the recording: EOS runs through the pipeline and `Event::Done` follows once the
    /// file is complete. Returns false when the pipeline can't take the end of stream.
    pub fn stop(&self) -> bool {
        self.pipeline.send_event(gst::event::Eos::new())
    }

    /// Discards the recording and its file.
    pub fn cancel(self) {
        let path = self.path.clone();
        drop(self);
        let _ = std::fs::remove_file(path);
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        let _ = self.pipeline.set_state(gst::State::Null);
    }
}

fn watch_bus(
    bus: &gst::Bus,
    path: PathBuf,
    on_event: impl Fn(Event) + 'static,
) -> Result<gst::bus::BusWatchGuard, glib::BoolError> {
    let mut levels = Vec::new();
    let mut elapsed = Duration::ZERO;
    bus.add_watch_local(move |_, message| {
        let event = match message.view() {
            gst::MessageView::Element(_) => {
                let Some(structure) = message.structure().filter(|s| s.has_name("level")) else {
                    return glib::ControlFlow::Continue;
                };
                let Some((level, time)) = reading(structure) else {
                    return glib::ControlFlow::Continue;
                };
                levels.push(level);
                elapsed = time;
                Event::Level {
                    level,
                    elapsed: time,
                }
            }
            gst::MessageView::Eos(_) => {
                on_event(Event::Done(Clip {
                    path: path.clone(),
                    seconds: i32::try_from(elapsed.as_secs()).unwrap_or(i32::MAX),
                    waveform: resample(&levels, WAVEFORM_SAMPLES),
                }));
                return glib::ControlFlow::Break;
            }
            gst::MessageView::Error(error) => {
                on_event(Event::Failed(error.error().to_string()));
                return glib::ControlFlow::Break;
            }
            _ => return glib::ControlFlow::Continue,
        };
        on_event(event);
        glib::ControlFlow::Continue
    })
}

/// The loudest channel of a `level` message and its end time.
fn reading(structure: &gst::StructureRef) -> Option<(u8, Duration)> {
    let end = structure.get::<gst::ClockTime>("endtime").ok()?;
    let rms = structure.get::<glib::ValueArray>("rms").ok()?;
    let loudest = rms
        .iter()
        .filter_map(|channel| channel.get::<f64>().ok())
        .fold(f64::NEG_INFINITY, f64::max);
    Some((level_of(loudest), Duration::from_nanos(end.nseconds())))
}

fn make(name: &str) -> Result<gst::Element, String> {
    gst::ElementFactory::make(name)
        .build()
        .map_err(|error| format!("{name}: {error}"))
}

fn source() -> Result<gst::Element, String> {
    SOURCES
        .iter()
        .find_map(|name| make(name).ok())
        .ok_or_else(|| gettext("No microphone found"))
}

fn voice_file() -> Result<PathBuf, String> {
    let directory = glib::user_cache_dir().join("ggram");
    std::fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
    Ok(directory.join(format!("voice-{}.ogg", glib::real_time())))
}

/// A meter reading in dB (-60 is silent, 0 full scale) as a 5-bit sample.
pub fn level_of(decibels: f64) -> u8 {
    let fraction = ((decibels + 60.0) / 60.0).clamp(0.0, 1.0);
    (fraction * f64::from(MAX_SAMPLE)).round() as u8
}

/// `count` samples, each the loudest of its share of `levels`; a short recording repeats
/// its readings. Silence when there are no readings.
pub fn resample(levels: &[u8], count: usize) -> Vec<u8> {
    if levels.is_empty() {
        return vec![0; count];
    }
    (0..count)
        .map(|index| {
            let start = index * levels.len() / count;
            let end = ((index + 1) * levels.len() / count)
                .max(start + 1)
                .min(levels.len());
            levels[start..end].iter().copied().max().unwrap_or(0)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{WAVEFORM_SAMPLES, level_of, resample};

    #[test]
    fn meter_maps_decibels_to_five_bits() {
        assert_eq!(level_of(0.0), 31);
        assert_eq!(level_of(-60.0), 0);
        assert_eq!(level_of(-200.0), 0);
        assert_eq!(level_of(f64::NEG_INFINITY), 0);
        assert_eq!(level_of(-30.0), 16);
    }

    #[test]
    fn waveform_keeps_the_loudest_reading_of_each_share() {
        let mut levels = vec![0; 200];
        levels[150] = 9;
        levels[199] = 4;
        let waveform = resample(&levels, WAVEFORM_SAMPLES);
        assert_eq!(waveform.len(), WAVEFORM_SAMPLES);
        assert_eq!(waveform[75], 9);
        assert_eq!(waveform[99], 4);
        assert_eq!(waveform.iter().filter(|&&sample| sample > 0).count(), 2);
    }

    #[test]
    fn a_short_recording_still_gives_a_full_waveform() {
        let waveform = resample(&[3, 7], WAVEFORM_SAMPLES);
        assert_eq!(waveform.len(), WAVEFORM_SAMPLES);
        assert_eq!(waveform[0], 3);
        assert_eq!(waveform[WAVEFORM_SAMPLES - 1], 7);
        assert_eq!(resample(&[], 4), vec![0; 4]);
    }
}
