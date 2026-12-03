//! Native macOS Apple Music controller via JXA (`osascript -l JavaScript`).
//!
//! Runs polling and commands on a dedicated background thread so the 60 fps GPU deck
//! and spectrum visualizer never block.

use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlayState {
    Playing,
    Paused,
    #[default]
    Stopped,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

impl RepeatMode {
    pub fn as_jxa(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::All => "all",
            Self::One => "one",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlaylistTrack {
    pub id: i64,
    pub index: usize,
    pub title: String,
    pub artist: String,
    pub duration: f64,
    pub current: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MusicSnapshot {
    pub running: bool,
    pub state: PlayState,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration: f64,
    pub position: f64,
    pub bitrate: u32,
    pub sample_rate_khz: u32,
    pub volume: u8,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub playlist_name: String,
    pub tracks: Vec<PlaylistTrack>,
}

impl Default for MusicSnapshot {
    fn default() -> Self {
        Self::demo()
    }
}

impl MusicSnapshot {
    /// Deterministic sample track & playlist used for headless renders, tests, and initial frame.
    pub fn demo() -> Self {
        Self {
            running: true,
            state: PlayState::Playing,
            title: "Dlareme".into(),
            artist: "Don Glori".into(),
            album: "Welcome".into(),
            duration: 367.1,
            position: 231.8,
            bitrate: 256,
            sample_rate_khz: 48,
            volume: 82,
            shuffle: false,
            repeat: RepeatMode::Off,
            playlist_name: "Apple Music".into(),
            tracks: vec![
                PlaylistTrack {
                    id: 1,
                    index: 1,
                    title: "Dlareme".into(),
                    artist: "Don Glori".into(),
                    duration: 367.0,
                    current: true,
                },
                PlaylistTrack {
                    id: 2,
                    index: 2,
                    title: "W.A.M. (Winamp Llama Whippin' Mix)".into(),
                    artist: "DJ Mike Llama".into(),
                    duration: 5.0,
                    current: false,
                },
                PlaylistTrack {
                    id: 3,
                    index: 3,
                    title: "Midnight City".into(),
                    artist: "M83".into(),
                    duration: 243.0,
                    current: false,
                },
                PlaylistTrack {
                    id: 4,
                    index: 4,
                    title: "Veridis Quo".into(),
                    artist: "Daft Punk".into(),
                    duration: 345.0,
                    current: false,
                },
                PlaylistTrack {
                    id: 5,
                    index: 5,
                    title: "Windowlicker".into(),
                    artist: "Aphex Twin".into(),
                    duration: 367.0,
                    current: false,
                },
                PlaylistTrack {
                    id: 6,
                    index: 6,
                    title: "Teardrop".into(),
                    artist: "Massive Attack".into(),
                    duration: 330.0,
                    current: false,
                },
            ],
        }
    }

    pub fn marquee_string(&self) -> String {
        if !self.running {
            return "1. APPLE MUSIC STANDBY - PRESS PLAY TO LAUNCH  ***  ".into();
        }
        if self.title.is_empty() {
            return "1. APPLE MUSIC READY - SELECT A TRACK  ***  ".into();
        }
        let mins = (self.duration as u64) / 60;
        let secs = (self.duration as u64) % 60;
        if self.artist.is_empty() {
            format!("1. {} ({}:{:02})  ***  ", self.title, mins, secs)
        } else {
            format!("1. {} - {} ({}:{:02})  ***  ", self.artist, self.title, mins, secs)
        }
    }
}

#[derive(Clone, Debug)]
pub enum MusicCommand {
    Play,
    Pause,
    PlayPause,
    Stop,
    Next,
    Prev,
    Seek(f64),
    SetVolume(u8),
    SetShuffle(bool),
    SetRepeat(RepeatMode),
    PlayTrackId(i64),
    Refresh,
}

#[derive(Clone)]
pub struct AppleMusicClient {
    tx: Option<mpsc::Sender<MusicCommand>>,
}

impl Default for AppleMusicClient {
    fn default() -> Self {
        Self { tx: None }
    }
}

impl AppleMusicClient {
    pub fn disconnected() -> Self {
        Self { tx: None }
    }

    /// Spawn the background Apple Music poller + command executor thread.
    pub fn spawn(on_snapshot: impl Fn(MusicSnapshot) + Send + 'static) -> Self {
        let (tx, rx) = mpsc::channel::<MusicCommand>();
        thread::Builder::new()
            .name("apple-music-bridge".into())
            .spawn(move || {
                let mut tick = 0u64;
                let mut cached_tracks: Vec<PlaylistTrack> = Vec::new();
                let mut cached_pl = String::from("Apple Music");

                // Initial immediate read
                if let Some((pl, tr)) = query_playlist_jxa() {
                    cached_pl = pl;
                    cached_tracks = tr;
                }
                if let Some(mut snap) = query_state_jxa() {
                    attach_tracks(&mut snap, &cached_pl, &cached_tracks);
                    on_snapshot(snap);
                }

                loop {
                    // Drain any queued commands immediately, waiting at most 550ms between polls
                    match rx.recv_timeout(Duration::from_millis(550)) {
                        Ok(cmd) => {
                            execute_command(&cmd);
                            while let Ok(next_cmd) = rx.try_recv() {
                                execute_command(&next_cmd);
                            }
                            if let Some(mut snap) = query_state_jxa() {
                                attach_tracks(&mut snap, &cached_pl, &cached_tracks);
                                on_snapshot(snap);
                            }
                        }
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            tick = tick.wrapping_add(1);
                            if tick % 12 == 0
                                && let Some((pl, tr)) = query_playlist_jxa()
                            {
                                cached_pl = pl;
                                cached_tracks = tr;
                            }
                            if let Some(mut snap) = query_state_jxa() {
                                attach_tracks(&mut snap, &cached_pl, &cached_tracks);
                                on_snapshot(snap);
                            }
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                }
            })
            .ok();

        Self { tx: Some(tx) }
    }

    pub fn send(&self, cmd: MusicCommand) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(cmd);
        }
    }
}

fn attach_tracks(snap: &mut MusicSnapshot, pl_name: &str, cached: &[PlaylistTrack]) {
    snap.playlist_name = pl_name.to_owned();
    let mut tracks = cached.to_vec();
    let mut matched = false;
    for t in &mut tracks {
        t.current = !snap.title.is_empty() && t.title == snap.title && t.artist == snap.artist;
        if t.current {
            matched = true;
        }
    }
    if !matched && !snap.title.is_empty() {
        tracks.insert(
            0,
            PlaylistTrack {
                id: -1,
                index: 1,
                title: snap.title.clone(),
                artist: snap.artist.clone(),
                duration: snap.duration,
                current: true,
            },
        );
        for (i, t) in tracks.iter_mut().enumerate() {
            t.index = i + 1;
        }
    }
    snap.tracks = tracks;
}

fn run_jxa(script: &str) -> Option<String> {
    let out = Command::new("osascript")
        .arg("-l")
        .arg("JavaScript")
        .arg("-e")
        .arg(script)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

fn execute_command(cmd: &MusicCommand) {
    let script = match cmd {
        MusicCommand::Play => r#"Application("Music").play()"#.to_owned(),
        MusicCommand::Pause => r#"Application("Music").pause()"#.to_owned(),
        MusicCommand::PlayPause => r#"Application("Music").playpause()"#.to_owned(),
        MusicCommand::Stop => r#"Application("Music").stop()"#.to_owned(),
        MusicCommand::Next => r#"Application("Music").nextTrack()"#.to_owned(),
        MusicCommand::Prev => r#"Application("Music").previousTrack()"#.to_owned(),
        MusicCommand::Seek(secs) => format!(
            r#"const m = Application("Music"); try {{ m.playerPosition = {:.2}; }} catch(e) {{}}"#,
            secs.max(0.0)
        ),
        MusicCommand::SetVolume(vol) => format!(
            r#"const m = Application("Music"); try {{ m.soundVolume = {}; }} catch(e) {{}}"#,
            (*vol).min(100)
        ),
        MusicCommand::SetShuffle(on) => format!(
            r#"const m = Application("Music"); try {{ m.shuffleEnabled = {}; }} catch(e) {{}}"#,
            if *on { "true" } else { "false" }
        ),
        MusicCommand::SetRepeat(mode) => format!(
            r#"const m = Application("Music"); try {{ m.songRepeat = "{}"; }} catch(e) {{}}"#,
            mode.as_jxa()
        ),
        MusicCommand::PlayTrackId(id) => {
            if *id <= 0 {
                return;
            }
            format!(
                r#"const m = Application("Music"); try {{ m.tracks.whose({{ databaseID: {} }})[0].play(); }} catch(e) {{}}"#,
                id
            )
        }
        MusicCommand::Refresh => return,
    };
    let _ = run_jxa(&script);
}

#[derive(Deserialize)]
struct RawJxaState {
    running: bool,
    #[serde(default)]
    state: String,
    #[serde(default)]
    vol: f64,
    #[serde(default)]
    shuffle: bool,
    #[serde(default)]
    repeat: String,
    #[serde(default)]
    pos: f64,
    #[serde(default)]
    duration: f64,
    #[serde(default)]
    bitrate: u32,
    #[serde(default)]
    sample_rate: u32,
    #[serde(default)]
    title: String,
    #[serde(default)]
    artist: String,
    #[serde(default)]
    album: String,
}

fn query_state_jxa() -> Option<MusicSnapshot> {
    const SCRIPT: &str = r#"
const se = Application("System Events");
if (!se.processes.byName("Music").exists()) {
  JSON.stringify({ running: false });
} else {
  const m = Application("Music");
  let state = "stopped", vol = 75, shuffle = false, repeat = "off", pos = 0;
  try { state = String(m.playerState()); } catch(e) {}
  try { vol = Number(m.soundVolume()); } catch(e) {}
  try { shuffle = Boolean(m.shuffleEnabled()); } catch(e) {}
  try { repeat = String(m.songRepeat()); } catch(e) {}
  try { pos = Number(m.playerPosition()) || 0; } catch(e) {}
  let title = "", artist = "", album = "", duration = 0, bitrate = 256, sample_rate = 44100;
  try {
    const t = m.currentTrack;
    title = String(t.name() || "");
    artist = String(t.artist() || "");
    album = String(t.album() || "");
    duration = Number(t.duration()) || 0;
    try { bitrate = Number(t.bitRate()) || 256; } catch(e) {}
    try { sample_rate = Number(t.sampleRate()) || 44100; } catch(e) {}
  } catch(e) {}
  JSON.stringify({ running: true, state, vol, shuffle, repeat, pos, duration, bitrate, sample_rate, title, artist, album });
}
"#;
    let raw_str = run_jxa(SCRIPT)?;
    let raw: RawJxaState = serde_json::from_str(&raw_str).ok()?;
    if !raw.running {
        return Some(MusicSnapshot {
            running: false,
            state: PlayState::Stopped,
            title: String::new(),
            artist: String::new(),
            album: String::new(),
            duration: 0.0,
            position: 0.0,
            bitrate: 256,
            sample_rate_khz: 44,
            volume: 80,
            shuffle: false,
            repeat: RepeatMode::Off,
            playlist_name: "Apple Music".into(),
            tracks: Vec::new(),
        });
    }
    let state = match raw.state.to_ascii_lowercase().as_str() {
        "playing" => PlayState::Playing,
        "paused" => PlayState::Paused,
        _ => PlayState::Stopped,
    };
    let repeat = match raw.repeat.to_ascii_lowercase().as_str() {
        "all" => RepeatMode::All,
        "one" => RepeatMode::One,
        _ => RepeatMode::Off,
    };
    let khz = if raw.sample_rate >= 1000 {
        raw.sample_rate / 1000
    } else {
        44
    };
    Some(MusicSnapshot {
        running: true,
        state,
        title: raw.title,
        artist: raw.artist,
        album: raw.album,
        duration: raw.duration.max(0.0),
        position: raw.pos.max(0.0),
        bitrate: if raw.bitrate == 0 { 256 } else { raw.bitrate },
        sample_rate_khz: khz,
        volume: raw.vol.round().clamp(0.0, 100.0) as u8,
        shuffle: raw.shuffle,
        repeat,
        playlist_name: "Apple Music".into(),
        tracks: Vec::new(),
    })
}

#[derive(Deserialize)]
struct RawPlaylist {
    playlist: String,
    tracks: Vec<PlaylistTrack>,
}

fn query_playlist_jxa() -> Option<(String, Vec<PlaylistTrack>)> {
    const SCRIPT: &str = r#"
const se = Application("System Events");
if (!se.processes.byName("Music").exists()) {
  JSON.stringify({ playlist: "Apple Music", tracks: [] });
} else {
  const m = Application("Music");
  let plName = "Library", tracks = [];
  try {
    let list = [];
    try {
      const pl = m.currentPlaylist;
      plName = String(pl.name() || "Library");
      list = pl.tracks();
    } catch(e) {}
    if (!list || list.length === 0) {
      try {
        const lib = m.libraryPlaylists[0];
        plName = String(lib.name() || "Library");
        list = lib.tracks();
      } catch(e) {}
    }
    const curId = (() => { try { return Number(m.currentTrack.databaseID()); } catch(e) { return -1; } })();
    const n = Math.min(list.length, 200);
    for (let i = 0; i < n; i++) {
      const tr = list[i];
      tracks.push({
        id: Number(tr.databaseID()),
        index: i + 1,
        title: String(tr.name() || ""),
        artist: String(tr.artist() || ""),
        duration: Number(tr.duration()) || 0,
        current: Number(tr.databaseID()) === curId
      });
    }
  } catch(e) {}
  JSON.stringify({ playlist: plName, tracks });
}
"#;
    let raw_str = run_jxa(SCRIPT)?;
    let parsed: RawPlaylist = serde_json::from_str(&raw_str).ok()?;
    Some((parsed.playlist, parsed.tracks))
}

/// Native macOS Open File sheet for selecting a `.wsz` / `.zip` Winamp skin.
pub fn pick_wsz_file_macos() -> Option<PathBuf> {
    let out = Command::new("osascript")
        .arg("-e")
        .arg(r#"POSIX path of (choose file with prompt "Choose a Winamp Classic Skin (.wsz)" of type {"wsz", "zip"})"#)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    if s.is_empty() {
        None
    } else {
        Some(PathBuf::from(s))
    }
}
