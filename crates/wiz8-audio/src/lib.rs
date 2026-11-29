use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink, Source};
use std::io::Cursor;
use wiz8_vfs::Wiz8Vfs;

/// Audio engine wrapping `rodio` for Wizardry 8 MP3 music tracks and WAV sound effects.
pub struct AudioEngine {
    _stream: Option<OutputStream>,
    handle: Option<OutputStreamHandle>,
    music_sink: Option<Sink>,
    muted: bool,
    volume: f32,
    current_track: Option<String>,
}

impl AudioEngine {
    pub fn new() -> Self {
        match OutputStream::try_default() {
            Ok((stream, handle)) => {
                log::info!("Audio output initialized (rodio)");
                Self {
                    _stream: Some(stream),
                    handle: Some(handle),
                    music_sink: None,
                    muted: false,
                    volume: 0.45,
                    current_track: None,
                }
            }
            Err(e) => {
                log::warn!("Audio output unavailable ({e}); continuing muted");
                Self {
                    _stream: None,
                    handle: None,
                    music_sink: None,
                    muted: true,
                    volume: 0.0,
                    current_track: None,
                }
            }
        }
    }

    pub fn play_music_from_vfs(&mut self, vfs: &Wiz8Vfs, virtual_path: &str) {
        if self.current_track.as_deref() == Some(virtual_path) {
            return;
        }
        let Some(handle) = &self.handle else {
            return;
        };
        let bytes = match vfs.read(virtual_path) {
            Ok(b) => b,
            Err(e) => {
                log::warn!("Could not load music '{virtual_path}': {e}");
                return;
            }
        };
        let decoder = match Decoder::new(Cursor::new(bytes)) {
            Ok(d) => d.repeat_infinite(),
            Err(e) => {
                log::warn!("Could not decode music '{virtual_path}': {e}");
                return;
            }
        };
        if let Some(old) = self.music_sink.take() {
            old.stop();
        }
        match Sink::try_new(handle) {
            Ok(sink) => {
                sink.set_volume(if self.muted { 0.0 } else { self.volume });
                sink.append(decoder);
                self.music_sink = Some(sink);
                self.current_track = Some(virtual_path.to_string());
                log::info!("Playing music: {virtual_path}");
            }
            Err(e) => log::warn!("Could not create music sink: {e}"),
        }
    }

    pub fn play_sfx_from_vfs(&self, vfs: &Wiz8Vfs, virtual_path: &str) {
        if self.muted {
            return;
        }
        let Some(handle) = &self.handle else {
            return;
        };
        let Ok(bytes) = vfs.read(virtual_path) else {
            return;
        };
        let Ok(decoder) = Decoder::new(Cursor::new(bytes)) else {
            return;
        };
        if let Ok(sink) = Sink::try_new(handle) {
            sink.set_volume(self.volume);
            sink.append(decoder);
            sink.detach();
        }
    }

    pub fn toggle_mute(&mut self) -> bool {
        self.muted = !self.muted;
        if let Some(sink) = &self.music_sink {
            sink.set_volume(if self.muted { 0.0 } else { self.volume });
        }
        self.muted
    }

    pub fn is_muted(&self) -> bool {
        self.muted
    }
}

impl Default for AudioEngine {
    fn default() -> Self {
        Self::new()
    }
}

/// Maps a Wizardry 8 level VFS key (e.g. `LEVELS/MONASTERY/MONASTERY1.PVL`) to a fitting MP3 track.
pub fn music_for_level(level_key: &str) -> &'static str {
    let u = level_key.to_ascii_uppercase();
    if u.contains("ARNIKA") && !u.contains("ROAD") && !u.contains("STARTER") && !u.contains("TRYNTON") {
        "Data/Music/Arnika Theme.mp3"
    } else if u.contains("TRYNNIE") {
        "Data/Music/Trynton.mp3"
    } else if u.contains("RAPAX") || u.contains("RIFT") {
        "Data/Music/Rapax.mp3"
    } else if u.contains("CAMP") {
        "Data/Music/Umpani.mp3"
    } else if u.contains("MARTEN") {
        "Data/Music/T-Rang.mp3"
    } else if u.contains("CIRCLE") || u.contains("ASCENSION") {
        "Data/Music/Cosmic Circle.mp3"
    } else if u.contains("CONNECTIVE") || u.contains("SWAMP") || u.contains("BAYJIN") || u.contains("MOUNTAINPASS") {
        "Data/Music/Outdoor Area.mp3"
    } else {
        "Data/Music/Outdoor 2.mp3"
    }
}
