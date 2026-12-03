//! Classic Winamp 2.x for macOS Apple Music — powered by `ui-sdk-core`, `ui-sdk-rune`,
//! `ui-sdk-mcp`, and `anomalyco/rune`.
//!
//! - Pixel-accurate `275×116` Winamp 2.x main deck (`2×` Double Size default, toggleable via `D`)
//! - Real `.wsz` ZIP skin loader (drag & drop any `.wsz` onto the window, click Eject `⏏`, or `--skin`)
//! - Live Apple Music controller (Play/Pause/Stop/Next/Prev, Seek, Volume, Shuffle, Repeat, Playlist)
//! - Collapsible 10-band Equalizer (`EQ`) and Playlist (`PL`) drawers tinted by the active skin
//! - Embedded Streamable HTTP MCP server on `http://127.0.0.1:7745/mcp`

#![forbid(unsafe_code)]

mod apple_music;
mod skin;

use std::path::PathBuf;
use std::rc::Rc;

use rune::tok::TextStyle;
use rune::{
    Align, App, AppSpec, Color, Cx, DisplayTarget, El, ImageFilter, OverlayPlacement, Phase,
    ScreenEdge, ScrollSpec, SharedWindowSpec, Tx, col, el, row, text,
};
use serde_json::{Value, json};
use ui_sdk_core::agent::{AgentAction, AgentError, AgentSchema, AgentSnapshot};
use ui_sdk_core::behaviors::{RovingFocus, RovingItem, RovingOutcome, RovingState, Typeahead, TypeaheadState};
use ui_sdk_core::change::{Change, ChangeLog, ChangeOutcome, ChangePolicy, Source};
use ui_sdk_core::effect::{Effects, UiEffect};
use ui_sdk_core::primitives::{
    EnvPicker, PickerItem, PickerOptions, PickerState, ScrubSlider, SliderAction, SliderOptions,
    SliderState, SwitchAction, SwitchOptions, SwitchState, ToggleSwitch,
};
use ui_sdk_core::slot::Slot;
use ui_sdk_core::{Primitive, StepOutput};
use ui_sdk_mcp::{McpConfig, McpTarget, StageResult};
use ui_sdk_rune::agent::{ActStep, AgentBridge, BatchActResult};
use ui_sdk_rune::{
    OverlayLayer, SdkHost, apply_effects, apply_slot, dispatch_copy, root_with_layer,
    translate_key,
};

use crate::apple_music::{
    AppleMusicClient, MusicCommand, MusicSnapshot, PlayState, RepeatMode, pick_wsz_file_macos,
};
use crate::skin::{AMBER_THEME, VisMode, WinampSkin};

const BUILTIN_SKINS: &[PickerItem<'static>] = &[
    PickerItem::new("base", "Winamp 2.91 (Original)", "Bundled .wsz · Nullsoft Classic"),
    PickerItem::new("classified", "Winamp5 Classified v5.5", "Bundled .wsz · Webamp Museum"),
    PickerItem::new("ampboy", "AMPBOY v2.0", "Bundled .wsz · Game Boy DMG"),
    PickerItem::new("mechanical", "MechanicalMein", "Bundled .wsz · Industrial Steel"),
    PickerItem::new("mountaindew", "Mountain Dew", "Bundled .wsz · Extreme Citrus"),
    PickerItem::new("obsidian", "Obsidian Metal", "Built-in · dark titanium"),
    PickerItem::new("amber", "Amber Hi-Fi Deck", "Built-in · warm Nixie"),
];

const EQ_LABELS: [&str; 10] = [
    "60", "170", "310", "600", "1K", "3K", "6K", "12K", "14K", "16K",
];

// ─── Transport Primitive (ui-sdk-core::Primitive) ──────────────────────────────

#[derive(Clone, Debug, Default)]
pub struct TransportState {
    pub play_state: PlayState,
    pub pressed_button: Option<usize>,
}

#[derive(Clone, Debug)]
pub enum TransportAction {
    Prev,
    Play,
    Pause,
    PlayPause,
    Stop,
    Next,
}

#[derive(Clone, Copy, Debug)]
pub struct TransportOptions {
    pub policy: ChangePolicy,
}

pub struct WinampTransport;

impl Primitive for WinampTransport {
    const NAME: &'static str = "winamp-transport";
    type State = TransportState;
    type Options<'a> = TransportOptions;
    type Action = TransportAction;
    type Value = String;
    type Reason = &'static str;
    type Slots<'a> = ();

    fn step(
        state: &mut Self::State,
        opts: &Self::Options<'_>,
        action: Self::Action,
        source: Source,
    ) -> StepOutput<Self::Value, Self::Reason> {
        let prev = format!("{:?}", state.play_state).to_ascii_lowercase();
        let (next_state, label) = match action {
            TransportAction::Play => (PlayState::Playing, "play"),
            TransportAction::Pause => (PlayState::Paused, "pause"),
            TransportAction::PlayPause => (
                if state.play_state == PlayState::Playing {
                    PlayState::Paused
                } else {
                    PlayState::Playing
                },
                "playpause",
            ),
            TransportAction::Stop => (PlayState::Stopped, "stop"),
            TransportAction::Next => (PlayState::Playing, "next"),
            TransportAction::Prev => (PlayState::Playing, "prev"),
        };
        let change = Change::new(prev, label.to_owned(), label, source);
        if let Err(by) = opts.policy.check(source) {
            return StepOutput {
                effects: Effects::none(),
                change: ChangeOutcome::Blocked { change, by },
                consumed: true,
            };
        }
        state.play_state = next_state;
        StepOutput {
            effects: Effects::one(UiEffect::AnnouncePolite(format!("Winamp: {label}"))),
            change: ChangeOutcome::Accepted(change),
            consumed: true,
        }
    }

    fn slots<'a>(_state: &'a Self::State, _opts: &Self::Options<'a>) -> Self::Slots<'a> {}

    fn agent_schema(state: &Self::State, _opts: &Self::Options<'_>) -> AgentSchema {
        AgentSchema::new("playback", Self::NAME, "Playback")
            .value(format!("{:?}", state.play_state).to_ascii_lowercase())
            .action(AgentAction::new("play"))
            .action(AgentAction::new("pause"))
            .action(AgentAction::new("playpause"))
            .action(AgentAction::new("stop"))
            .action(AgentAction::new("next"))
            .action(AgentAction::new("prev"))
    }

    fn agent_invoke(
        id: &str,
        action: &str,
        _args: &[Value],
    ) -> Result<Self::Action, AgentError> {
        match action {
            "play" => Ok(TransportAction::Play),
            "pause" => Ok(TransportAction::Pause),
            "playpause" | "toggle" => Ok(TransportAction::PlayPause),
            "stop" => Ok(TransportAction::Stop),
            "next" => Ok(TransportAction::Next),
            "prev" | "previous" => Ok(TransportAction::Prev),
            _ => Err(AgentError::UnknownAction {
                component: id.to_owned(),
                action: action.to_owned(),
            }),
        }
    }
}

// ─── Main App State ────────────────────────────────────────────────────────────

pub struct WinampState {
    pub skin: WinampSkin,
    pub demo_skins: Vec<WinampSkin>,
    pub skin_picker: PickerState,
    pub custom_skin_notice: Option<String>,
    pub double_size: SwitchState,
    pub show_remaining: bool,
    pub vis_mode: VisMode,
    pub bars: [f32; 19],
    pub peaks: [f32; 19],
    pub anim_time: f64,
    pub last_poll_clock: f64,
    pub marquee_px: i32,
    pub drop_hover: bool,

    pub music: MusicSnapshot,
    pub client: AppleMusicClient,
    pub transport: TransportState,
    pub seek: SliderState,
    pub volume: SliderState,
    pub balance: SliderState,
    pub shuffle: SwitchState,
    pub repeat: SwitchState,
    pub eq_open: SwitchState,
    pub pl_open: SwitchState,
    pub eq_on: SwitchState,
    pub eq_bands: [SliderState; 10],
    pub pl_roving: RovingState,
    pub pl_typeahead: TypeaheadState,

    pub log: ChangeLog,
    pub announcement: String,
    pub mcp_online: bool,
    pub mcp_requests: u64,
}

impl Default for WinampState {
    fn default() -> Self {
        let music = MusicSnapshot::demo();
        let initial_bars = demo_bars(2.4);
        let initial_peaks = initial_bars.map(|b| (b + 0.14).min(1.0));
        Self {
            skin: WinampSkin::builtin("base"),
            demo_skins: Vec::new(),
            skin_picker: PickerState::new("base"),
            custom_skin_notice: None,
            double_size: SwitchState::new(true),
            show_remaining: false,
            vis_mode: VisMode::Spectrum,
            bars: initial_bars,
            peaks: initial_peaks,
            anim_time: 2.4,
            last_poll_clock: 0.0,
            marquee_px: 0,
            drop_hover: false,

            transport: TransportState {
                play_state: music.state,
                pressed_button: None,
            },
            seek: SliderState::new(music.position),
            volume: SliderState::new(f64::from(music.volume)),
            balance: SliderState::new(0.0),
            shuffle: SwitchState::new(music.shuffle),
            repeat: SwitchState::new(music.repeat != RepeatMode::Off),
            eq_open: SwitchState::new(false),
            pl_open: SwitchState::new(true),
            eq_on: SwitchState::new(true),
            eq_bands: [
                SliderState::new(4.0),
                SliderState::new(3.0),
                SliderState::new(1.5),
                SliderState::new(0.0),
                SliderState::new(-1.0),
                SliderState::new(0.5),
                SliderState::new(2.5),
                SliderState::new(4.0),
                SliderState::new(4.5),
                SliderState::new(3.0),
            ],
            pl_roving: RovingState {
                active: Some("1".into()),
            },
            pl_typeahead: TypeaheadState::default(),
            music,
            client: AppleMusicClient::disconnected(),

            log: ChangeLog::with_capacity(20),
            announcement: "Winamp Classic for Apple Music".into(),
            mcp_online: false,
            mcp_requests: 0,
        }
    }
}

impl WinampState {
    pub fn apply_music_snapshot(&mut self, snap: MusicSnapshot) {
        if !self.seek.is_scrubbing() {
            self.seek = SliderState::new(snap.position);
        }
        if !self.volume.is_scrubbing() {
            self.volume = SliderState::new(f64::from(snap.volume));
        }
        self.shuffle.checked = snap.shuffle;
        self.repeat.checked = snap.repeat != RepeatMode::Off;
        self.transport.play_state = snap.state;
        self.music = snap;
    }

    pub fn load_builtin_skin(&mut self, id: &str) {
        self.skin = WinampSkin::builtin(id);
        self.skin_picker.value = id.to_owned();
        self.custom_skin_notice = None;
        self.announcement = format!("Skin switched to {}", self.skin.name);
    }

    pub fn load_wsz_path(&mut self, path: PathBuf) {
        match WinampSkin::from_wsz_path(&path) {
            Ok(loaded) => {
                self.announcement = format!("Loaded .wsz skin: {}", loaded.name);
                self.custom_skin_notice = Some(loaded.name.clone());
                self.skin = loaded;
            }
            Err(err) => {
                self.announcement = format!("Skin error: {err}");
            }
        }
    }

    pub fn send_transport(&mut self, action: TransportAction) {
        let cmd = match action {
            TransportAction::Prev => MusicCommand::Prev,
            TransportAction::Play => MusicCommand::Play,
            TransportAction::Pause => MusicCommand::Pause,
            TransportAction::PlayPause => MusicCommand::PlayPause,
            TransportAction::Stop => MusicCommand::Stop,
            TransportAction::Next => MusicCommand::Next,
        };
        self.client.send(cmd);
    }

    pub fn sync_from_primitives(&mut self) {
        // Sync built-in skin if EnvPicker changed it
        if self.skin_picker.value != self.skin.id
            && BUILTIN_SKINS.iter().any(|i| i.key == self.skin_picker.value)
        {
            self.skin = WinampSkin::builtin(&self.skin_picker.value);
            self.custom_skin_notice = None;
        }
    }
}

impl SdkHost for WinampState {
    fn change_log_mut(&mut self) -> &mut ChangeLog {
        &mut self.log
    }

    fn set_announcement(&mut self, msg: String) {
        self.announcement = msg;
    }
}

fn demo_bars(t: f64) -> [f32; 19] {
    std::array::from_fn(|i| {
        let f = i as f64;
        let bass_weight = (1.0 - f / 24.0).max(0.28);
        let wave = 0.50
            + 0.32 * (t * (3.1 + f * 0.43) + f * 0.7).sin()
            + 0.18 * (t * (7.3 - f * 0.21) + f * 1.4).cos();
        (wave * bass_weight).clamp(0.08, 0.98) as f32
    })
}

fn step_poll(s: &mut WinampState, now: f64, tx: &mut Tx) -> bool {
    let dt = (now - s.last_poll_clock).clamp(0.0, 0.1);
    s.last_poll_clock = now;

    if s.transport.play_state != PlayState::Playing {
        // Gently decay peaks to rest, then stop waking (zero CPU at rest!)
        let mut moving = false;
        for i in 0..19 {
            if s.bars[i] > 0.01 {
                s.bars[i] = (s.bars[i] - dt as f32 * 2.2).max(0.0);
                moving = true;
            }
            if s.peaks[i] > 0.01 {
                s.peaks[i] = (s.peaks[i] - dt as f32 * 0.9).max(0.0);
                moving = true;
            }
        }
        if moving {
            tx.wake_at(now + 1.0 / 30.0);
        }
        return moving;
    }

    s.anim_time += dt;
    s.marquee_px = (s.anim_time * 18.0) as i32;
    if !s.seek.is_scrubbing() && s.music.duration > 0.0 {
        s.music.position = (s.music.position + dt).min(s.music.duration);
        s.seek.scrub.value = s.music.position;
    }
    let next_bars = demo_bars(s.anim_time);
    for i in 0..19 {
        s.bars[i] = s.bars[i] * 0.45 + next_bars[i] * 0.55;
        if s.bars[i] >= s.peaks[i] {
            s.peaks[i] = s.bars[i];
        } else {
            s.peaks[i] = (s.peaks[i] - dt as f32 * 0.65).max(s.bars[i]);
        }
    }
    tx.wake_at(now + 1.0 / 30.0);
    true
}

// ─── Primitive Option Builders & MCP Bridge ────────────────────────────────────

fn skin_opts(_: &WinampState) -> PickerOptions<'static> {
    PickerOptions {
        id: "skin",
        label: "Skin",
        items: BUILTIN_SKINS,
        policy: ChangePolicy::allow_all(),
    }
}

fn seek_opts(s: &WinampState) -> SliderOptions<'static> {
    SliderOptions {
        id: "seek",
        label: "Seek",
        unit: "s",
        min: 0.0,
        max: s.music.duration.max(1.0),
        step: 5.0,
        policy: ChangePolicy::allow_all(),
    }
}

fn vol_opts(_: &WinampState) -> SliderOptions<'static> {
    SliderOptions {
        id: "volume",
        label: "Volume",
        unit: "%",
        min: 0.0,
        max: 100.0,
        step: 5.0,
        policy: ChangePolicy::allow_all(),
    }
}

fn bal_opts(_: &WinampState) -> SliderOptions<'static> {
    SliderOptions {
        id: "balance",
        label: "Balance",
        unit: "%",
        min: -100.0,
        max: 100.0,
        step: 10.0,
        policy: ChangePolicy::allow_all(),
    }
}

fn shuffle_opts(_: &WinampState) -> SwitchOptions<'static> {
    SwitchOptions {
        id: "shuffle",
        label: "Shuffle",
        description: None,
        disabled: false,
        policy: ChangePolicy::allow_all(),
    }
}

fn repeat_opts(_: &WinampState) -> SwitchOptions<'static> {
    SwitchOptions {
        id: "repeat",
        label: "Repeat",
        description: None,
        disabled: false,
        policy: ChangePolicy::allow_all(),
    }
}

fn eq_open_opts(_: &WinampState) -> SwitchOptions<'static> {
    SwitchOptions {
        id: "eq-drawer",
        label: "Equalizer",
        description: None,
        disabled: false,
        policy: ChangePolicy::allow_all(),
    }
}

fn pl_open_opts(_: &WinampState) -> SwitchOptions<'static> {
    SwitchOptions {
        id: "pl-drawer",
        label: "Playlist",
        description: None,
        disabled: false,
        policy: ChangePolicy::allow_all(),
    }
}

fn build_agent_bridge() -> AgentBridge<WinampState> {
    let mut bridge = AgentBridge::new();
    bridge.register::<WinampTransport>(
        "playback",
        |s: &WinampState| &s.transport,
        |s: &mut WinampState| &mut s.transport,
        |_: &WinampState| TransportOptions {
            policy: ChangePolicy::allow_all(),
        },
    );
    bridge.register::<ScrubSlider>("seek", |s| &s.seek, |s| &mut s.seek, seek_opts);
    bridge.register::<ScrubSlider>("volume", |s| &s.volume, |s| &mut s.volume, vol_opts);
    bridge.register::<ScrubSlider>("balance", |s| &s.balance, |s| &mut s.balance, bal_opts);
    bridge.register::<ToggleSwitch>("shuffle", |s| &s.shuffle, |s| &mut s.shuffle, shuffle_opts);
    bridge.register::<ToggleSwitch>("repeat", |s| &s.repeat, |s| &mut s.repeat, repeat_opts);
    bridge.register::<ToggleSwitch>("eq-drawer", |s| &s.eq_open, |s| &mut s.eq_open, eq_open_opts);
    bridge.register::<ToggleSwitch>("pl-drawer", |s| &s.pl_open, |s| &mut s.pl_open, pl_open_opts);
    bridge.register::<EnvPicker>("skin", |s| &s.skin_picker, |s| &mut s.skin_picker, skin_opts);
    bridge
}

impl McpTarget for WinampState {
    fn mcp_snapshot(&self) -> AgentSnapshot {
        build_agent_bridge().snapshot(self)
    }

    fn mcp_query(&self, ref_or_label: &str) -> Result<AgentSchema, AgentError> {
        build_agent_bridge().query(self, ref_or_label)
    }

    fn mcp_act(&mut self, steps: &[ActStep], tx: &mut Tx) -> BatchActResult {
        let before_state = self.transport.play_state;
        let before_vol = self.volume.value();
        let before_seek = self.seek.value();
        let before_shuffle = self.shuffle.checked;
        let before_repeat = self.repeat.checked;

        let bridge = build_agent_bridge();
        let (res, fx) = bridge.act_batch(self, steps);
        apply_effects(fx, self, tx);
        self.sync_from_primitives();

        // Mirror MCP actions straight to Apple Music!
        for step in steps {
            if step.target.eq_ignore_ascii_case("playback") {
                match step.action.as_str() {
                    "play" => self.client.send(MusicCommand::Play),
                    "pause" => self.client.send(MusicCommand::Pause),
                    "playpause" | "toggle" => self.client.send(MusicCommand::PlayPause),
                    "stop" => self.client.send(MusicCommand::Stop),
                    "next" => self.client.send(MusicCommand::Next),
                    "prev" | "previous" => self.client.send(MusicCommand::Prev),
                    _ => {}
                }
            }
        }
        if (self.volume.value() - before_vol).abs() > 0.5 {
            self.client
                .send(MusicCommand::SetVolume(self.volume.value().round() as u8));
        }
        if (self.seek.value() - before_seek).abs() > 0.5 {
            self.music.position = self.seek.value();
            self.client.send(MusicCommand::Seek(self.seek.value()));
        }
        if self.shuffle.checked != before_shuffle {
            self.client.send(MusicCommand::SetShuffle(self.shuffle.checked));
        }
        if self.repeat.checked != before_repeat {
            let mode = if self.repeat.checked {
                RepeatMode::All
            } else {
                RepeatMode::Off
            };
            self.music.repeat = mode;
            self.client.send(MusicCommand::SetRepeat(mode));
        }
        if self.transport.play_state == PlayState::Playing && before_state != PlayState::Playing {
            tx.wake_at(tx.clock() + 1.0 / 30.0);
        }
        res
    }

    fn mcp_stage(&mut self, title: String, steps: &[ActStep], tx: &mut Tx) -> StageResult {
        let res = self.mcp_act(steps, tx);
        StageResult {
            title,
            steps: res.steps,
            staged: false,
            snapshot: res.snapshot,
        }
    }

    fn mcp_accept_staged(&mut self, _tx: &mut Tx) -> Value {
        json!({ "accepted": false })
    }

    fn mcp_revert_staged(&mut self, _tx: &mut Tx) -> Value {
        json!({ "reverted": false })
    }

    fn mcp_note_request(&mut self, _method: &str) {
        self.mcp_requests += 1;
    }
}

// ─── Pixel-Art Rendering Helpers ───────────────────────────────────────────────

#[inline]
fn rgb(c: [u8; 3]) -> Color {
    Color::p3(c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0)
}

#[inline]
fn rgba(r: f32, g: f32, b: f32, a: f32) -> Color {
    Color::p3a(r, g, b, a)
}

#[inline]
fn luma(c: [u8; 3]) -> f32 {
    (0.299 * c[0] as f32 + 0.587 * c[1] as f32 + 0.114 * c[2] as f32) / 255.0
}

#[inline]
fn contrast_safe(bg: [u8; 3], preferred: [u8; 3]) -> Color {
    let bg_l = luma(bg);
    if (luma(preferred) - bg_l).abs() >= 0.28 {
        rgb(preferred)
    } else if bg_l > 0.45 {
        rgb([16, 20, 22])
    } else {
        rgb([242, 246, 250])
    }
}

fn sprite_box(key: impl Into<String>, px: &rune::Pixels, x: f32, y: f32, w: f32, h: f32, sc: f32) -> El {
    el().key(key)
        .size(w * sc, h * sc)
        .absolute(x * sc, y * sc)
        .pixels(px)
        .image_filter(ImageFilter::Nearest)
}

fn render_main_deck(s: &WinampState, sk: &WinampSkin, sc: f32, layer: &mut OverlayLayer) -> El {

    // 1. Base MAIN.BMP (275×116)
    let mut deck = el()
        .key("winamp-main")
        .size(275.0 * sc, 116.0 * sc)
        .pixels(&sk.main)
        .image_filter(ImageFilter::Nearest)
        .on_drop_hover(|s: &mut WinampState, over, _| {
            s.drop_hover = over;
        })
        .on_drop_files(|s: &mut WinampState, files, _| {
            s.drop_hover = false;
            if let Some(p) = files.iter().find(|p| {
                p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("wsz") || e.eq_ignore_ascii_case("zip"))
            }) {
                s.load_wsz_path(p.clone());
            }
        });

    // 2. Draggable Classic Titlebar (275×14)
    deck = deck.child(
        sprite_box("titlebar", &sk.titlebar_active, 0.0, 0.0, 275.0, 14.0, sc)
            .window_drag(),
    );

    // Classic Clutterbar `D` (Double-Size toggle) hotspot on left of LCD (10, 45, 8×9)
    // Kept transparent so the skin's own MAIN.BMP clutterbar art (e.g., AMPBOY's `O A I D V`) shines through.
    deck = deck.child(
        el().key("clutter-d")
            .role("button")
            .label("Toggle double size")
            .focusable(true)
            .size(8.0 * sc, 9.0 * sc)
            .absolute(10.0 * sc, 45.0 * sc)
            .on_press(|s: &mut WinampState| {
                s.double_size.checked = !s.double_size.checked;
            }),
    );

    // 3. Play/Pause/Stop LED icon (24, 28, 9×9)
    let status_px = match s.transport.play_state {
        PlayState::Playing => &sk.play_icon,
        PlayState::Paused => &sk.pause_icon,
        PlayState::Stopped => &sk.stop_icon,
    };
    deck = deck.child(sprite_box("playpaus", status_px, 24.0, 28.0, 9.0, 9.0, sc).a11y_hidden());

    // 4. LED Time Display (48, 26) — click toggles Elapsed vs Remaining (`-MM:SS`)
    let display_secs = if s.show_remaining && s.music.duration > s.music.position {
        (s.music.duration - s.music.position).ceil() as u64
    } else {
        s.music.position as u64
    };
    let mins = (display_secs / 60).min(99);
    let secs = display_secs % 60;
    let d0 = (mins / 10) as usize;
    let d1 = (mins % 10) as usize;
    let d2 = (secs / 10) as usize;
    let d3 = (secs % 10) as usize;

    let mut time_box = el()
        .key("time-display")
        .role("button")
        .label(format!(
            "Time {}{:02}:{:02}",
            if s.show_remaining { "-" } else { "" },
            mins,
            secs
        ))
        .focusable(true)
        .size(63.0 * sc, 15.0 * sc)
        .absolute(39.0 * sc, 25.0 * sc)
        .on_press(|s: &mut WinampState| s.show_remaining = !s.show_remaining);
    if s.show_remaining {
        time_box = time_box.child(sprite_box("t-sign", &sk.numbers[11], 0.0, 1.0, 9.0, 13.0, sc).a11y_hidden());
    }
    time_box = time_box
        .child(sprite_box("t-m0", &sk.numbers[d0], 9.0, 1.0, 9.0, 13.0, sc).a11y_hidden())
        .child(sprite_box("t-m1", &sk.numbers[d1], 21.0, 1.0, 9.0, 13.0, sc).a11y_hidden())
        .child(sprite_box("t-s0", &sk.numbers[d2], 39.0, 1.0, 9.0, 13.0, sc).a11y_hidden())
        .child(sprite_box("t-s1", &sk.numbers[d3], 51.0, 1.0, 9.0, 13.0, sc).a11y_hidden());
    deck = deck.child(time_box);

    // 5. Spectrum Analyzer / Oscilloscope (24, 43, 76×16) — click cycles Spectrum -> Scope -> Off
    let vis_px = sk.render_visualizer(&s.bars, &s.peaks, s.vis_mode, s.anim_time as f32);
    deck = deck.child(
        sprite_box("visualizer", &vis_px, 24.0, 43.0, 76.0, 16.0, sc)
            .role("button")
            .label("Visualizer mode")
            .on_press(|s: &mut WinampState| {
                s.vis_mode = s.vis_mode.next();
            }),
    );

    // 6. Scrolling TEXT.BMP Song Title Marquee (111, 27, 154×6)
    let marquee_str = s.music.marquee_string();
    let marquee_px = sk.render_marquee(&marquee_str, s.marquee_px, 154);
    deck = deck.child(
        sprite_box("marquee", &marquee_px, 111.0, 27.0, 154.0, 6.0, sc).a11y_hidden(),
    );

    // 7. Bitrate (111, 43) & Sample Rate (156, 43) via TEXT.BMP
    let kbps_px = sk.render_bitmap_text(&format!("{:>3}", s.music.bitrate.min(999)), 15);
    let khz_px = sk.render_bitmap_text(&format!("{:>2}", s.music.sample_rate_khz.min(99)), 10);
    deck = deck
        .child(sprite_box("kbps", &kbps_px, 111.0, 43.0, 15.0, 6.0, sc).a11y_hidden())
        .child(sprite_box("khz", &khz_px, 156.0, 43.0, 10.0, 6.0, sc).a11y_hidden());

    // 8. Mono / Stereo indicators (212, 41 & 239, 41)
    deck = deck
        .child(sprite_box("mono", &sk.mono_off, 212.0, 41.0, 27.0, 12.0, sc).a11y_hidden())
        .child(sprite_box("stereo", &sk.stereo_on, 239.0, 41.0, 29.0, 12.0, sc).a11y_hidden());

    // 9. Volume ScrubSlider (107, 57, 68×13)
    let vol_dispatch = dispatch_copy::<WinampState, ScrubSlider>("volume", |s| &mut s.volume, vol_opts);
    let vol_slots = ScrubSlider::slots(&s.volume, &vol_opts(s));
    let vol_frame = ((vol_slots.fraction * 27.0).round() as usize).min(sk.volume_frames.len() - 1);
    let vol_thumb_x = vol_slots.fraction * (68.0 - 14.0);
    let vd = Rc::clone(&vol_dispatch);
    let vol_visual = el()
        .size(68.0 * sc, 13.0 * sc)
        .absolute(107.0 * sc, 57.0 * sc)
        .pixels(&sk.volume_frames[vol_frame])
        .image_filter(ImageFilter::Nearest)
        .on_drag(move |s: &mut WinampState, drag, tx| {
            let f = (drag.x / drag.w.max(1.0)).clamp(0.0, 1.0);
            match drag.phase {
                Phase::Down | Phase::Move => {
                    if drag.escaped() || drag.cancelled() {
                        vd(s, SliderAction::CancelDrag, Source::Keyboard, tx);
                    } else {
                        vd(s, SliderAction::DragFraction { fraction: f, fine: tx.mods().shift }, Source::Pointer, tx);
                    }
                    s.client.send(MusicCommand::SetVolume(s.volume.value().round() as u8));
                }
                Phase::Up => {
                    if drag.escaped() || drag.cancelled() {
                        vd(s, SliderAction::CancelDrag, Source::Keyboard, tx);
                    } else {
                        vd(s, SliderAction::DragFraction { fraction: f, fine: tx.mods().shift }, Source::Pointer, tx);
                        vd(s, SliderAction::CommitDrag, Source::Pointer, tx);
                    }
                    s.client.send(MusicCommand::SetVolume(s.volume.value().round() as u8));
                }
            }
        })
        .child(sprite_box("vol-thumb", &sk.volume_thumb, vol_thumb_x, 1.0, 14.0, 11.0, sc).a11y_hidden());
    deck = deck.child(apply_slot(vol_visual, vol_slots.track, &vol_dispatch));

    // 10. Balance ScrubSlider (177, 57, 38×13)
    let bal_dispatch = dispatch_copy::<WinampState, ScrubSlider>("balance", |s| &mut s.balance, bal_opts);
    let bal_slots = ScrubSlider::slots(&s.balance, &bal_opts(s));
    let bal_frame = (((s.balance.value().abs() / 100.0) * 27.0).round() as usize)
        .min(sk.balance_frames.len() - 1);
    let bal_thumb_x = bal_slots.fraction * (38.0 - 14.0);
    let bd = Rc::clone(&bal_dispatch);
    let bal_visual = el()
        .size(38.0 * sc, 13.0 * sc)
        .absolute(177.0 * sc, 57.0 * sc)
        .pixels(&sk.balance_frames[bal_frame])
        .image_filter(ImageFilter::Nearest)
        .on_drag(move |s: &mut WinampState, drag, tx| {
            let f = (drag.x / drag.w.max(1.0)).clamp(0.0, 1.0);
            match drag.phase {
                Phase::Down | Phase::Move => {
                    bd(s, SliderAction::DragFraction { fraction: f, fine: tx.mods().shift }, Source::Pointer, tx);
                }
                Phase::Up => {
                    bd(s, SliderAction::CommitDrag, Source::Pointer, tx);
                }
            }
        })
        .child(sprite_box("bal-thumb", &sk.balance_thumb, bal_thumb_x, 1.0, 14.0, 11.0, sc).a11y_hidden());
    deck = deck.child(apply_slot(bal_visual, bal_slots.track, &bal_dispatch));

    // 11. EQ & PL Toggle Switches (219, 58 & 242, 58, 23×12)
    let eq_dispatch = dispatch_copy::<WinampState, ToggleSwitch>("eq-drawer", |s| &mut s.eq_open, eq_open_opts);
    let eq_slots = ToggleSwitch::slots(&s.eq_open, &eq_open_opts(s));
    deck = deck.child(apply_slot(
        el().size(23.0 * sc, 12.0 * sc)
            .absolute(219.0 * sc, 58.0 * sc)
            .pixels(if eq_slots.checked { &sk.eq_on } else { &sk.eq_off })
            .image_filter(ImageFilter::Nearest),
        eq_slots.root,
        &eq_dispatch,
    ));

    let pl_dispatch = dispatch_copy::<WinampState, ToggleSwitch>("pl-drawer", |s| &mut s.pl_open, pl_open_opts);
    let pl_slots = ToggleSwitch::slots(&s.pl_open, &pl_open_opts(s));
    deck = deck.child(apply_slot(
        el().size(23.0 * sc, 12.0 * sc)
            .absolute(242.0 * sc, 58.0 * sc)
            .pixels(if pl_slots.checked { &sk.pl_on } else { &sk.pl_off })
            .image_filter(ImageFilter::Nearest),
        pl_slots.root,
        &pl_dispatch,
    ));

    // 12. Seek Position Bar (16, 72, 248×10) — ScrubSlider with Escape cancel-to-restore!
    let seek_dispatch = dispatch_copy::<WinampState, ScrubSlider>("seek", |s| &mut s.seek, seek_opts);
    let seek_slots = ScrubSlider::slots(&s.seek, &seek_opts(s));
    let seek_thumb_x = seek_slots.fraction * (248.0 - 29.0);
    let sd = Rc::clone(&seek_dispatch);
    let seek_visual = el()
        .size(248.0 * sc, 10.0 * sc)
        .absolute(16.0 * sc, 72.0 * sc)
        .pixels(&sk.posbar_track)
        .image_filter(ImageFilter::Nearest)
        .on_drag(move |s: &mut WinampState, drag, tx| {
            let f = (drag.x / drag.w.max(1.0)).clamp(0.0, 1.0);
            match drag.phase {
                Phase::Down | Phase::Move => {
                    if drag.escaped() || drag.cancelled() {
                        sd(s, SliderAction::CancelDrag, Source::Keyboard, tx);
                        s.music.position = s.seek.value();
                    } else {
                        sd(s, SliderAction::DragFraction { fraction: f, fine: tx.mods().shift }, Source::Pointer, tx);
                        s.music.position = s.seek.value();
                    }
                }
                Phase::Up => {
                    if drag.escaped() || drag.cancelled() {
                        sd(s, SliderAction::CancelDrag, Source::Keyboard, tx);
                        s.music.position = s.seek.value();
                    } else {
                        sd(s, SliderAction::DragFraction { fraction: f, fine: tx.mods().shift }, Source::Pointer, tx);
                        sd(s, SliderAction::CommitDrag, Source::Pointer, tx);
                        s.music.position = s.seek.value();
                        s.client.send(MusicCommand::Seek(s.seek.value()));
                    }
                }
            }
        })
        .child(
            sprite_box(
                "pos-thumb",
                if seek_slots.scrubbing {
                    &sk.posbar_thumb_down
                } else {
                    &sk.posbar_thumb
                },
                seek_thumb_x,
                0.0,
                29.0,
                10.0,
                sc,
            )
            .a11y_hidden(),
        );
    deck = deck.child(apply_slot(seek_visual, seek_slots.track, &seek_dispatch));

    // 13. Classic Transport Buttons (Prev, Play, Pause, Stop, Next) + Eject (Load .wsz!)
    let transport_dispatch = dispatch_copy::<WinampState, WinampTransport>(
        "playback",
        |s| &mut s.transport,
        |_| TransportOptions {
            policy: ChangePolicy::allow_all(),
        },
    );
    let btn_specs: [(&str, &str, f32, f32, f32, f32, usize, TransportAction); 5] = [
        ("btn-prev", "Previous Track", 16.0, 88.0, 23.0, 18.0, 0, TransportAction::Prev),
        ("btn-play", "Play", 39.0, 88.0, 23.0, 18.0, 1, TransportAction::Play),
        ("btn-pause", "Pause", 62.0, 88.0, 23.0, 18.0, 2, TransportAction::Pause),
        ("btn-stop", "Stop", 85.0, 88.0, 23.0, 18.0, 3, TransportAction::Stop),
        ("btn-next", "Next Track", 108.0, 88.0, 22.0, 18.0, 4, TransportAction::Next),
    ];
    for (key, label, bx, by, bw, bh, idx, act) in btn_specs {
        let slot = Slot::button(key).label(label).press(act.clone()).build();
        let td = Rc::clone(&transport_dispatch);
        let act_mirror = act.clone();
        let wrapped_dispatch: ui_sdk_rune::Dispatcher<WinampState, TransportAction> =
            Rc::new(move |s: &mut WinampState, a, src, tx| {
                let ok = td(s, a, src, tx);
                s.send_transport(act_mirror.clone());
                if s.transport.play_state == PlayState::Playing {
                    tx.wake_at(tx.clock() + 1.0 / 30.0);
                }
                ok
            });
        let active_sprite = match (idx, s.transport.play_state) {
            (1, PlayState::Playing) | (2, PlayState::Paused) => &sk.cbuttons_down[idx],
            _ => &sk.cbuttons_up[idx],
        };
        deck = deck.child(apply_slot(
            el().size(bw * sc, bh * sc)
                .absolute(bx * sc, by * sc)
                .pixels(active_sprite)
                .image_filter(ImageFilter::Nearest),
            slot,
            &wrapped_dispatch,
        ));
    }

    // Eject button (136, 89, 22×16) -> Opens Skin Picker Popup (or native macOS .wsz Open dialog!)
    let skin_dispatch = dispatch_copy::<WinampState, EnvPicker>("skin", |s| &mut s.skin_picker, skin_opts);
    let skin_slots = EnvPicker::slots(&s.skin_picker, &skin_opts(s));
    let sd_wrap = Rc::clone(&skin_dispatch);
    let skin_sync_dispatch: ui_sdk_rune::Dispatcher<WinampState, ui_sdk_core::primitives::PickerAction> =
        Rc::new(move |s: &mut WinampState, a, src, tx| {
            let ok = sd_wrap(s, a, src, tx);
            s.sync_from_primitives();
            ok
        });
    deck = deck.child(apply_slot(
        el().size(22.0 * sc, 16.0 * sc)
            .absolute(136.0 * sc, 89.0 * sc)
            .pixels(if s.skin_picker.popup.is_open() {
                &sk.cbuttons_down[5]
            } else {
                &sk.cbuttons_up[5]
            })
            .image_filter(ImageFilter::Nearest),
        skin_slots.trigger,
        &skin_sync_dispatch,
    ));

    if let Some(content_slot) = skin_slots.content {
        let mut pop = col()
            .w(230.0)
            .padding(5.0)
            .gap(2.0)
            .radius(8.0)
            .fill(rgb(sk.chrome_dark))
            .border(1.0, rgb(sk.chrome_hi).alpha(0.55))
            .shadow(4.0, 18.0, rgba(0.0, 0.0, 0.0, 0.65));

        for item in skin_slots.items {
            let row_el = row()
                .w_full()
                .h(26.0)
                .px(8.0)
                .center_y()
                .justify_between()
                .radius(5.0)
                .fill(if item.highlighted {
                    rgb(sk.pledit.selected_bg)
                } else {
                    Color::TRANSPARENT
                })
                .child(
                    text(item.item.label)
                        .font(TextStyle::new(11.5, 550.0))
                        .color(if item.selected {
                            rgb(sk.accent_led)
                        } else {
                            Color::p3(0.92, 0.94, 0.98)
                        })
                        .a11y_hidden(),
                )
                .child(
                    text(if item.selected { "✓" } else { "" })
                        .font(TextStyle::new(11.5, 700.0))
                        .color(rgb(sk.accent_led))
                        .a11y_hidden(),
                );
            pop = pop.child(apply_slot(row_el, item.slot, &skin_sync_dispatch));
        }

        // Load custom .wsz button right inside the skin popup
        pop = pop
            .child(el().w_full().h(1.0).fill(rgb(sk.chrome_hi).alpha(0.25)))
            .child(
                row()
                    .key("load-wsz-btn")
                    .role("button")
                    .label("Load .wsz Skin File...")
                    .focusable(true)
                    .w_full()
                    .h(26.0)
                    .px(8.0)
                    .center_y()
                    .radius(5.0)
                    .hover(rgb(sk.pledit.selected_bg))
                    .on_press(|s: &mut WinampState| {
                        s.skin_picker.popup.open = false;
                        if let Some(path) = pick_wsz_file_macos() {
                            s.load_wsz_path(path);
                        }
                    })
                    .child(
                        text("Load .wsz Skin File…")
                            .font(TextStyle::new(11.5, 600.0))
                            .color(rgb(sk.accent_led))
                            .a11y_hidden(),
                    ),
            );
        layer.push(apply_slot(pop, content_slot, &skin_sync_dispatch));
    }

    // 14. Shuffle (164, 89, 47×15) & Repeat (210, 89, 28×15)
    let shuf_dispatch = dispatch_copy::<WinampState, ToggleSwitch>("shuffle", |s| &mut s.shuffle, shuffle_opts);
    let shuf_wrap: ui_sdk_rune::Dispatcher<WinampState, SwitchAction> = Rc::new(move |s, a, src, tx| {
        let ok = shuf_dispatch(s, a, src, tx);
        s.client.send(MusicCommand::SetShuffle(s.shuffle.checked));
        ok
    });
    let shuf_slots = ToggleSwitch::slots(&s.shuffle, &shuffle_opts(s));
    deck = deck.child(apply_slot(
        el().size(47.0 * sc, 15.0 * sc)
            .absolute(164.0 * sc, 89.0 * sc)
            .pixels(if shuf_slots.checked {
                &sk.shuffle_on
            } else {
                &sk.shuffle_off
            })
            .image_filter(ImageFilter::Nearest),
        shuf_slots.root,
        &shuf_wrap,
    ));

    let rep_dispatch = dispatch_copy::<WinampState, ToggleSwitch>("repeat", |s| &mut s.repeat, repeat_opts);
    let rep_wrap: ui_sdk_rune::Dispatcher<WinampState, SwitchAction> = Rc::new(move |s, a, src, tx| {
        let ok = rep_dispatch(s, a, src, tx);
        let mode = if s.repeat.checked {
            RepeatMode::All
        } else {
            RepeatMode::Off
        };
        s.music.repeat = mode;
        s.client.send(MusicCommand::SetRepeat(mode));
        ok
    });
    let rep_slots = ToggleSwitch::slots(&s.repeat, &repeat_opts(s));
    deck = deck.child(apply_slot(
        el().size(28.0 * sc, 15.0 * sc)
            .absolute(210.0 * sc, 89.0 * sc)
            .pixels(if rep_slots.checked {
                &sk.repeat_on
            } else {
                &sk.repeat_off
            })
            .image_filter(ImageFilter::Nearest),
        rep_slots.root,
        &rep_wrap,
    ));

    if s.drop_hover {
        deck = deck.child(
            el().key("drop-overlay")
                .w_full()
                .h_full()
                .absolute(0.0, 0.0)
                .center()
                .fill(rgba(0.0, 0.0, 0.0, 0.68))
                .border(2.0, rgb(sk.accent_led))
                .child(
                    text("DROP .WSZ SKIN TO APPLY")
                        .font(TextStyle::new(13.0, 700.0).mono())
                        .color(rgb(sk.accent_led)),
                ),
        );
    }

    deck
}

/// Classic 10-band Winamp Equalizer drawer tinted from the active skin's chrome & LED palette.
fn render_eq_drawer(s: &WinampState, sk: &WinampSkin, sc: f32) -> El {
    let w = 275.0 * sc;
    let h = 116.0 * sc;

    let mut sliders_row = row().w_full().grow(1.0).px(14.0 * sc).pb(8.0 * sc).justify_between();
    for (idx, label) in EQ_LABELS.iter().enumerate() {
        let val = s.eq_bands[idx].value(); // -12..+12
        let frac = ((val + 12.0) / 24.0).clamp(0.0, 1.0) as f32;
        let rail_h = 58.0 * sc;
        let thumb_y = (1.0 - frac) * (rail_h - 9.0 * sc);

        let track = el()
            .key(format!("eq-band-{idx}"))
            .role("slider")
            .label(format!("EQ {label}Hz"))
            .range_value(val, -12.0, 12.0)
            .focusable(true)
            .size(16.0 * sc, rail_h)
            .center()
            .on_drag(move |s: &mut WinampState, drag, _| {
                let f = 1.0 - (drag.y / drag.h.max(1.0)).clamp(0.0, 1.0);
                s.eq_bands[idx].scrub.value = (-12.0 + f64::from(f) * 24.0).round();
            })
            .child(
                el().size(4.0 * sc, rail_h)
                    .radius(2.0)
                    .fill(rgb(sk.lcd_bg))
                    .border(1.0, rgb(sk.chrome_hi).alpha(0.35))
                    .a11y_hidden(),
            )
            .child(
                el().size(4.0 * sc, (frac * rail_h).max(2.0))
                    .absolute(6.0 * sc, rail_h - (frac * rail_h).max(2.0))
                    .radius(2.0)
                    .fill(if s.eq_on.checked {
                        rgb(sk.accent_led)
                    } else {
                        rgb(sk.chrome_hi).alpha(0.35)
                    })
                    .a11y_hidden(),
            )
            .child(
                el().size(12.0 * sc, 9.0 * sc)
                    .absolute(2.0 * sc, thumb_y)
                    .radius(2.0)
                    .fill(rgb(sk.chrome_hi))
                    .border(1.0, rgba(0.0, 0.0, 0.0, 0.55))
                    .a11y_hidden(),
            );

        sliders_row = sliders_row.child(
            col()
                .center()
                .gap(4.0 * sc)
                .child(track)
                .child(
                    text(*label)
                        .font(TextStyle::new(6.5 * sc, 600.0).mono())
                        .color(rgb(sk.chrome_hi)),
                ),
        );
    }

    let mut eq_box = col()
        .key("winamp-eq")
        .size(w, h)
        .fill(rgb(sk.chrome_mid))
        .border(1.0, rgb(sk.chrome_hi).alpha(0.45));
    if let Some(eq_px) = &sk.eqmain {
        eq_box = eq_box.pixels(eq_px).image_filter(ImageFilter::Nearest);
    }
    eq_box
        .child(
            row()
                .w_full()
                .h(16.0 * sc)
                .px(8.0 * sc)
                .center_y()
                .justify_between()
                .fill(rgb(sk.chrome_dark))
                .child(
                    text("WINAMP EQUALIZER")
                        .font(TextStyle::new(7.5 * sc, 700.0).mono())
                        .color(rgb(sk.accent_led)),
                )
                .child(
                    row()
                        .center_y()
                        .gap(6.0 * sc)
                        .child(
                            el().key("eq-on-btn")
                                .role("switch")
                                .label("Equalizer enabled")
                                .checked(s.eq_on.checked)
                                .focusable(true)
                                .h(11.0 * sc)
                                .px(5.0 * sc)
                                .center()
                                .radius(2.0)
                                .fill(if s.eq_on.checked {
                                    rgb(sk.accent_led)
                                } else {
                                    rgb(sk.chrome_mid)
                                })
                                .on_press(|s: &mut WinampState| {
                                    s.eq_on.checked = !s.eq_on.checked;
                                })
                                .child(
                                    text(if s.eq_on.checked { "ON" } else { "OFF" })
                                        .font(TextStyle::new(6.5 * sc, 700.0).mono())
                                        .color(if s.eq_on.checked {
                                            rgb(sk.lcd_bg)
                                        } else {
                                            rgb(sk.chrome_hi)
                                        })
                                        .a11y_hidden(),
                                ),
                        )
                        .child(
                            el().key("eq-flat-btn")
                                .role("button")
                                .label("Flat EQ")
                                .focusable(true)
                                .h(11.0 * sc)
                                .px(5.0 * sc)
                                .center()
                                .radius(2.0)
                                .fill(rgb(sk.chrome_mid))
                                .on_press(|s: &mut WinampState| {
                                    for b in &mut s.eq_bands {
                                        b.scrub.value = 0.0;
                                    }
                                })
                                .child(
                                    text("FLAT")
                                        .font(TextStyle::new(6.5 * sc, 700.0).mono())
                                        .color(rgb(sk.chrome_hi))
                                        .a11y_hidden(),
                                ),
                        ),
                ),
        )
        .child(sliders_row)
}

/// Classic Winamp Playlist Editor (`PL`) styled directly from the skin's `PLEDIT.TXT`,
/// powered by `RovingFocus` + `Typeahead` (`fuzzy_score`) and synced with Apple Music.
fn render_playlist_drawer(s: &WinampState, sk: &WinampSkin, sc: f32) -> El {
    let min_h = 116.0 * sc;
    let pl_bg = rgb(sk.pledit.normal_bg);
    let pl_sel = rgb(sk.pledit.selected_bg);

    let mut list = col()
        .key("playlist-box")
        .role("listbox")
        .label("Apple Music Playlist")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .padding(4.0 * sc)
        .gap(1.5 * sc)
        .fill(pl_bg)
        .scroll(ScrollSpec::default())
        .on_key(|s: &mut WinampState, ev, tx| {
            let core_ev = translate_key(ev, tx);
            let keys: Vec<String> = s.music.tracks.iter().map(|t| t.index.to_string()).collect();
            let items: Vec<RovingItem<'_>> =
                keys.iter().map(|k| RovingItem::enabled(k.as_str())).collect();
            match RovingFocus::vertical()
                .wrap(true)
                .handle_key(&mut s.pl_roving, &core_ev, &items)
            {
                RovingOutcome::Moved(_) => return true,
                RovingOutcome::Activate(idx_str) => {
                    if let Ok(idx) = idx_str.parse::<usize>()
                        && let Some(tr) = s.music.tracks.iter().find(|t| t.index == idx)
                    {
                        s.client.send(MusicCommand::PlayTrackId(tr.id));
                        s.transport.play_state = PlayState::Playing;
                    }
                    return true;
                }
                RovingOutcome::Ignored => {}
            }
            let ta_items: Vec<(&str, &str, bool)> = keys
                .iter()
                .zip(s.music.tracks.iter())
                .map(|(k, t)| (k.as_str(), t.title.as_str(), false))
                .collect();
            if let Some(hit) =
                Typeahead::default().handle_key(&mut s.pl_typeahead, &core_ev, &ta_items)
            {
                s.pl_roving.set_active(hit);
                return true;
            }
            false
        });

    for tr in &s.music.tracks {
        let key_str = tr.index.to_string();
        let focused = s.pl_roving.is_active(&key_str);
        let mins = (tr.duration as u64) / 60;
        let secs = (tr.duration as u64) % 60;
        let id = tr.id;
        let title_line = if tr.artist.is_empty() {
            format!("{}. {}", tr.index, tr.title)
        } else {
            format!("{}. {} - {}", tr.index, tr.artist, tr.title)
        };

        let row_bg = if focused {
            sk.pledit.selected_bg
        } else {
            sk.pledit.normal_bg
        };
        let row_fg = contrast_safe(
            row_bg,
            if tr.current {
                sk.pledit.current
            } else {
                sk.pledit.normal
            },
        );

        list = list.child(
            row()
                .key(format!("pl-row-{}", tr.index))
                .role("option")
                .label(title_line.clone())
                .focusable(true)
                .w_full()
                .h(14.5 * sc)
                .px(5.0 * sc)
                .center_y()
                .justify_between()
                .fill(if focused { pl_sel } else { Color::TRANSPARENT })
                .hover(pl_sel.alpha(0.6))
                .on_press_tx(move |s: &mut WinampState, tx| {
                    s.pl_roving.set_active(key_str.clone());
                    for t in &mut s.music.tracks {
                        t.current = t.id == id;
                        if t.current {
                            s.music.title = t.title.clone();
                            s.music.artist = t.artist.clone();
                            s.music.duration = t.duration;
                            s.music.position = 0.0;
                            s.seek = SliderState::new(0.0);
                        }
                    }
                    s.transport.play_state = PlayState::Playing;
                    s.client.send(MusicCommand::PlayTrackId(id));
                    tx.wake_at(tx.clock() + 1.0 / 30.0);
                })
                .child(
                    text(title_line)
                        .truncate()
                        .font(TextStyle::new(7.5 * sc, if tr.current { 700.0 } else { 500.0 }).mono())
                        .color(row_fg)
                        .a11y_hidden(),
                )
                .child(
                    text(format!("{mins}:{secs:02}"))
                        .font(TextStyle::new(7.5 * sc, 500.0).mono())
                        .color(row_fg)
                        .a11y_hidden(),
                ),
        );
    }

    let status_right = format!(
        "{} · {}",
        sk.id.trim_start_matches("wsz:"),
        if s.mcp_online { "MCP :7745" } else { "Drop .wsz" }
    );
    let header_title_fg = contrast_safe(sk.chrome_dark, sk.accent_led);
    let header_meta_fg = contrast_safe(sk.chrome_dark, sk.chrome_hi).alpha(0.8);

    col()
        .key("winamp-pl")
        .w_full()
        .grow(1.0)
        .min_h(min_h)
        .fill(rgb(sk.chrome_mid))
        .border(1.0, rgb(sk.chrome_hi).alpha(0.45))
        .child(
            row()
                .w_full()
                .h(15.0 * sc)
                .px(8.0 * sc)
                .center_y()
                .justify_between()
                .gap(8.0)
                .fill(rgb(sk.chrome_dark))
                .child(
                    text(format!("PLAYLIST · {}", s.music.playlist_name.to_uppercase()))
                        .truncate()
                        .font(TextStyle::new(7.0 * sc, 700.0).mono())
                        .color(header_title_fg),
                )
                .child(
                    text(status_right)
                        .font(TextStyle::new(6.8 * sc, 500.0).mono())
                        .color(header_meta_fg),
                ),
        )
        .child(
            el().w_full()
                .grow(1.0)
                .min_h(0.0)
                .padding(4.0 * sc)
                .child(list),
        )
}

fn view_with_skin(s: &WinampState, sk: &WinampSkin) -> El {
    let sc = if s.double_size.checked { 2.0 } else { 1.0 };
    let mut layer = OverlayLayer::new();

    let mut stack = col()
        .key("winamp-stack")
        .w_full()
        .h_full()
        .min_h(0.0)
        .fill(rgb(sk.chrome_dark))
        .child(
            row()
                .w_full()
                .center()
                .fill(rgb(sk.chrome_dark))
                .child(render_main_deck(s, sk, sc, &mut layer)),
        );

    if s.eq_open.checked {
        stack = stack.child(
            row()
                .w_full()
                .center()
                .fill(rgb(sk.chrome_dark))
                .child(render_eq_drawer(s, sk, sc)),
        );
    }
    if s.pl_open.checked {
        stack = stack.child(render_playlist_drawer(s, sk, sc));
    }

    root_with_layer(stack, layer)
}

pub fn view(s: &WinampState, _cx: &mut Cx<WinampState>) -> El {
    view_with_skin(s, &s.skin)
}

fn view_demo_0(s: &WinampState, _cx: &mut Cx<WinampState>) -> El {
    view_with_skin(s, s.demo_skins.first().unwrap_or(&s.skin))
}

fn view_demo_1(s: &WinampState, _cx: &mut Cx<WinampState>) -> El {
    view_with_skin(s, s.demo_skins.get(1).unwrap_or(&s.skin))
}

fn view_demo_2(s: &WinampState, _cx: &mut Cx<WinampState>) -> El {
    view_with_skin(s, s.demo_skins.get(2).unwrap_or(&s.skin))
}

fn view_demo_3(s: &WinampState, _cx: &mut Cx<WinampState>) -> El {
    view_with_skin(s, s.demo_skins.get(3).unwrap_or(&s.skin))
}

fn cli_arg(flag: &str) -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    args.windows(2).find(|w| w[0] == flag).map(|w| w[1].clone())
}

fn has_flag(flag: &str) -> bool {
    std::env::args().any(|a| a == flag)
}

fn parse_pos_arg() -> Option<(f32, f32)> {
    let raw = cli_arg("--pos")?;
    let (xs, ys) = raw.split_once(',')?;
    Some((xs.trim().parse().ok()?, ys.trim().parse().ok()?))
}

fn init_winamp() -> WinampState {
    let mut st = WinampState::default();
    if let Some(id) = cli_arg("--skin-id") {
        st.load_builtin_skin(&id);
    }
    if let Some(path) = cli_arg("--skin").map(PathBuf::from) {
        st.load_wsz_path(path);
    }
    if has_flag("--demo-all") {
        st.load_builtin_skin("base");
        st.demo_skins = vec![
            WinampSkin::builtin("classified"),
            WinampSkin::builtin("ampboy"),
            WinampSkin::builtin("mechanical"),
            WinampSkin::builtin("mountaindew"),
        ];
    }
    st
}

fn main() {
    rune::prewarm_gpu();

    let demo_all = has_flag("--demo-all");
    let no_mcp = has_flag("--no-mcp");
    let explicit_pos = parse_pos_arg();
    let main_title = if demo_all {
        "Winamp 2.91 (Original) — Apple Music"
    } else {
        "Winamp Classic — Apple Music"
    };

    let spec = AppSpec::<WinampState> {
        poll: Some(step_poll),
        scenes: &[
            ("base", |s| {
                s.load_builtin_skin("base");
                s.eq_open.checked = false;
                s.pl_open.checked = true;
            }),
            ("classified", |s| {
                s.load_builtin_skin("classified");
                s.eq_open.checked = false;
                s.pl_open.checked = true;
            }),
            ("ampboy", |s| {
                s.load_builtin_skin("ampboy");
                s.eq_open.checked = false;
                s.pl_open.checked = true;
            }),
            ("mechanical", |s| {
                s.load_builtin_skin("mechanical");
                s.eq_open.checked = false;
                s.pl_open.checked = true;
            }),
            ("mountaindew", |s| {
                s.load_builtin_skin("mountaindew");
                s.eq_open.checked = false;
                s.pl_open.checked = true;
            }),
            ("classic", |s| {
                s.load_builtin_skin("base");
                s.eq_open.checked = false;
                s.pl_open.checked = true;
            }),
            ("classic-full", |s| {
                s.load_builtin_skin("base");
                s.eq_open.checked = true;
                s.pl_open.checked = true;
            }),
            ("obsidian", |s| {
                s.load_builtin_skin("obsidian");
                s.eq_open.checked = false;
                s.pl_open.checked = true;
            }),
            ("amber", |s| {
                s.load_builtin_skin("amber");
                s.eq_open.checked = true;
                s.pl_open.checked = true;
            }),
            ("skin-menu", |s| {
                s.skin_picker.popup.open = true;
                s.skin_picker.roving.set_active("ampboy");
                s.eq_open.checked = false;
                s.pl_open.checked = true;
            }),
            ("wsz-roundtrip", |s| {
                let bytes = WinampSkin::export_theme_wsz(AMBER_THEME);
                s.skin = WinampSkin::from_wsz_bytes("Amber Studio (.wsz)".into(), &bytes).unwrap();
                s.eq_open.checked = false;
                s.pl_open.checked = true;
            }),
        ],
        ..AppSpec::new(main_title, (550.0, 464.0), init_winamp, view)
    };

    let app = App::new(spec);
    let handle = app.handle();
    app.on_ready(move |_| {
        if let Some((x, y)) = explicit_pos {
            handle.place(
                DisplayTarget::Primary,
                OverlayPlacement::Edge {
                    edge: ScreenEdge::Top,
                    margin: y,
                    align: Align::Start,
                    inset: x,
                },
            );
        } else if demo_all {
            // Arrange all 5 live Winamp skins in a 3+2 showcase grid sharing one Apple Music bridge!
            handle.place(
                DisplayTarget::Primary,
                OverlayPlacement::Edge {
                    edge: ScreenEdge::Top,
                    margin: 90.0,
                    align: Align::Start,
                    inset: 140.0,
                },
            );
            let extra: [(&str, &str, (f64, f64), fn(&WinampState, &mut Cx<WinampState>) -> El); 4] = [
                ("winamp-classified", "Winamp5 Classified v5.5 — Apple Music", (720.0, 90.0), view_demo_0),
                ("winamp-ampboy", "AMPBOY v2.0 — Apple Music", (1300.0, 90.0), view_demo_1),
                ("winamp-mechanical", "MechanicalMein — Apple Music", (430.0, 600.0), view_demo_2),
                ("winamp-mountaindew", "Mountain Dew — Apple Music", (1010.0, 600.0), view_demo_3),
            ];
            for (key, title, pos, view_fn) in extra {
                let win = handle.open_shared_window(SharedWindowSpec::new(
                    key,
                    title,
                    (550.0, 464.0),
                    view_fn,
                ));
                win.set_logical_position(pos);
            }
        }

        // 1. Connect live Apple Music background bridge
        let h_music = handle.clone();
        let client = AppleMusicClient::spawn(move |snap| {
            h_music.update(move |s, tx| {
                let became_playing =
                    snap.state == PlayState::Playing && s.transport.play_state != PlayState::Playing;
                s.apply_music_snapshot(snap);
                if became_playing {
                    tx.wake_at(tx.clock() + 1.0 / 30.0);
                }
            });
        });
        handle.update(move |s, tx| {
            s.client = client;
            tx.wake_at(tx.clock() + 1.0 / 30.0);
        });

        // 2. Spawn embedded MCP server on :7745 (unless --no-mcp)
        if !no_mcp {
            let cfg = McpConfig::on_port(
                std::env::var("WINAMP_MCP_PORT")
                    .ok()
                    .and_then(|p| p.parse().ok())
                    .unwrap_or(7745),
            );
            match ui_sdk_mcp::spawn_for_app(handle.clone(), cfg) {
                Ok(server) => {
                    eprintln!("winamp ui-sdk-mcp listening on {}", server.endpoint_url());
                    std::mem::forget(server);
                    handle.update(|s, _| s.mcp_online = true);
                }
                Err(err) => eprintln!("winamp mcp failed to bind: {err}"),
            }
        }
    })
    .run();
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::skin::{
        AMPBOY_WSZ, BASE_291_WSZ, CLASSIFIED_WSZ, MECHANICAL_WSZ, MOUNTAIN_DEW_WSZ, OBSIDIAN_THEME,
    };
    use rune::{Env, Runtime};
    use ui_sdk_mcp::{McpConfig, spawn_for_runner};
    use ui_sdk_rune::testing::{Pattern, check_pattern};

    #[test]
    fn all_five_bundled_wsz_skins_load_cleanly() {
        let bundles = [
            ("base", BASE_291_WSZ),
            ("classified", CLASSIFIED_WSZ),
            ("ampboy", AMPBOY_WSZ),
            ("mechanical", MECHANICAL_WSZ),
            ("mountaindew", MOUNTAIN_DEW_WSZ),
        ];
        for (name, bytes) in bundles {
            let loaded = WinampSkin::from_wsz_bytes(name.into(), bytes)
                .unwrap_or_else(|e| panic!("failed to load {name}: {e}"));
            assert_eq!(loaded.volume_frames.len(), 28);
            assert_eq!(loaded.balance_frames.len(), 28);
            assert!(loaded.eqmain.is_some(), "{name} should include EQMAIN.BMP");
        }
    }

    #[test]
    fn wsz_zip_skin_roundtrip_loads_all_sheets_and_colors() {
        let wsz_bytes = WinampSkin::export_theme_wsz(OBSIDIAN_THEME);
        let loaded = WinampSkin::from_wsz_bytes("Obsidian Custom".into(), &wsz_bytes).unwrap();
        assert_eq!(loaded.name, "Obsidian Custom");
        assert_eq!(loaded.volume_frames.len(), 28);
        assert_eq!(loaded.balance_frames.len(), 28);
        assert_eq!(loaded.pledit.normal, OBSIDIAN_THEME.led);
        let marquee = loaded.render_marquee("WINAMP LLAMA MIX", 0, 154);
        assert_eq!(marquee.size(), (154, 6));
    }

    #[test]
    fn winamp_primitives_pass_wai_aria_pattern_checks() {
        let mut rt = Runtime::new(
            WinampState::default(),
            view,
            (550.0, 464.0),
            Env {
                system_dark: true,
                scale: 2.0,
            },
        );
        check_pattern(&mut rt, "seek", Pattern::Slider).unwrap();
        check_pattern(&mut rt, "volume", Pattern::Slider).unwrap();
        check_pattern(&mut rt, "shuffle", Pattern::Switch).unwrap();
        check_pattern(&mut rt, "repeat", Pattern::Switch).unwrap();
        check_pattern(&mut rt, "skin", Pattern::SelectListbox).unwrap();
    }

    #[test]
    fn mcp_controls_winamp_playback_volume_shuffle_and_skin() {
        let state = Arc::new(Mutex::new(WinampState::default()));
        let st_exec = Arc::clone(&state);
        let exec = Arc::new(
            move |job: Box<dyn FnOnce(&mut WinampState, &mut Tx) + Send + 'static>| {
                let mut g = st_exec.lock().unwrap();
                let mut tx = Tx::default();
                job(&mut g, &mut tx);
            },
        );
        let server = spawn_for_runner(exec, McpConfig::on_port(0)).unwrap();
        let addr = server.addr();

        let post = |body: Value| -> Value {
            let payload = serde_json::to_vec(&body).unwrap();
            let mut stream = TcpStream::connect(addr).unwrap();
            let req = format!(
                "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                payload.len()
            );
            stream.write_all(req.as_bytes()).unwrap();
            stream.write_all(&payload).unwrap();
            let mut resp = String::new();
            stream.read_to_string(&mut resp).unwrap();
            let (_, json_body) = resp.split_once("\r\n\r\n").unwrap();
            serde_json::from_str(json_body).unwrap()
        };

        let act = post(json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "act",
                "arguments": {
                    "steps": [
                        { "ref": "Playback", "action": "pause" },
                        { "ref": "Volume", "action": "setValue", "args": [55] },
                        { "ref": "Shuffle", "action": "toggle" },
                        { "ref": "Skin", "action": "select", "args": ["obsidian"] }
                    ]
                }
            }
        }));
        assert_eq!(act["result"]["isError"], false);

        let g = state.lock().unwrap();
        assert_eq!(g.transport.play_state, PlayState::Paused);
        assert_eq!(g.volume.value(), 55.0);
        assert!(g.shuffle.checked);
        assert_eq!(g.skin.id, "obsidian");
        server.stop();
    }
}
