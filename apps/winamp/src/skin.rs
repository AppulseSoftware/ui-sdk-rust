//! Real Winamp 2.x `.wsz` skin loader + pixel-accurate built-in skins (`Classic 2.91`,
//! `Obsidian Metal`, `Amber Deck`) and dynamic bitmap renderers (`TEXT.BMP` marquee & `VISCOLOR.TXT`
//! spectrum analyzer / oscilloscope).

use std::collections::HashMap;
use std::io::{Cursor, Read, Write};
use std::path::Path;

use image::{ImageFormat, RgbaImage};
use rune::Pixels;
use zip::ZipArchive;

/// Raw RGBA8 sprite sheet kept in CPU memory for cropping and `TEXT.BMP` blitting.
#[derive(Clone)]
pub struct Sprite {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
}

impl Sprite {
    pub fn filled(w: u32, h: u32, color: [u8; 4]) -> Self {
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for _ in 0..(w * h) {
            rgba.extend_from_slice(&color);
        }
        Self { w, h, rgba }
    }

    pub fn from_rgba_image(img: RgbaImage) -> Self {
        let (w, h) = img.dimensions();
        Self {
            w,
            h,
            rgba: img.into_raw(),
        }
    }

    #[inline]
    pub fn put(&mut self, x: i32, y: i32, c: [u8; 4]) {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 {
            return;
        }
        let idx = ((y as u32 * self.w + x as u32) * 4) as usize;
        self.rgba[idx..idx + 4].copy_from_slice(&c);
    }

    #[inline]
    pub fn get(&self, x: u32, y: u32) -> [u8; 4] {
        if x >= self.w || y >= self.h {
            return [0, 0, 0, 255];
        }
        let idx = ((y * self.w + x) * 4) as usize;
        [
            self.rgba[idx],
            self.rgba[idx + 1],
            self.rgba[idx + 2],
            self.rgba[idx + 3],
        ]
    }

    pub fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: [u8; 4]) {
        for py in y..(y + h) {
            for px in x..(x + w) {
                self.put(px, py, c);
            }
        }
    }

    pub fn fill_grad_v(&mut self, x: i32, y: i32, w: i32, h: i32, top: [u8; 3], bot: [u8; 3]) {
        let denom = (h - 1).max(1) as f32;
        for row in 0..h {
            let t = row as f32 / denom;
            let c = lerp_rgb(top, bot, t);
            for px in x..(x + w) {
                self.put(px, y + row, [c[0], c[1], c[2], 255]);
            }
        }
    }

    pub fn bevel_raised(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        hi: [u8; 3],
        lo: [u8; 3],
    ) {
        let hi = [hi[0], hi[1], hi[2], 255];
        let lo = [lo[0], lo[1], lo[2], 255];
        for px in x..(x + w) {
            self.put(px, y, hi);
            self.put(px, y + h - 1, lo);
        }
        for py in y..(y + h) {
            self.put(x, py, hi);
            self.put(x + w - 1, py, lo);
        }
    }

    pub fn bevel_sunken(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        lo: [u8; 3],
        hi: [u8; 3],
    ) {
        self.bevel_raised(x, y, w, h, lo, hi);
    }

    pub fn blit(&mut self, src: &Sprite, sx: u32, sy: u32, w: u32, h: u32, dx: i32, dy: i32) {
        for row in 0..h {
            for col in 0..w {
                let c = src.get(sx + col, sy + row);
                if c[3] > 0 {
                    self.put(dx + col as i32, dy + row as i32, c);
                }
            }
        }
    }

    /// Crop `(x, y, w, h)` safely into a Rune GPU [`Pixels`] handle (clamps out-of-bounds cleanly).
    pub fn crop_pixels(&self, x: u32, y: u32, w: u32, h: u32) -> Pixels {
        let mut out = vec![0u8; (w * h * 4) as usize];
        for row in 0..h {
            let sy = (y + row).min(self.h.saturating_sub(1));
            for col in 0..w {
                let sx = (x + col).min(self.w.saturating_sub(1));
                let c = self.get(sx, sy);
                let idx = ((row * w + col) * 4) as usize;
                out[idx..idx + 4].copy_from_slice(&c);
            }
        }
        Pixels::from_rgba(w, h, out)
    }

    pub fn to_pixels(&self) -> Pixels {
        Pixels::from_rgba(self.w, self.h, self.rgba.clone())
    }

    pub fn encode_bmp(&self) -> Vec<u8> {
        let img = RgbaImage::from_raw(self.w, self.h, self.rgba.clone()).unwrap();
        let mut buf = Cursor::new(Vec::new());
        img.write_to(&mut buf, ImageFormat::Bmp).unwrap();
        buf.into_inner()
    }
}

#[inline]
fn lerp_rgb(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        (a[0] as f32 + (b[0] as f32 - a[0] as f32) * t).round() as u8,
        (a[1] as f32 + (b[1] as f32 - a[1] as f32) * t).round() as u8,
        (a[2] as f32 + (b[2] as f32 - a[2] as f32) * t).round() as u8,
    ]
}

#[derive(Clone, Copy, Debug)]
pub struct PleditColors {
    pub normal: [u8; 3],
    pub current: [u8; 3],
    pub normal_bg: [u8; 3],
    pub selected_bg: [u8; 3],
}

/// Complete Winamp 2.x skin ready for instant nearest-neighbor GPU rendering.
#[derive(Clone)]
pub struct WinampSkin {
    pub id: String,
    pub name: String,
    pub main: Pixels,
    pub eqmain: Option<Pixels>,
    pub titlebar_active: Pixels,
    pub titlebar_inactive: Pixels,
    /// `[Prev, Play, Pause, Stop, Next, Eject]`
    pub cbuttons_up: [Pixels; 6],
    pub cbuttons_down: [Pixels; 6],
    pub posbar_track: Pixels,
    pub posbar_thumb: Pixels,
    pub posbar_thumb_down: Pixels,
    pub volume_frames: Vec<Pixels>,
    pub volume_thumb: Pixels,
    pub balance_frames: Vec<Pixels>,
    pub balance_thumb: Pixels,
    pub repeat_off: Pixels,
    pub repeat_on: Pixels,
    pub shuffle_off: Pixels,
    pub shuffle_on: Pixels,
    pub eq_off: Pixels,
    pub eq_on: Pixels,
    pub pl_off: Pixels,
    pub pl_on: Pixels,
    pub stereo_on: Pixels,
    pub stereo_off: Pixels,
    pub mono_on: Pixels,
    pub mono_off: Pixels,
    pub play_icon: Pixels,
    pub pause_icon: Pixels,
    pub stop_icon: Pixels,
    /// `0..=9`, `10` = blank, `11` = minus (`9×13` each)
    pub numbers: [Pixels; 12],
    pub text_sheet: Sprite,
    pub vis_colors: [[u8; 3]; 24],
    pub pledit: PleditColors,
    pub chrome_dark: [u8; 3],
    pub chrome_mid: [u8; 3],
    pub chrome_hi: [u8; 3],
    pub lcd_bg: [u8; 3],
    pub accent_led: [u8; 3],
}

/// Color theme used to procedurally synthesize a spec-compliant Winamp 2.x skin sheet bundle.
#[derive(Clone, Copy)]
pub struct SkinTheme {
    pub id: &'static str,
    pub name: &'static str,
    pub body_top: [u8; 3],
    pub body_bot: [u8; 3],
    pub bevel_hi: [u8; 3],
    pub bevel_lo: [u8; 3],
    pub title_l: [u8; 3],
    pub title_r: [u8; 3],
    pub btn_top: [u8; 3],
    pub btn_bot: [u8; 3],
    pub btn_glyph: [u8; 3],
    pub lcd_bg: [u8; 3],
    pub led: [u8; 3],
    pub led_dim: [u8; 3],
    pub vis_peak: [u8; 3],
    pub vis_top: [u8; 3],
    pub vis_mid: [u8; 3],
    pub vis_bot: [u8; 3],
    pub pl_bg: [u8; 3],
    pub pl_sel: [u8; 3],
    pub pl_cur: [u8; 3],
}

pub const CLASSIC_THEME: SkinTheme = SkinTheme {
    id: "classic",
    name: "Winamp Classic 2.91",
    body_top: [44, 48, 66],
    body_bot: [26, 29, 41],
    bevel_hi: [92, 100, 128],
    bevel_lo: [12, 14, 20],
    title_l: [22, 34, 82],
    title_r: [56, 72, 118],
    btn_top: [168, 174, 190],
    btn_bot: [104, 110, 126],
    btn_glyph: [24, 28, 38],
    lcd_bg: [6, 8, 12],
    led: [0, 232, 72],
    led_dim: [8, 32, 16],
    vis_peak: [220, 230, 235],
    vis_top: [236, 48, 36],
    vis_mid: [238, 212, 38],
    vis_bot: [24, 214, 72],
    pl_bg: [8, 10, 16],
    pl_sel: [24, 46, 118],
    pl_cur: [255, 255, 255],
};

pub const OBSIDIAN_THEME: SkinTheme = SkinTheme {
    id: "obsidian",
    name: "Obsidian Metal",
    body_top: [38, 41, 48],
    body_bot: [22, 24, 29],
    bevel_hi: [82, 88, 100],
    bevel_lo: [10, 11, 14],
    title_l: [24, 30, 42],
    title_r: [46, 54, 70],
    btn_top: [82, 88, 100],
    btn_bot: [50, 54, 64],
    btn_glyph: [210, 224, 242],
    lcd_bg: [10, 12, 16],
    led: [88, 200, 255],
    led_dim: [14, 34, 48],
    vis_peak: [235, 246, 255],
    vis_top: [164, 122, 255],
    vis_mid: [78, 188, 255],
    vis_bot: [42, 224, 190],
    pl_bg: [12, 14, 18],
    pl_sel: [36, 62, 104],
    pl_cur: [232, 244, 255],
};

pub const AMBER_THEME: SkinTheme = SkinTheme {
    id: "amber",
    name: "Amber Hi-Fi Deck",
    body_top: [54, 46, 40],
    body_bot: [32, 27, 23],
    bevel_hi: [106, 92, 78],
    bevel_lo: [16, 13, 10],
    title_l: [58, 38, 20],
    title_r: [96, 66, 36],
    btn_top: [148, 132, 112],
    btn_bot: [92, 80, 68],
    btn_glyph: [28, 22, 16],
    lcd_bg: [14, 10, 6],
    led: [255, 178, 46],
    led_dim: [44, 28, 8],
    vis_peak: [255, 244, 214],
    vis_top: [255, 92, 36],
    vis_mid: [255, 178, 44],
    vis_bot: [228, 134, 26],
    pl_bg: [14, 10, 7],
    pl_sel: [92, 56, 22],
    pl_cur: [255, 242, 212],
};

pub const BASE_291_WSZ: &[u8] = include_bytes!("../skins/base-2.91.wsz");
pub const CLASSIFIED_WSZ: &[u8] = include_bytes!("../skins/Winamp5_Classified_v5.5.wsz");
pub const AMPBOY_WSZ: &[u8] = include_bytes!("../skins/AMPBOY.wsz");
pub const MECHANICAL_WSZ: &[u8] = include_bytes!("../skins/mechancialmein.wsz");
pub const MOUNTAIN_DEW_WSZ: &[u8] = include_bytes!("../skins/MountainDew.wsz");

impl WinampSkin {
    fn load_bundled_wsz(id: &str, name: &str, bytes: &[u8]) -> Self {
        Self::from_wsz_bytes(name.into(), bytes)
            .map(|mut s| {
                s.id = id.into();
                s
            })
            .unwrap_or_else(|_| Self::from_theme(CLASSIC_THEME))
    }

    pub fn builtin(id: &str) -> Self {
        match id {
            "base" | "classic" => Self::load_bundled_wsz("base", "Winamp 2.91 (Original)", BASE_291_WSZ),
            "classified" => Self::load_bundled_wsz("classified", "Winamp5 Classified v5.5", CLASSIFIED_WSZ),
            "ampboy" => Self::load_bundled_wsz("ampboy", "AMPBOY v2.0", AMPBOY_WSZ),
            "mechanical" => Self::load_bundled_wsz("mechanical", "MechanicalMein", MECHANICAL_WSZ),
            "mountaindew" => Self::load_bundled_wsz("mountaindew", "Mountain Dew", MOUNTAIN_DEW_WSZ),
            "obsidian" => Self::from_theme(OBSIDIAN_THEME),
            "amber" => Self::from_theme(AMBER_THEME),
            _ => Self::load_bundled_wsz("base", "Winamp 2.91 (Original)", BASE_291_WSZ),
        }
    }

    pub fn from_theme(theme: SkinTheme) -> Self {
        let sheets = synthesize_sheets(theme);
        Self::from_sheets(theme.id.into(), theme.name.into(), &sheets, theme)
    }

    /// Load any real Winamp 2.x `.wsz` (ZIP) skin file from disk.
    pub fn from_wsz_path(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Custom Skin")
            .to_owned();
        Self::from_wsz_bytes(name, &bytes)
    }

    /// Load a real Winamp 2.x `.wsz` skin from raw ZIP bytes. Missing sheets fall back gracefully
    /// to Classic 2.91 so partial/quirky community skins still render cleanly.
    pub fn from_wsz_bytes(name: String, bytes: &[u8]) -> Result<Self, String> {
        let mut archive =
            ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("invalid .wsz archive: {e}"))?;

        let mut files: HashMap<String, Vec<u8>> = HashMap::new();
        for i in 0..archive.len() {
            let Ok(mut entry) = archive.by_index(i) else {
                continue;
            };
            if entry.is_dir() {
                continue;
            }
            let base = entry
                .name()
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or(entry.name())
                .to_ascii_lowercase();
            let mut buf = Vec::new();
            if entry.read_to_end(&mut buf).is_ok() {
                files.insert(base, buf);
            }
        }

        let mut sheets = synthesize_sheets(CLASSIC_THEME);

        let load_img = |names: &[&str]| -> Option<Sprite> {
            for &n in names {
                if let Some(raw) = files.get(n)
                    && let Ok(img) = image::load_from_memory(raw)
                {
                    return Some(Sprite::from_rgba_image(img.to_rgba8()));
                }
            }
            None
        };

        if let Some(s) = load_img(&["main.bmp", "main.png"]) {
            sheets.main = s;
        }
        if let Some(s) = load_img(&["eqmain.bmp", "eqmain.png"]) {
            sheets.eqmain = Some(s);
        }
        if let Some(s) = load_img(&["titlebar.bmp", "titlebar.png"]) {
            sheets.titlebar = s;
        }
        if let Some(s) = load_img(&["cbuttons.bmp", "cbuttons.png"]) {
            sheets.cbuttons = s;
        }
        if let Some(s) = load_img(&["posbar.bmp", "posbar.png"]) {
            sheets.posbar = s;
        }
        if let Some(s) = load_img(&["volume.bmp", "volume.png"]) {
            sheets.volume = s;
        }
        if let Some(s) = load_img(&["balance.bmp", "balance.png"]) {
            sheets.balance = s;
        }
        if let Some(s) = load_img(&["shufrep.bmp", "shufrep.png"]) {
            sheets.shufrep = s;
        }
        if let Some(s) = load_img(&["monoster.bmp", "monoster.png"]) {
            sheets.monoster = s;
        }
        if let Some(s) = load_img(&["playpaus.bmp", "playpaus.png"]) {
            sheets.playpaus = s;
        }
        if let Some(s) = load_img(&["nums_ex.bmp", "numbers.bmp", "nums_ex.png", "numbers.png"]) {
            sheets.numbers = s;
        }
        if let Some(s) = load_img(&["text.bmp", "text.png"]) {
            sheets.text = s;
        }
        if let Some(raw) = files.get("viscolor.txt") {
            sheets.vis_colors = parse_viscolor(&String::from_utf8_lossy(raw), sheets.vis_colors);
        }
        if let Some(raw) = files.get("pledit.txt") {
            sheets.pledit = parse_pledit(&String::from_utf8_lossy(raw), sheets.pledit);
        }

        let id = format!(
            "wsz:{}",
            name.to_ascii_lowercase().replace(|c: char| !c.is_alphanumeric(), "-")
        );
        Ok(Self::from_sheets(id, name, &sheets, CLASSIC_THEME))
    }

    /// Export a built-in [`SkinTheme`] as a spec-compliant `.wsz` ZIP file (usable in Webamp/Winamp too!).
    pub fn export_theme_wsz(theme: SkinTheme) -> Vec<u8> {
        let sheets = synthesize_sheets(theme);
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut cursor);
            let opts = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);

            let entries: [(&str, Vec<u8>); 13] = [
                ("MAIN.BMP", sheets.main.encode_bmp()),
                ("TITLEBAR.BMP", sheets.titlebar.encode_bmp()),
                ("CBUTTONS.BMP", sheets.cbuttons.encode_bmp()),
                ("POSBAR.BMP", sheets.posbar.encode_bmp()),
                ("VOLUME.BMP", sheets.volume.encode_bmp()),
                ("BALANCE.BMP", sheets.balance.encode_bmp()),
                ("SHUFREP.BMP", sheets.shufrep.encode_bmp()),
                ("MONOSTER.BMP", sheets.monoster.encode_bmp()),
                ("PLAYPAUS.BMP", sheets.playpaus.encode_bmp()),
                ("NUMS_EX.BMP", sheets.numbers.encode_bmp()),
                ("TEXT.BMP", sheets.text.encode_bmp()),
                ("VISCOLOR.TXT", format_viscolor(&sheets.vis_colors).into_bytes()),
                ("PLEDIT.TXT", format_pledit(&sheets.pledit).into_bytes()),
            ];
            for (name, data) in entries {
                zip.start_file(name, opts).unwrap();
                zip.write_all(&data).unwrap();
            }
            zip.finish().unwrap();
        }
        cursor.into_inner()
    }

    fn from_sheets(id: String, name: String, s: &RawSheets, fallback_theme: SkinTheme) -> Self {
        let cbuttons_up = [
            s.cbuttons.crop_pixels(0, 0, 23, 18),
            s.cbuttons.crop_pixels(23, 0, 23, 18),
            s.cbuttons.crop_pixels(46, 0, 23, 18),
            s.cbuttons.crop_pixels(69, 0, 23, 18),
            s.cbuttons.crop_pixels(92, 0, 22, 18),
            s.cbuttons.crop_pixels(114, 0, 22, 16),
        ];
        let cbuttons_down = [
            s.cbuttons.crop_pixels(0, 18, 23, 18),
            s.cbuttons.crop_pixels(23, 18, 23, 18),
            s.cbuttons.crop_pixels(46, 18, 23, 18),
            s.cbuttons.crop_pixels(69, 18, 23, 18),
            s.cbuttons.crop_pixels(92, 18, 22, 18),
            s.cbuttons.crop_pixels(114, 16, 22, 16),
        ];

        let mut volume_frames = Vec::with_capacity(28);
        for i in 0..28u32 {
            volume_frames.push(s.volume.crop_pixels(0, i * 15, 68, 13));
        }
        let volume_thumb = if s.volume.h >= 433 {
            s.volume.crop_pixels(15, 422, 14, 11)
        } else {
            s.posbar.crop_pixels(248, 0, 14, 10)
        };

        let mut balance_frames = Vec::with_capacity(28);
        for i in 0..28u32 {
            balance_frames.push(s.balance.crop_pixels(9, i * 15, 38, 13));
        }
        let balance_thumb = if s.balance.h >= 433 {
            s.balance.crop_pixels(15, 422, 14, 11)
        } else {
            volume_thumb.clone()
        };

        let minus_fg = if s.pledit.normal != [0, 0, 0] {
            s.pledit.normal
        } else {
            fallback_theme.led
        };
        let numbers = std::array::from_fn(|i| {
            if i == 11 && s.numbers.w < 108 {
                let bg = s.numbers.get(94, 6);
                let mut sp = Sprite::filled(9, 13, [bg[0], bg[1], bg[2], 255]);
                sp.fill_rect(2, 6, 5, 1, [minus_fg[0], minus_fg[1], minus_fg[2], 255]);
                sp.to_pixels()
            } else {
                s.numbers.crop_pixels((i as u32) * 9, 0, 9, 13)
            }
        });

        // Sample average chrome tones from MAIN.BMP so EQ/PL drawers match any loaded .wsz skin!
        let sample_bg = s.main.get(10, 100);
        let sample_hi = s.main.get(2, 16);
        let chrome_mid = [sample_bg[0], sample_bg[1], sample_bg[2]];
        let chrome_dark = [
            chrome_mid[0].saturating_sub(18),
            chrome_mid[1].saturating_sub(18),
            chrome_mid[2].saturating_sub(18),
        ];
        let chrome_hi = [
            sample_hi[0].max(chrome_mid[0].saturating_add(28)),
            sample_hi[1].max(chrome_mid[1].saturating_add(28)),
            sample_hi[2].max(chrome_mid[2].saturating_add(28)),
        ];

        Self {
            id,
            name,
            main: s.main.crop_pixels(0, 0, 275, 116),
            eqmain: s.eqmain.as_ref().map(|e| e.crop_pixels(0, 0, 275, 116)),
            titlebar_active: s.titlebar.crop_pixels(27, 0, 275, 14),
            titlebar_inactive: s.titlebar.crop_pixels(27, 15, 275, 14),
            cbuttons_up,
            cbuttons_down,
            posbar_track: s.posbar.crop_pixels(0, 0, 248, 10),
            posbar_thumb: s.posbar.crop_pixels(248, 0, 29, 10),
            posbar_thumb_down: s.posbar.crop_pixels(278, 0, 29, 10),
            volume_frames,
            volume_thumb,
            balance_frames,
            balance_thumb,
            repeat_off: s.shufrep.crop_pixels(0, 0, 28, 15),
            repeat_on: s.shufrep.crop_pixels(0, 30, 28, 15),
            shuffle_off: s.shufrep.crop_pixels(28, 0, 47, 15),
            shuffle_on: s.shufrep.crop_pixels(28, 30, 47, 15),
            eq_off: s.shufrep.crop_pixels(0, 61, 23, 12),
            eq_on: s.shufrep.crop_pixels(0, 73, 23, 12),
            pl_off: s.shufrep.crop_pixels(23, 61, 23, 12),
            pl_on: s.shufrep.crop_pixels(23, 73, 23, 12),
            stereo_on: s.monoster.crop_pixels(0, 0, 29, 12),
            stereo_off: s.monoster.crop_pixels(0, 12, 29, 12),
            mono_on: s.monoster.crop_pixels(29, 0, 27, 12),
            mono_off: s.monoster.crop_pixels(29, 12, 27, 12),
            play_icon: s.playpaus.crop_pixels(0, 0, 9, 9),
            pause_icon: s.playpaus.crop_pixels(9, 0, 9, 9),
            stop_icon: s.playpaus.crop_pixels(18, 0, 9, 9),
            numbers,
            text_sheet: s.text.clone(),
            vis_colors: s.vis_colors,
            pledit: s.pledit,
            chrome_dark,
            chrome_mid,
            chrome_hi,
            lcd_bg: s.vis_colors[0],
            accent_led: if s.pledit.normal != [0, 0, 0] {
                s.pledit.normal
            } else {
                fallback_theme.led
            },
        }
    }

    /// Render scrolling text using the skin's `TEXT.BMP` (`5×6` glyph grid).
    pub fn render_marquee(&self, text: &str, scroll_px: i32, width: u32) -> Pixels {
        let bg = self.text_sheet.get(150, 0); // space glyph background pixel
        let mut canvas = Sprite::filled(width, 6, [bg[0], bg[1], bg[2], 255]);
        let chars: Vec<char> = text.to_ascii_uppercase().chars().collect();
        if chars.is_empty() {
            return canvas.to_pixels();
        }
        let total_w = (chars.len() as i32) * 5;
        let offset = if total_w > width as i32 {
            scroll_px.rem_euclid(total_w)
        } else {
            0
        };

        for pass in 0..2 {
            let base_x = -offset + pass * total_w;
            if pass == 1 && total_w <= width as i32 {
                break;
            }
            for (i, &ch) in chars.iter().enumerate() {
                let dx = base_x + i as i32 * 5;
                if dx + 5 < 0 || dx >= width as i32 {
                    continue;
                }
                let (gx, gy) = text_bmp_coords(ch);
                canvas.blit(&self.text_sheet, gx, gy, 5, 6, dx, 0);
            }
        }
        canvas.to_pixels()
    }

    /// Render a static `TEXT.BMP` string (used for bitrate `256` and sample rate `48`).
    pub fn render_bitmap_text(&self, text: &str, width: u32) -> Pixels {
        self.render_marquee(text, 0, width)
    }

    /// Render the iconic `76×16` Winamp visualizer (Spectrum Analyzer / Oscilloscope / Off)
    /// using the skin's `VISCOLOR.TXT` palette.
    pub fn render_visualizer(
        &self,
        bars: &[f32; 19],
        peaks: &[f32; 19],
        mode: VisMode,
        phase: f32,
    ) -> Pixels {
        let bg = self.vis_colors[0];
        let dot = self.vis_colors[1];
        let mut s = Sprite::filled(76, 16, [bg[0], bg[1], bg[2], 255]);

        // Classic subtle pixel grid dots
        for y in (1..16).step_by(2) {
            for x in (0..76).step_by(2) {
                s.put(x, y, [dot[0], dot[1], dot[2], 255]);
            }
        }

        match mode {
            VisMode::Off => {}
            VisMode::Spectrum => {
                for b in 0..19usize {
                    let x0 = (b * 4) as i32;
                    let height = (bars[b].clamp(0.0, 1.0) * 15.0).round() as i32;
                    for row in 0..height {
                        let y = 15 - row;
                        // VISCOLOR indices 2..=17 map top (index 2, red) -> bottom (index 17, green)
                        let color_idx = (2 + y as usize).clamp(2, 17);
                        let c = self.vis_colors[color_idx];
                        for dx in 0..3 {
                            s.put(x0 + dx, y, [c[0], c[1], c[2], 255]);
                        }
                    }
                    let peak_row = (peaks[b].clamp(0.0, 1.0) * 15.0).round() as i32;
                    if peak_row > 0 {
                        let py = (15 - peak_row).clamp(0, 15);
                        let pc = self.vis_colors[23];
                        for dx in 0..3 {
                            s.put(x0 + dx, py, [pc[0], pc[1], pc[2], 255]);
                        }
                    }
                }
            }
            VisMode::Oscilloscope => {
                let mut prev_y = 8i32;
                for x in 0..76i32 {
                    let band = ((x as usize) * 19 / 76).min(18);
                    let amp = bars[band] * 6.5;
                    let wave = ((x as f32 * 0.28 + phase * 6.0).sin() * 0.65
                        + (x as f32 * 0.62 - phase * 9.0).cos() * 0.35)
                        * amp;
                    let y = (8.0 + wave).round().clamp(1.0, 14.0) as i32;
                    let (lo, hi) = if y < prev_y { (y, prev_y) } else { (prev_y, y) };
                    let ci = 18 + (wave.abs() as usize).min(4);
                    let c = self.vis_colors[ci];
                    for py in lo..=hi {
                        s.put(x, py, [c[0], c[1], c[2], 255]);
                    }
                    prev_y = y;
                }
            }
        }

        s.to_pixels()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VisMode {
    #[default]
    Spectrum,
    Oscilloscope,
    Off,
}

impl VisMode {
    pub fn next(self) -> Self {
        match self {
            Self::Spectrum => Self::Oscilloscope,
            Self::Oscilloscope => Self::Off,
            Self::Off => Self::Spectrum,
        }
    }
}

// ─── Winamp 2.x TEXT.BMP Standard Character Coordinates ────────────────────────

fn text_bmp_coords(ch: char) -> (u32, u32) {
    match ch {
        'A'..='Z' => (((ch as u32) - ('A' as u32)) * 5, 0),
        '"' => (130, 0),
        '@' => (135, 0),
        '0'..='9' => (((ch as u32) - ('0' as u32)) * 5, 6),
        '.' | ':' => (60, 6),
        '(' => (65, 6),
        ')' => (70, 6),
        '-' => (75, 6),
        '\'' | '`' => (80, 6),
        '!' => (85, 6),
        '_' => (90, 6),
        '+' => (95, 6),
        '\\' => (100, 6),
        '/' => (105, 6),
        '[' => (110, 6),
        ']' => (115, 6),
        '^' => (120, 6),
        '&' => (125, 6),
        '%' => (130, 6),
        ',' => (135, 6),
        '=' => (140, 6),
        '$' => (145, 6),
        '#' => (150, 6),
        '?' => (15, 12),
        '*' => (20, 12),
        _ => (150, 0), // space
    }
}

// ─── VISCOLOR.TXT & PLEDIT.TXT Parsers ─────────────────────────────────────────

fn parse_viscolor(txt: &str, mut fallback: [[u8; 3]; 24]) -> [[u8; 3]; 24] {
    let mut idx = 0usize;
    for line in txt.lines() {
        if idx >= 24 {
            break;
        }
        let body = line.split("//").next().unwrap_or("").trim();
        if body.is_empty() {
            continue;
        }
        let nums: Vec<u8> = body
            .split([',', ' ', '\t'])
            .filter(|s| !s.is_empty())
            .filter_map(|s| s.parse::<u8>().ok())
            .collect();
        if nums.len() >= 3 {
            fallback[idx] = [nums[0], nums[1], nums[2]];
            idx += 1;
        }
    }
    fallback
}

fn format_viscolor(colors: &[[u8; 3]; 24]) -> String {
    let mut out = String::new();
    for [r, g, b] in colors {
        out.push_str(&format!("{r},{g},{b}\r\n"));
    }
    out
}

fn parse_hex_rgb(s: &str) -> Option<[u8; 3]> {
    let s = s.trim().trim_start_matches('#');
    if s.len() < 6 {
        return None;
    }
    let r = u8::from_str_radix(&s[0..2], 16).ok()?;
    let g = u8::from_str_radix(&s[2..4], 16).ok()?;
    let b = u8::from_str_radix(&s[4..6], 16).ok()?;
    Some([r, g, b])
}

fn parse_pledit(txt: &str, mut fallback: PleditColors) -> PleditColors {
    for line in txt.lines() {
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let Some(rgb) = parse_hex_rgb(v) else {
            continue;
        };
        match k.trim().to_ascii_lowercase().as_str() {
            "normal" => fallback.normal = rgb,
            "current" => fallback.current = rgb,
            "normalbg" => fallback.normal_bg = rgb,
            "selectedbg" => fallback.selected_bg = rgb,
            _ => {}
        }
    }
    fallback
}

fn format_pledit(p: &PleditColors) -> String {
    format!(
        "[Text]\r\nNormal=#{:02X}{:02X}{:02X}\r\nCurrent=#{:02X}{:02X}{:02X}\r\nNormalBG=#{:02X}{:02X}{:02X}\r\nSelectedBG=#{:02X}{:02X}{:02X}\r\nFont=Arial\r\n",
        p.normal[0], p.normal[1], p.normal[2],
        p.current[0], p.current[1], p.current[2],
        p.normal_bg[0], p.normal_bg[1], p.normal_bg[2],
        p.selected_bg[0], p.selected_bg[1], p.selected_bg[2],
    )
}

// ─── Procedural Pixel-Accurate Winamp 2.x Sprite Generator ─────────────────────

struct RawSheets {
    main: Sprite,
    eqmain: Option<Sprite>,
    titlebar: Sprite,
    cbuttons: Sprite,
    posbar: Sprite,
    volume: Sprite,
    balance: Sprite,
    shufrep: Sprite,
    monoster: Sprite,
    playpaus: Sprite,
    numbers: Sprite,
    text: Sprite,
    vis_colors: [[u8; 3]; 24],
    pledit: PleditColors,
}

fn synthesize_sheets(t: SkinTheme) -> RawSheets {
    let mut vis_colors = [[0u8; 3]; 24];
    vis_colors[0] = t.lcd_bg;
    vis_colors[1] = lerp_rgb(t.lcd_bg, t.bevel_hi, 0.25);
    for i in 0..16usize {
        let frac = i as f32 / 15.0;
        vis_colors[2 + i] = if frac < 0.5 {
            lerp_rgb(t.vis_top, t.vis_mid, frac * 2.0)
        } else {
            lerp_rgb(t.vis_mid, t.vis_bot, (frac - 0.5) * 2.0)
        };
    }
    for i in 0..5usize {
        vis_colors[18 + i] = lerp_rgb(t.led, t.vis_peak, i as f32 / 4.0);
    }
    vis_colors[23] = t.vis_peak;

    RawSheets {
        main: build_main_bmp(t),
        eqmain: None,
        titlebar: build_titlebar_bmp(t),
        cbuttons: build_cbuttons_bmp(t),
        posbar: build_posbar_bmp(t),
        volume: build_volume_bmp(t),
        balance: build_balance_bmp(t),
        shufrep: build_shufrep_bmp(t),
        monoster: build_monoster_bmp(t),
        playpaus: build_playpaus_bmp(t),
        numbers: build_numbers_bmp(t),
        text: build_text_bmp(t),
        vis_colors,
        pledit: PleditColors {
            normal: t.led,
            current: t.pl_cur,
            normal_bg: t.pl_bg,
            selected_bg: t.pl_sel,
        },
    }
}

fn build_main_bmp(t: SkinTheme) -> Sprite {
    let mut s = Sprite::filled(275, 116, [0, 0, 0, 255]);
    s.fill_grad_v(0, 0, 275, 116, t.body_top, t.body_bot);
    // Subtle brushed horizontal scanlines
    for y in (14..115).step_by(2) {
        for x in 1..274 {
            let c = s.get(x, y);
            s.put(x as i32, y as i32, [
                c[0].saturating_add(4),
                c[1].saturating_add(4),
                c[2].saturating_add(5),
                255,
            ]);
        }
    }
    // Outer metallic bevel
    s.bevel_raised(0, 0, 275, 116, t.bevel_hi, t.bevel_lo);
    s.bevel_raised(1, 14, 273, 101, lerp_rgb(t.body_top, t.bevel_hi, 0.4), t.bevel_lo);

    // Main left LCD cavity (play icon + time + 19-band spectrum analyzer)
    s.fill_rect(19, 21, 86, 42, [t.lcd_bg[0], t.lcd_bg[1], t.lcd_bg[2], 255]);
    s.bevel_sunken(18, 20, 88, 44, t.bevel_lo, t.bevel_hi);
    // Time colon dots
    let colon = [t.led[0], t.led[1], t.led[2], 255];
    s.fill_rect(72, 29, 2, 2, colon);
    s.fill_rect(72, 34, 2, 2, colon);

    // Song title marquee LCD cavity
    s.fill_rect(109, 23, 158, 14, [t.lcd_bg[0], t.lcd_bg[1], t.lcd_bg[2], 255]);
    s.bevel_sunken(108, 22, 160, 16, t.bevel_lo, t.bevel_hi);

    // Bitrate & Sample Rate LCD wells + tiny static labels
    s.fill_rect(109, 41, 19, 11, [t.lcd_bg[0], t.lcd_bg[1], t.lcd_bg[2], 255]);
    s.bevel_sunken(108, 40, 21, 13, t.bevel_lo, t.bevel_hi);
    s.fill_rect(154, 41, 14, 11, [t.lcd_bg[0], t.lcd_bg[1], t.lcd_bg[2], 255]);
    s.bevel_sunken(153, 40, 16, 13, t.bevel_lo, t.bevel_hi);

    // Tiny "kbps" & "kHz" engraved text beside wells
    draw_mini_word(&mut s, 131, 44, "KBPS", t.bevel_hi);
    draw_mini_word(&mut s, 171, 44, "KHZ", t.bevel_hi);

    // Clutterbar vertical strip on left of LCD (O A I D V)
    s.fill_rect(10, 22, 7, 41, [t.body_bot[0], t.body_bot[1], t.body_bot[2], 255]);
    s.bevel_sunken(9, 21, 9, 43, t.bevel_lo, t.bevel_hi);

    // Bottom transport well
    s.bevel_sunken(14, 86, 117, 22, t.bevel_lo, t.bevel_hi);
    s.bevel_sunken(135, 88, 24, 18, t.bevel_lo, t.bevel_hi);

    // Classic Winamp lightning emblem at bottom-right (253, 91)
    let bolt = [t.led[0], t.led[1], t.led[2], 255];
    for &(bx, by) in &[
        (258, 92), (257, 93), (256, 94), (255, 95), (256, 95), (257, 95), (258, 95),
        (257, 96), (256, 97), (255, 98), (254, 99),
    ] {
        s.put(bx, by, bolt);
    }

    s
}

fn build_titlebar_bmp(t: SkinTheme) -> Sprite {
    let mut s = Sprite::filled(344, 87, [0, 0, 0, 255]);
    // Active titlebar at (27, 0, 275, 14)
    for row in 0..2 {
        let y0 = row * 15;
        let left = if row == 0 { t.title_l } else { t.body_bot };
        let right = if row == 0 { t.title_r } else { t.body_top };
        for x in 0..275i32 {
            let c = lerp_rgb(left, right, x as f32 / 274.0);
            for y in 0..14i32 {
                s.put(27 + x, y0 + y, [c[0], c[1], c[2], 255]);
            }
        }
        // Horizontal double accent groove lines flanking "WINAMP"
        let line_c = if row == 0 { t.led } else { t.bevel_hi };
        let groove = [line_c[0], line_c[1], line_c[2], 255];
        for gx in 18..104 {
            s.put(27 + gx, y0 + 5, groove);
            s.put(27 + gx, y0 + 8, groove);
        }
        for gx in 168..244 {
            s.put(27 + gx, y0 + 5, groove);
            s.put(27 + gx, y0 + 8, groove);
        }
        draw_mini_word(
            &mut s,
            27 + 114,
            y0 + 4,
            "WINAMP",
            if row == 0 { [240, 246, 255] } else { t.bevel_hi },
        );
        s.bevel_raised(27, y0, 275, 14, t.bevel_hi, t.bevel_lo);
    }
    s
}

fn build_cbuttons_bmp(t: SkinTheme) -> Sprite {
    let mut s = Sprite::filled(136, 36, [0, 0, 0, 255]);
    let widths = [23, 23, 23, 23, 22, 22];
    let mut x = 0i32;
    for (idx, &w) in widths.iter().enumerate() {
        let h = if idx == 5 { 16 } else { 18 };
        for pressed in 0..2i32 {
            let y = pressed * h;
            if pressed == 0 {
                s.fill_grad_v(x, y, w, h, t.btn_top, t.btn_bot);
                s.bevel_raised(x, y, w, h, [235, 240, 248], t.bevel_lo);
            } else {
                s.fill_grad_v(x, y, w, h, t.btn_bot, t.btn_top);
                s.bevel_sunken(x, y, w, h, t.bevel_lo, [215, 220, 230]);
            }
            let cx = x + w / 2 + pressed;
            let cy = y + h / 2 + pressed;
            let g = [t.btn_glyph[0], t.btn_glyph[1], t.btn_glyph[2], 255];
            match idx {
                // Prev |<<
                0 => {
                    s.fill_rect(cx - 5, cy - 3, 2, 7, g);
                    draw_tri_left(&mut s, cx - 2, cy, 4, g);
                    draw_tri_left(&mut s, cx + 2, cy, 4, g);
                }
                // Play >
                1 => {
                    draw_tri_right(&mut s, cx - 2, cy, 5, g);
                }
                // Pause ||
                2 => {
                    s.fill_rect(cx - 4, cy - 3, 3, 7, g);
                    s.fill_rect(cx + 1, cy - 3, 3, 7, g);
                }
                // Stop []
                3 => {
                    s.fill_rect(cx - 3, cy - 3, 7, 7, g);
                }
                // Next >>|
                4 => {
                    draw_tri_right(&mut s, cx - 5, cy, 4, g);
                    draw_tri_right(&mut s, cx - 1, cy, 4, g);
                    s.fill_rect(cx + 4, cy - 3, 2, 7, g);
                }
                // Eject ^_
                5 => {
                    for row in 0..4i32 {
                        s.fill_rect(cx - row, cy - 4 + row, row * 2 + 1, 1, g);
                    }
                    s.fill_rect(cx - 4, cy + 2, 9, 2, g);
                }
                _ => {}
            }
        }
        x += w;
    }
    s
}

fn draw_tri_right(s: &mut Sprite, x: i32, cy: i32, size: i32, c: [u8; 4]) {
    for col in 0..size {
        let half = size - 1 - col;
        for py in (cy - half)..=(cy + half) {
            s.put(x + col, py, c);
        }
    }
}

fn draw_tri_left(s: &mut Sprite, x: i32, cy: i32, size: i32, c: [u8; 4]) {
    for col in 0..size {
        let half = col;
        for py in (cy - half)..=(cy + half) {
            s.put(x + col, py, c);
        }
    }
}

fn build_posbar_bmp(t: SkinTheme) -> Sprite {
    let mut s = Sprite::filled(307, 10, [0, 0, 0, 255]);
    s.fill_rect(0, 0, 248, 10, [t.lcd_bg[0], t.lcd_bg[1], t.lcd_bg[2], 255]);
    s.bevel_sunken(0, 0, 248, 10, t.bevel_lo, t.bevel_hi);
    // Subtle groove center line
    let mid = lerp_rgb(t.lcd_bg, t.led, 0.35);
    s.fill_rect(3, 4, 242, 2, [mid[0], mid[1], mid[2], 255]);

    // Thumb normal (248, 0, 29, 10) & pressed (278, 0, 29, 10)
    for (i, tx) in [248i32, 278i32].into_iter().enumerate() {
        let (a, b) = if i == 0 { (t.btn_top, t.btn_bot) } else { (t.btn_bot, t.btn_top) };
        s.fill_grad_v(tx, 0, 29, 10, a, b);
        s.bevel_raised(tx, 0, 29, 10, [235, 240, 248], t.bevel_lo);
        let grip = [t.btn_glyph[0], t.btn_glyph[1], t.btn_glyph[2], 255];
        for gx in [10, 14, 18] {
            s.fill_rect(tx + gx, 2, 1, 6, grip);
        }
    }
    s
}

fn build_volume_bmp(t: SkinTheme) -> Sprite {
    let mut s = Sprite::filled(68, 433, [0, 0, 0, 255]);
    for frame in 0..28i32 {
        let y0 = frame * 15;
        let frac = frame as f32 / 27.0;
        let color = if frac < 0.55 {
            lerp_rgb(t.vis_bot, t.vis_mid, frac / 0.55)
        } else {
            lerp_rgb(t.vis_mid, t.vis_top, (frac - 0.55) / 0.45)
        };
        s.fill_rect(0, y0, 68, 13, [t.lcd_bg[0], t.lcd_bg[1], t.lcd_bg[2], 255]);
        // Classic tapered Winamp volume wedge
        for x in 2..66i32 {
            let wedge_h = 2 + ((x - 2) * 8 / 64);
            let top_y = y0 + 11 - wedge_h;
            s.fill_rect(x, top_y, 1, wedge_h, [color[0], color[1], color[2], 255]);
        }
        s.bevel_sunken(0, y0, 68, 13, t.bevel_lo, t.bevel_hi);
    }
    // Thumb at (15, 422, 14, 11)
    s.fill_grad_v(15, 422, 14, 11, t.btn_top, t.btn_bot);
    s.bevel_raised(15, 422, 14, 11, [235, 240, 248], t.bevel_lo);
    s.fill_rect(21, 424, 2, 7, [t.btn_glyph[0], t.btn_glyph[1], t.btn_glyph[2], 255]);
    s
}

fn build_balance_bmp(t: SkinTheme) -> Sprite {
    let mut s = Sprite::filled(68, 433, [0, 0, 0, 255]);
    for frame in 0..28i32 {
        let y0 = frame * 15;
        let frac = frame as f32 / 27.0;
        let color = lerp_rgb(t.vis_bot, t.vis_top, frac);
        s.fill_rect(9, y0, 38, 13, [t.lcd_bg[0], t.lcd_bg[1], t.lcd_bg[2], 255]);
        s.fill_rect(11, y0 + 4, 34, 5, [color[0], color[1], color[2], 255]);
        s.bevel_sunken(9, y0, 38, 13, t.bevel_lo, t.bevel_hi);
    }
    s.fill_grad_v(15, 422, 14, 11, t.btn_top, t.btn_bot);
    s.bevel_raised(15, 422, 14, 11, [235, 240, 248], t.bevel_lo);
    s.fill_rect(21, 424, 2, 7, [t.btn_glyph[0], t.btn_glyph[1], t.btn_glyph[2], 255]);
    s
}

fn build_shufrep_bmp(t: SkinTheme) -> Sprite {
    let mut s = Sprite::filled(92, 85, [0, 0, 0, 255]);
    let draw_pill = |s: &mut Sprite, x: i32, y: i32, w: i32, h: i32, label: &str, on: bool| {
        s.fill_grad_v(x, y, w, h, t.btn_top, t.btn_bot);
        if on {
            s.bevel_sunken(x, y, w, h, t.bevel_lo, [220, 226, 236]);
        } else {
            s.bevel_raised(x, y, w, h, [232, 238, 246], t.bevel_lo);
        }
        // Little indicator LED bar on the right/top
        let led = if on { t.led } else { t.led_dim };
        s.fill_rect(x + 3, y + 2, w - 6, 2, [led[0], led[1], led[2], 255]);
        draw_mini_word(s, x + 4, y + h - 7, label, t.btn_glyph);
    };

    draw_pill(&mut s, 0, 0, 28, 15, "REP", false);
    draw_pill(&mut s, 0, 30, 28, 15, "REP", true);
    draw_pill(&mut s, 28, 0, 47, 15, "SHUFFLE", false);
    draw_pill(&mut s, 28, 30, 47, 15, "SHUFFLE", true);
    draw_pill(&mut s, 0, 61, 23, 12, "EQ", false);
    draw_pill(&mut s, 0, 73, 23, 12, "EQ", true);
    draw_pill(&mut s, 23, 61, 23, 12, "PL", false);
    draw_pill(&mut s, 23, 73, 23, 12, "PL", true);
    s
}

fn build_monoster_bmp(t: SkinTheme) -> Sprite {
    let mut s = Sprite::filled(58, 24, [0, 0, 0, 255]);
    let bg = [t.body_bot[0], t.body_bot[1], t.body_bot[2], 255];
    s.fill_rect(0, 0, 58, 24, bg);
    // Stereo sits in (0..29, 0..12) on / (0..29, 12..24) off; Mono sits in (29..56, 0..12) / (29..56, 12..24)
    draw_tight_word(&mut s, 2, 4, "STEREO", t.led);
    draw_tight_word(&mut s, 2, 16, "STEREO", t.led_dim);
    draw_tight_word(&mut s, 33, 4, "MONO", t.led);
    draw_tight_word(&mut s, 33, 16, "MONO", t.led_dim);
    s
}

/// Ultra-compact 3×5 word renderer (4px pitch) for tight Winamp badges like STEREO/MONO.
fn draw_tight_word(s: &mut Sprite, x: i32, y: i32, word: &str, rgb: [u8; 3]) {
    let fg = [rgb[0], rgb[1], rgb[2], 255];
    for (i, ch) in word.chars().enumerate() {
        let rows: [u8; 5] = match ch {
            'S' => [0b111, 0b100, 0b111, 0b001, 0b111],
            'T' => [0b111, 0b010, 0b010, 0b010, 0b010],
            'E' => [0b111, 0b100, 0b110, 0b100, 0b111],
            'R' => [0b110, 0b101, 0b110, 0b101, 0b101],
            'O' => [0b111, 0b101, 0b101, 0b101, 0b111],
            'M' => [0b101, 0b111, 0b101, 0b101, 0b101],
            'N' => [0b110, 0b101, 0b101, 0b101, 0b101],
            _ => [0; 5],
        };
        let gx = x + i as i32 * 4;
        for (ry, bits) in rows.iter().enumerate() {
            for rx in 0..3 {
                if (bits & (1 << (2 - rx))) != 0 {
                    s.put(gx + rx, y + ry as i32, fg);
                }
            }
        }
    }
}

fn build_playpaus_bmp(t: SkinTheme) -> Sprite {
    let mut s = Sprite::filled(42, 9, [t.lcd_bg[0], t.lcd_bg[1], t.lcd_bg[2], 255]);
    let g = [t.led[0], t.led[1], t.led[2], 255];
    let y = [t.vis_mid[0], t.vis_mid[1], t.vis_mid[2], 255];
    let r = [t.vis_top[0], t.vis_top[1], t.vis_top[2], 255];
    // Play (0,0)
    draw_tri_right(&mut s, 2, 4, 4, g);
    // Pause (9,0)
    s.fill_rect(11, 1, 2, 7, y);
    s.fill_rect(15, 1, 2, 7, y);
    // Stop (18,0)
    s.fill_rect(20, 2, 5, 5, r);
    s
}

/// Classic 7-segment `9×13` green LED digits `0..=9`, blank, minus.
fn build_numbers_bmp(t: SkinTheme) -> Sprite {
    let mut s = Sprite::filled(108, 13, [t.lcd_bg[0], t.lcd_bg[1], t.lcd_bg[2], 255]);
    // Segments: 0=top, 1=tl, 2=tr, 3=mid, 4=bl, 5=br, 6=bot
    let masks: [u8; 12] = [
        0b1110111, // 0
        0b0100100, // 1
        0b1011101, // 2
        0b1101101, // 3
        0b0101110, // 4
        0b1101011, // 5
        0b1111011, // 6
        0b0100101, // 7
        0b1111111, // 8
        0b1101111, // 9
        0b0000000, // blank
        0b0001000, // minus
    ];
    let on = [t.led[0], t.led[1], t.led[2], 255];
    let dim = [t.led_dim[0], t.led_dim[1], t.led_dim[2], 255];

    for (i, &m) in masks.iter().enumerate() {
        let x0 = (i as i32) * 9;
        let seg = |s: &mut Sprite, bit: u8, rx: i32, ry: i32, rw: i32, rh: i32| {
            let c = if (m & (1 << bit)) != 0 {
                on
            } else if i < 10 {
                dim
            } else {
                [t.lcd_bg[0], t.lcd_bg[1], t.lcd_bg[2], 255]
            };
            s.fill_rect(x0 + rx, ry, rw, rh, c);
        };
        seg(&mut s, 0, 2, 1, 5, 2);
        seg(&mut s, 1, 1, 2, 2, 4);
        seg(&mut s, 2, 6, 2, 2, 4);
        seg(&mut s, 3, 2, 6, 5, 1);
        seg(&mut s, 4, 1, 7, 2, 4);
        seg(&mut s, 5, 6, 7, 2, 4);
        seg(&mut s, 6, 2, 10, 5, 2);
    }
    s
}

/// Classic `5×6` pixel bitmap font in exact Winamp `TEXT.BMP` (`155×18`) layout.
fn build_text_bmp(t: SkinTheme) -> Sprite {
    let mut s = Sprite::filled(155, 18, [t.lcd_bg[0], t.lcd_bg[1], t.lcd_bg[2], 255]);
    let fg = [t.led[0], t.led[1], t.led[2], 255];

    for ch in 'A'..='Z' {
        let (x, y) = text_bmp_coords(ch);
        draw_glyph_4x5(&mut s, x as i32, y as i32, ch, fg);
    }
    for ch in [
        '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', '.', ':', '(', ')', '-', '\'', '!', '_',
        '+', '/', '[', ']', '&', '%', ',', '=', '$', '#', '*', '@', '"',
    ] {
        let (x, y) = text_bmp_coords(ch);
        draw_glyph_4x5(&mut s, x as i32, y as i32, ch, fg);
    }
    s
}

fn draw_mini_word(s: &mut Sprite, x: i32, y: i32, word: &str, rgb: [u8; 3]) {
    let fg = [rgb[0], rgb[1], rgb[2], 255];
    for (i, ch) in word.chars().enumerate() {
        draw_glyph_4x5(s, x + i as i32 * 5, y, ch, fg);
    }
}

/// Crisp 4×5 pixel bitmap font (fits cleanly inside Winamp's 5×6 cell with 1px spacing).
fn draw_glyph_4x5(s: &mut Sprite, x: i32, y: i32, ch: char, c: [u8; 4]) {
    let rows: [u8; 5] = match ch.to_ascii_uppercase() {
        'A' => [0b0110, 0b1001, 0b1111, 0b1001, 0b1001],
        'B' => [0b1110, 0b1001, 0b1110, 0b1001, 0b1110],
        'C' => [0b0111, 0b1000, 0b1000, 0b1000, 0b0111],
        'D' => [0b1110, 0b1001, 0b1001, 0b1001, 0b1110],
        'E' => [0b1111, 0b1000, 0b1110, 0b1000, 0b1111],
        'F' => [0b1111, 0b1000, 0b1110, 0b1000, 0b1000],
        'G' => [0b0111, 0b1000, 0b1011, 0b1001, 0b0111],
        'H' => [0b1001, 0b1001, 0b1111, 0b1001, 0b1001],
        'I' => [0b1110, 0b0100, 0b0100, 0b0100, 0b1110],
        'J' => [0b0111, 0b0010, 0b0010, 0b1010, 0b0100],
        'K' => [0b1001, 0b1010, 0b1100, 0b1010, 0b1001],
        'L' => [0b1000, 0b1000, 0b1000, 0b1000, 0b1111],
        'M' => [0b1001, 0b1111, 0b1001, 0b1001, 0b1001],
        'N' => [0b1001, 0b1101, 0b1011, 0b1001, 0b1001],
        'O' => [0b0110, 0b1001, 0b1001, 0b1001, 0b0110],
        'P' => [0b1110, 0b1001, 0b1110, 0b1000, 0b1000],
        'Q' => [0b0110, 0b1001, 0b1001, 0b1011, 0b0111],
        'R' => [0b1110, 0b1001, 0b1110, 0b1010, 0b1001],
        'S' => [0b0111, 0b1000, 0b0110, 0b0001, 0b1110],
        'T' => [0b1110, 0b0100, 0b0100, 0b0100, 0b0100],
        'U' => [0b1001, 0b1001, 0b1001, 0b1001, 0b0110],
        'V' => [0b1001, 0b1001, 0b1001, 0b0110, 0b0110],
        'W' => [0b1001, 0b1001, 0b1001, 0b1111, 0b0110],
        'X' => [0b1001, 0b0110, 0b0110, 0b0110, 0b1001],
        'Y' => [0b1001, 0b1001, 0b0110, 0b0100, 0b0100],
        'Z' => [0b1111, 0b0010, 0b0100, 0b1000, 0b1111],
        '0' => [0b0110, 0b1011, 0b1101, 0b1001, 0b0110],
        '1' => [0b0100, 0b1100, 0b0100, 0b0100, 0b1110],
        '2' => [0b1110, 0b0001, 0b0110, 0b1000, 0b1111],
        '3' => [0b1110, 0b0001, 0b0110, 0b0001, 0b1110],
        '4' => [0b1001, 0b1001, 0b1111, 0b0001, 0b0001],
        '5' => [0b1111, 0b1000, 0b1110, 0b0001, 0b1110],
        '6' => [0b0111, 0b1000, 0b1110, 0b1001, 0b0110],
        '7' => [0b1111, 0b0001, 0b0010, 0b0100, 0b0100],
        '8' => [0b0110, 0b1001, 0b0110, 0b1001, 0b0110],
        '9' => [0b0110, 0b1001, 0b0111, 0b0001, 0b1110],
        '-' => [0b0000, 0b0000, 0b1110, 0b0000, 0b0000],
        '.' => [0b0000, 0b0000, 0b0000, 0b0000, 0b0100],
        ':' => [0b0000, 0b0100, 0b0000, 0b0100, 0b0000],
        ',' => [0b0000, 0b0000, 0b0000, 0b0100, 0b1000],
        '(' => [0b0010, 0b0100, 0b0100, 0b0100, 0b0010],
        ')' => [0b0100, 0b0010, 0b0010, 0b0010, 0b0100],
        '[' => [0b0110, 0b0100, 0b0100, 0b0100, 0b0110],
        ']' => [0b0110, 0b0010, 0b0010, 0b0010, 0b0110],
        '/' => [0b0001, 0b0010, 0b0100, 0b1000, 0b0000],
        '!' => [0b0100, 0b0100, 0b0100, 0b0000, 0b0100],
        '*' => [0b1010, 0b0100, 0b1110, 0b0100, 0b1010],
        '+' => [0b0000, 0b0100, 0b1110, 0b0100, 0b0000],
        '&' => [0b0100, 0b1010, 0b0100, 0b1010, 0b0101],
        '\'' => [0b0100, 0b0100, 0b0000, 0b0000, 0b0000],
        '_' => [0b0000, 0b0000, 0b0000, 0b0000, 0b1111],
        '#' => [0b0101, 0b1111, 0b0101, 0b1111, 0b0101],
        _ => [0; 5],
    };
    for (ry, bits) in rows.iter().enumerate() {
        for rx in 0..4 {
            if (bits & (1 << (3 - rx))) != 0 {
                s.put(x + rx, y + ry as i32, c);
            }
        }
    }
}
