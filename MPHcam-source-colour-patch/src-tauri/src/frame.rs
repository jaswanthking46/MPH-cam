//! Decoded NV12 picture → BGR frame of the virtual camera: color conversion, scaling to fit
//! with black bars, optional picture adjustments, rotation and mirroring.

use fast_image_resize::images::{Image, ImageRef};
use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer};
use yuvutils_rs::{YuvBiPlanarImage, YuvConversionMode, YuvRange, YuvStandardMatrix};

/// How the YUV values are to be read. Phones (OnePlus 11R included) send full-range BT.601,
/// which is also the fallback when the decoder does not report it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColorInfo {
    pub full_range: bool,
    pub bt709: bool,
}

impl Default for ColorInfo {
    fn default() -> Self {
        Self { full_range: true, bt709: false }
    }
}

/// Simple picture adjustments, each from -100 to 100. All zero leaves the picture untouched
/// and costs nothing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ColorAdjust {
    /// Lifts or deepens the mid tones; black stays black and white stays white.
    #[serde(deserialize_with = "lenient_percent")]
    pub brightness: i8,
    #[serde(deserialize_with = "lenient_percent")]
    pub contrast: i8,
    /// -100 is black and white.
    #[serde(deserialize_with = "lenient_percent")]
    pub saturation: i8,
    /// Positive is warmer (towards orange), negative cooler (towards blue).
    #[serde(deserialize_with = "lenient_percent")]
    pub warmth: i8,
}

/// Any number (or null) reads as a value from -100 to 100, so one odd value in settings.json
/// does not throw all the other settings away.
fn lenient_percent<'de, D: serde::Deserializer<'de>>(d: D) -> Result<i8, D::Error> {
    let v: Option<f64> = serde::Deserialize::deserialize(d)?;
    Ok(v.filter(|v| v.is_finite()).map_or(0, |v| v.round().clamp(-100.0, 100.0) as i8))
}

impl ColorAdjust {
    pub fn is_neutral(&self) -> bool {
        *self == Self::default()
    }

    pub fn clamped(self) -> Self {
        let c = |v: i8| v.clamp(-100, 100);
        Self { brightness: c(self.brightness), contrast: c(self.contrast), saturation: c(self.saturation), warmth: c(self.warmth) }
    }

    /// Four bytes in one word, for handing to the pipeline thread without a lock.
    pub fn to_bits(self) -> u32 {
        u32::from_le_bytes([self.brightness as u8, self.contrast as u8, self.saturation as u8, self.warmth as u8])
    }

    pub fn from_bits(bits: u32) -> Self {
        let [b, c, s, w] = bits.to_le_bytes().map(|v| v as i8);
        Self { brightness: b, contrast: c, saturation: s, warmth: w }
    }
}

/// Colour grade presets, applied on top of the user's `ColorAdjust` sliders. Each preset
/// scales the same curves the sliders drive, so filters and manual adjustment compose
/// instead of replacing each other. `Mono` is the saturation‑0 preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FilterPreset {
    #[default]
    None,
    Natural,
    Vivid,
    Portrait,
    Night,
    Vintage,
    Mono,
    Warm,
    Cool,
    Dramatic,
    /// Filmic grade without cropping: gentle S-curve, lifted blacks, protected skin.
    Cinematic,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct FilterParams {
    gamma_mul: f32,
    contrast_mul: f32,
    saturation_mul: f32,
    /// -1..1, scaled like the warmth slider (100 = a fifth of the chroma reach).
    warmth: f32,
    /// Fraction the black point is lifted towards mid grey (film look).
    black_lift: f32,
    /// Fraction the white point is pulled down (highlight roll-off); 0 = off.
    white_soften: f32,
}

impl FilterPreset {
    pub fn id(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Natural => "natural",
            Self::Vivid => "vivid",
            Self::Portrait => "portrait",
            Self::Night => "night",
            Self::Vintage => "vintage",
            Self::Mono => "mono",
            Self::Warm => "warm",
            Self::Cool => "cool",
            Self::Dramatic => "dramatic",
            Self::Cinematic => "cinematic",
        }
    }

    pub fn from_id(id: &str) -> Self {
        match id {
            "vivid" => Self::Vivid,
            "portrait" => Self::Portrait,
            "night" => Self::Night,
            "vintage" => Self::Vintage,
            "mono" => Self::Mono,
            "warm" => Self::Warm,
            "cool" => Self::Cool,
            "dramatic" => Self::Dramatic,
            "cinematic" => Self::Cinematic,
            "natural" => Self::Natural,
            _ => Self::None,
        }
    }

    pub const ALL: [Self; 11] = [
        Self::None,
        Self::Vivid,
        Self::Portrait,
        Self::Night,
        Self::Vintage,
        Self::Mono,
        Self::Warm,
        Self::Cool,
        Self::Dramatic,
        Self::Cinematic,
        Self::Natural,
    ];

    fn bits(self) -> u64 {
        match self {
            Self::None => 0,
            Self::Natural => 10,
            Self::Vivid => 1,
            Self::Portrait => 2,
            Self::Night => 3,
            Self::Vintage => 4,
            Self::Mono => 5,
            Self::Warm => 6,
            Self::Cool => 7,
            Self::Dramatic => 8,
            Self::Cinematic => 9,
        }
    }

    fn from_bits(bits: u64) -> Self {
        Self::ALL.get(bits as usize).copied().unwrap_or_default()
    }

    fn params(self) -> FilterParams {
        let p = |gamma_mul, contrast_mul, saturation_mul, warmth, black_lift| FilterParams {
            gamma_mul,
            contrast_mul,
            saturation_mul,
            warmth,
            black_lift,
            white_soften: 0.0,
        };
        match self {
            Self::None | Self::Natural => p(1.0, 1.0, 1.0, 0.0, 0.0),
            Self::Vivid => p(1.0, 1.08, 1.35, 0.02, 0.0),
            Self::Portrait => p(0.96, 0.96, 1.08, 0.06, 0.02),
            Self::Night => p(0.88, 1.05, 0.92, 0.05, 0.03),
            Self::Vintage => p(1.08, 0.90, 0.72, 0.22, 0.10),
            Self::Mono => p(1.0, 1.06, 0.0, 0.0, 0.0),
            Self::Warm => p(1.0, 1.02, 1.10, 0.30, 0.0),
            Self::Cool => p(1.0, 1.03, 1.05, -0.30, 0.0),
            Self::Dramatic => p(1.05, 1.22, 1.18, 0.03, 0.0),
            // Filmic without cropping: lifted blacks, softened whites (highlight
            // roll-off), mild contrast, slightly muted saturation; skin stays protected.
            Self::Cinematic => FilterParams {
                gamma_mul: 1.02,
                contrast_mul: 1.04,
                saturation_mul: 0.94,
                warmth: 0.025,
                black_lift: 0.035,
                white_soften: 0.22,
            },
        }
    }
}

/// PC-side picture enhancement beyond `ColorAdjust`: a filter preset, beauty smoothing
/// (0..100, softens fine detail/noise by blending a downscaled copy), automatic level
/// grading (black/white points tracked from the frame histogram), and view-center
/// smoothing for steadier pans. All live-switchable, like mirror/rotation/color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Enhance {
    pub filter: FilterPreset,
    pub beauty: u8,
    pub auto: bool,
    pub stabilize: bool,
    /// 2.39:1 cinematic bars in the frame converter's placement (no aspect crop games:
    /// picture and bars share the output frame, bars painted black on geometry change).
    pub letterbox: bool,
}

impl Enhance {
    pub fn to_bits(self) -> u64 {
        self.filter.bits()
            | ((self.beauty.min(100) as u64) << 8)
            | ((self.auto as u64) << 16)
            | ((self.stabilize as u64) << 17)
            | ((self.letterbox as u64) << 18)
    }

    pub fn from_bits(bits: u64) -> Self {
        Self {
            filter: FilterPreset::from_bits(bits & 0xff),
            beauty: ((bits >> 8) & 0xff) as u8,
            auto: bits & (1 << 16) != 0,
            stabilize: bits & (1 << 17) != 0,
            letterbox: bits & (1 << 18) != 0,
        }
    }

}

/// Lookup tables for `ColorAdjust` plus the filter preset and auto levels: one for Y
/// (unless it stays as it is), one each for U and V. The key carries the auto black/
/// white points (rounded) so a moving histogram only rebuilds the tables when they move.
struct ColorLuts {
    key: (ColorAdjust, bool, FilterPreset, i32, i32),
    y: Option<[u8; 256]>,
    u: [u8; 256],
    v: [u8; 256],
    /// Saturation stays 1 and warmth stays 0, so the UV plane can be used unchanged.
    chroma_neutral: bool,
}

impl ColorLuts {
    fn new(adjust: ColorAdjust, full_range: bool, filter: FilterPreset, auto: Option<(f32, f32)>) -> Self {
        // Nominal black and white of Y, and the reach of U/V around 128. Auto grading
        // reads the tracked percentiles as the input range and stretches them onto the
        // nominal output range.
        let (out_black, out_white, chroma) = if full_range { (0.0, 255.0, 127.5) } else { (16.0, 235.0, 112.0) };
        let (mut black, mut white) = (out_black, out_white);
        let (black_q, white_q) = match auto {
            Some((b, w)) => {
                black = (out_black * 0.60 + b * 0.40).clamp(0.0, 200.0);
                white = (out_white * 0.60 + w * 0.40).clamp(black + 48.0, 255.0);
                (black.round() as i32, white.round() as i32)
            }
            None => (0, 0),
        };
        let mut f = filter.params();
        // Strong Auto v2: histogram stretch plus a mild highlight roll-off and shadow
        // lift, so expanded highlights do not clip and blacks keep some detail.
        if auto.is_some() {
            f.black_lift = f.black_lift.max(0.02);
            f.white_soften = f.white_soften.max(0.12);
        }
        let gamma = 2f32.powf(-adjust.brightness as f32 / 100.0) * f.gamma_mul;
        let contrast = 2f32.powf(adjust.contrast as f32 / 100.0) * f.contrast_mul;
        let lift = f.black_lift;
        let y = (adjust.brightness != 0 || adjust.contrast != 0 || !matches!(filter, FilterPreset::Natural | FilterPreset::None) || auto.is_some()).then(|| {
            std::array::from_fn(|i| {
                let t = ((i as f32 - black) / (white - black)).clamp(0.0, 1.0);
                let t = t.powf(gamma);
                // Gentle S-curve (smoothstep blend) for filmic presets: deeper mids
                // fall, highlights roll off instead of clipping.
                let t = if f.white_soften > 0.0 {
                    let shoulder = if t > 0.65 {
                        let x = (t - 0.65) / 0.35;
                        0.65 + 0.35 * (1.0 - (1.0 - x).powi(2))
                    } else { t };
                    t * (1.0 - f.white_soften) + shoulder * f.white_soften
                } else {
                    t
                };
                // Contrast first, clamp, then lift blacks so a lifted black never clips to 0.
                let t = ((t - 0.5) * contrast + 0.5).clamp(0.0, 1.0);
                let t = t * (1.0 - lift) + lift * 0.5;
                (out_black + t * (out_white - out_black)).round().clamp(0.0, 255.0) as u8
            })
        });
        let saturation = ((1.0 + adjust.saturation as f32 / 100.0) * f.saturation_mul).clamp(0.0, 2.5);
        // Auto grading never pushes saturation past a mild cap.
        let saturation = if auto.is_some() { saturation.min(1.15) } else { saturation };
        // At 100 a fifth of the full chroma reach: clearly warm, not orange.
        let shift = (adjust.warmth as f32 / 100.0 + f.warmth) * 0.2 * chroma;
        let chroma_lut = |shift: f32| -> [u8; 256] {
            std::array::from_fn(|i| (128.0 + (i as f32 - 128.0) * saturation + shift).round().clamp(0.0, 255.0) as u8)
        };
        Self {
            key: (adjust, full_range, filter, black_q, white_q),
            y,
            u: chroma_lut(-shift),
            v: chroma_lut(shift),
            chroma_neutral: (saturation - 1.0).abs() < 1e-6 && shift.abs() < 0.5,
        }
    }
}

/// A borrowed NV12 picture: Y plane, then interleaved UV at half resolution.
pub struct Nv12Frame<'a> {
    pub width: u32,
    pub height: u32,
    pub y: &'a [u8],
    pub y_stride: u32,
    pub uv: &'a [u8],
    pub uv_stride: u32,
    pub color: ColorInfo,
}

#[derive(Debug, thiserror::Error)]
pub enum FrameError {
    #[error("color conversion: {0}")]
    Yuv(#[from] yuvutils_rs::YuvError),
    #[error("scaling: {0}")]
    Resize(String),
}

/// Where the picture lands inside the output frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placement {
    pub width: u32,
    pub height: u32,
    pub x: u32,
    pub y: u32,
}

/// Digital (PC-side) view zoom bounds: 1x is the whole picture, 8x the most magnification.
/// This is separate from the phone's own zoom, which the buttons and presets drive.
pub const VIEW_ZOOM_MIN: f32 = 1.0;
pub const VIEW_ZOOM_MAX: f32 = 8.0;

/// A view (zoom, center x, center y in the rotated picture, each center coordinate
/// 0..=1 across the picture) with every value made safe: non-finite zoom means 1x,
/// zoom below 1x means the whole picture centered, and the center stays where the
/// whole crop window fits inside the picture.
pub fn sanitize_view(zoom: f32, cx: f32, cy: f32) -> (f32, f32, f32) {
    let zoom = if zoom.is_finite() { zoom.clamp(VIEW_ZOOM_MIN, VIEW_ZOOM_MAX) } else { VIEW_ZOOM_MIN };
    if zoom <= VIEW_ZOOM_MIN {
        return (VIEW_ZOOM_MIN, 0.5, 0.5);
    }
    let clamp_center = |v: f32| {
        if v.is_finite() {
            let half = 0.5 / zoom;
            v.clamp(half, 1.0 - half)
        } else {
            0.5
        }
    };
    (zoom, clamp_center(cx), clamp_center(cy))
}

/// The crop window `sanitize_view` selects inside a picture of `pic_w`x`pic_h`:
/// `(x, y, width, height)` in pixels. At 1x it is the whole picture.
pub fn view_rect(pic_w: u32, pic_h: u32, zoom: f32, cx: f32, cy: f32) -> (u32, u32, u32, u32) {
    let (zoom, cx, cy) = sanitize_view(zoom, cx, cy);
    if zoom <= VIEW_ZOOM_MIN || pic_w == 0 || pic_h == 0 {
        return (0, 0, pic_w, pic_h);
    }
    let w = ((pic_w as f32 / zoom).round() as u32).clamp(1, pic_w);
    let h = ((pic_h as f32 / zoom).round() as u32).clamp(1, pic_h);
    let x = ((cx * pic_w as f32) - w as f32 / 2.0).round().clamp(0.0, (pic_w - w) as f32) as u32;
    let y = ((cy * pic_h as f32) - h as f32 / 2.0).round().clamp(0.0, (pic_h - h) as f32) as u32;
    (x, y, w, h)
}

/// Largest rectangle with the source aspect ratio that fits the output, centered.
pub fn fit(src_w: u32, src_h: u32, out_w: u32, out_h: u32) -> Placement {
    let (w, h) = if src_w as u64 * out_h as u64 > src_h as u64 * out_w as u64 {
        (out_w, ((src_h as u64 * out_w as u64 + src_w as u64 / 2) / src_w as u64) as u32)
    } else {
        (((src_w as u64 * out_h as u64 + src_h as u64 / 2) / src_h as u64) as u32, out_h)
    };
    let (w, h) = (w.clamp(1, out_w), h.clamp(1, out_h));
    Placement { width: w, height: h, x: (out_w - w) / 2, y: (out_h - h) / 2 }
}

pub struct FrameConverter {
    out_width: u32,
    out_height: u32,
    mirror: bool,
    /// Clockwise degrees: 0, 90, 180 or 270.
    rotation: u16,
    placement: Option<Placement>,
    /// Digital view zoom and center (see `sanitize_view`), in the rotated picture.
    view_zoom: f32,
    view_cx: f32,
    view_cy: f32,
    /// Packed crop of the picture at the current view, and it scaled back up.
    viewed: Vec<u8>,
    view_scaled: Vec<u8>,
    enhance: Enhance,
    /// Tracked auto-grading black/white points (luma values) and whether the next
    /// estimate should set them directly instead of smoothing towards it.
    auto_black: f32,
    auto_white: f32,
    auto_init: bool,
    frame_count: u64,
    /// Stabilized (smoothed) view center; follows the target center when stabilizing.
    smooth_cx: f32,
    smooth_cy: f32,
    /// Beauty smoothing working planes.
    up_y: Vec<u8>,
    up_uv: Vec<u8>,
    color: ColorAdjust,
    luts: Option<ColorLuts>,
    adjusted_y: Vec<u8>,
    adjusted_uv: Vec<u8>,
    src_bgr: Vec<u8>,
    scaled_y: Vec<u8>,
    scaled_uv: Vec<u8>,
    out: Vec<u8>,
    /// Tightly packed copies of padded planes (see `convert`).
    packed_y: Vec<u8>,
    packed_uv: Vec<u8>,
    rotated: Vec<[u8; 3]>,
    resizer: Resizer,
}

impl FrameConverter {
    pub fn new(out_width: u32, out_height: u32) -> Self {
        Self {
            out_width,
            out_height,
            mirror: false,
            rotation: 0,
            placement: None,
            view_zoom: 1.0,
            view_cx: 0.5,
            view_cy: 0.5,
            viewed: Vec::new(),
            view_scaled: Vec::new(),
            enhance: Enhance::default(),
            auto_black: 0.0,
            auto_white: 255.0,
            auto_init: true,
            frame_count: 0,
            smooth_cx: 0.5,
            smooth_cy: 0.5,
            up_y: Vec::new(),
            up_uv: Vec::new(),
            color: ColorAdjust::default(),
            luts: None,
            adjusted_y: Vec::new(),
            adjusted_uv: Vec::new(),
            src_bgr: Vec::new(),
            scaled_y: Vec::new(),
            scaled_uv: Vec::new(),
            out: vec![0; out_width as usize * out_height as usize * 3],
            packed_y: Vec::new(),
            packed_uv: Vec::new(),
            rotated: Vec::new(),
            resizer: Resizer::new(),
        }
    }

    pub fn set_mirror(&mut self, mirror: bool) {
        self.mirror = mirror;
    }

    /// Clockwise degrees; anything but 90, 180 or 270 means no rotation.
    pub fn set_rotation(&mut self, degrees: u16) {
        self.rotation = if matches!(degrees, 90 | 180 | 270) { degrees } else { 0 };
    }

    pub fn set_color(&mut self, adjust: ColorAdjust) {
        self.color = adjust.clamped();
    }

    /// Digital view zoom and center in the rotated picture (0..=1 across it); see
    /// `sanitize_view` for clamping. Can change while streaming, like rotation.
    pub fn set_view(&mut self, zoom: f32, cx: f32, cy: f32) {
        let (zoom, cx, cy) = sanitize_view(zoom, cx, cy);
        self.view_zoom = zoom;
        self.view_cx = cx;
        self.view_cy = cy;
    }

    pub fn view(&self) -> (f32, f32, f32) {
        (self.view_zoom, self.view_cx, self.view_cy)
    }

    /// Filter preset, beauty, auto grading and stabilization; can change while streaming,
    /// like color. Enabling auto grading or stabilization starts from the current state
    /// (next histogram estimate sets the levels, smoothing starts at the current center).
    pub fn set_enhance(&mut self, enhance: Enhance) {
        if enhance.auto && !self.enhance.auto {
            self.auto_init = true;
        }
        if enhance.stabilize && !self.enhance.stabilize {
            self.smooth_cx = self.view_cx;
            self.smooth_cy = self.view_cy;
        }
        self.enhance = enhance;
    }

    pub fn enhance(&self) -> Enhance {
        self.enhance
    }

    /// The last output frame (black until the first `convert`).
    pub fn output(&self) -> &[u8] {
        &self.out
    }

    /// Darkens the last output frame in place; shown while the phone is disconnected.
    pub fn dim(&mut self) -> &[u8] {
        self.out.iter_mut().for_each(|p| *p /= 3);
        &self.out
    }

    pub fn convert(&mut self, frame: &Nv12Frame) -> Result<&[u8], FrameError> {
        let (w, h) = (frame.width, frame.height);
        let (y_plane, uv_plane) = if frame.y_stride == w && frame.uv_stride == w {
            (frame.y, frame.uv)
        } else {
            // yuvutils-rs 0.8 rejects an interleaved UV plane whose stride is wider than the
            // picture, which is what the decoder gives for 1080-wide video: stride 1088.
            pack(&mut self.packed_y, frame.y, frame.y_stride, w, h);
            pack(&mut self.packed_uv, frame.uv, frame.uv_stride, w.div_ceil(2) * 2, h.div_ceil(2));
            (&self.packed_y[..], &self.packed_uv[..])
        };

        let turned = matches!(self.rotation, 90 | 270);
        let mut place = if turned { fit(h, w, self.out_width, self.out_height) } else { fit(w, h, self.out_width, self.out_height) };
        if self.enhance.letterbox {
            // Cinematic 2.39:1: shrink the picture height to the bar-limited rect
            // (only when that actually adds bars; portrait frames keep their fit).
            let h239 = (place.width as f32 / 2.39).round() as u32;
            if h239 > 0 && h239 < place.height {
                place.y += (place.height - h239) / 2;
                place.height = h239;
            }
        }
        if self.placement != Some(place) {
            // Bars are only painted when the geometry changes; frames overwrite the picture area.
            self.out.fill(0);
            self.placement = Some(place);
        }

        // Work at the final size as early as possible: scale the NV12 planes (half the bytes
        // of BGR), convert the colors, and only then rotate the now small picture.
        let (sw, sh) = if turned { (place.height, place.width) } else { (place.width, place.height) };
        let (y_plane, uv_plane) = if (sw, sh) == (w, h) {
            (y_plane, uv_plane)
        } else {
            let r = &mut self.resizer;
            resize_plane(r, y_plane, (w, h), &mut self.scaled_y, (sw, sh), PixelType::U8)?;
            let (cw, ch, scw, sch) = (w.div_ceil(2), h.div_ceil(2), sw.div_ceil(2), sh.div_ceil(2));
            resize_plane(r, uv_plane, (cw, ch), &mut self.scaled_uv, (scw, sch), PixelType::U8x2)?;
            (&self.scaled_y[..], &self.scaled_uv[..])
        };

        // Auto grading: every 30th frame, track the luma percentiles and ease the
        // black/white points towards them, so exposure changes do not pump the picture.
        self.frame_count = self.frame_count.wrapping_add(1);
        if self.enhance.auto && self.frame_count % 30 == 1 {
            if let Some((b, w)) = auto_levels(y_plane, sw, sh) {
                if self.auto_init {
                    self.auto_black = b;
                    self.auto_white = w;
                    self.auto_init = false;
                } else {
                    self.auto_black += (b - self.auto_black) * 0.35;
                    self.auto_white += (w - self.auto_white) * 0.35;
                }
                if self.auto_white - self.auto_black < 48.0 {
                    self.auto_white = (self.auto_black + 48.0).min(255.0);
                    if self.auto_white - self.auto_black < 48.0 {
                        self.auto_black = self.auto_white - 48.0;
                    }
                }
            }
        }

        // Edge-aware luma smoothing. Preserve chroma and strong edges, with a
        // conservative strength outside the approximate skin chroma range.
        let beauty = self.enhance.beauty as f32 / 100.0 * 0.70;
        let beauty_on = beauty > 0.0 && sw >= 16 && sh >= 16;
        if beauty_on {
            let (w, h) = (sw as usize, sh as usize);
            self.up_y.clear();
            self.up_y.extend_from_slice(y_plane);
            self.up_uv.clear();
            self.up_uv.extend_from_slice(uv_plane);
            let cw = sw.div_ceil(2) as usize;
            for row in 1..h-1 {
                for col in 1..w-1 {
                    let i = row*w + col;
                    let center = y_plane[i] as i32;
                    let uv = ((row/2)*cw + col/2)*2;
                    let skin = (75..=135).contains(&uv_plane[uv]) && (130..=180).contains(&uv_plane[uv+1]);
                    let mut sum = 0;
                    let mut count = 0;
                    for j in [i-1, i+1, i-w, i+w] {
                        let delta = y_plane[j] as i32 - center;
                        if delta.abs() <= 18 {
                            sum += delta;
                            count += 1;
                        }
                    }
                    if count > 0 {
                        let strength = beauty * if skin { 1.0 } else { 0.25 };
                        self.up_y[i] = (center as f32 + sum as f32 / count as f32 * strength).round().clamp(0.0, 255.0) as u8;
                    }
                }
            }
        }
        let blend = |_orig: u8, soft: u8| soft;

        // Adjust the colors on the scaled NV12 planes: fewer pixels than the source, and half
        // the bytes of BGR.
        let auto_points = self.enhance.auto.then_some((self.auto_black, self.auto_white));
        let (y_plane, uv_plane) = if self.color.is_neutral() && matches!(self.enhance.filter, FilterPreset::Natural | FilterPreset::None) && auto_points.is_none() && !beauty_on {
            (y_plane, uv_plane)
        } else {
            let (bq, wq) = match auto_points {
                Some((b, w)) => {
                    let bb = b.clamp(0.0, 200.0);
                    (bb.round() as i32, w.clamp(bb + 48.0, 255.0).round() as i32)
                }
                None => (0, 0),
            };
            let key = (self.color, frame.color.full_range, self.enhance.filter, bq, wq);
            if self.luts.as_ref().is_none_or(|l| l.key != key) {
                self.luts = Some(ColorLuts::new(key.0, key.1, key.2, auto_points));
            }
            let luts = self.luts.as_ref().unwrap();
            let y_plane = match &luts.y {
                Some(lut) => {
                    self.adjusted_y.resize(y_plane.len(), 0);
                    if beauty_on {
                        for (dst, (&src, &soft)) in self.adjusted_y.iter_mut().zip(y_plane.iter().zip(&self.up_y)) {
                            *dst = lut[blend(src, soft) as usize];
                        }
                    } else {
                        for (dst, &src) in self.adjusted_y.iter_mut().zip(y_plane) {
                            *dst = lut[src as usize];
                        }
                    }
                    &self.adjusted_y[..]
                }
                None => {
                    if beauty_on {
                        self.adjusted_y.resize(y_plane.len(), 0);
                        for (dst, (&src, &soft)) in self.adjusted_y.iter_mut().zip(y_plane.iter().zip(&self.up_y)) {
                            *dst = blend(src, soft);
                        }
                        &self.adjusted_y[..]
                    } else {
                        y_plane
                    }
                }
            };
            let uv_plane = if luts.chroma_neutral && !beauty_on {
                uv_plane
            } else {
                self.adjusted_uv.resize(uv_plane.len(), 0);
                if beauty_on {
                    for (dst, (src, soft)) in self.adjusted_uv.chunks_exact_mut(2).zip(uv_plane.chunks_exact(2).zip(self.up_uv.chunks_exact(2))) {
                        dst[0] = if luts.chroma_neutral { blend(src[0], soft[0]) } else { luts.u[blend(src[0], soft[0]) as usize] };
                        dst[1] = if luts.chroma_neutral { blend(src[1], soft[1]) } else { luts.v[blend(src[1], soft[1]) as usize] };
                    }
                } else {
                    for (dst, src) in self.adjusted_uv.chunks_exact_mut(2).zip(uv_plane.chunks_exact(2)) {
                        dst[0] = luts.u[src[0] as usize];
                        dst[1] = luts.v[src[1] as usize];
                    }
                }
                &self.adjusted_uv[..]
            };
            (y_plane, uv_plane)
        };

        self.src_bgr.resize(sw as usize * sh as usize * 3, 0);
        let yuv = YuvBiPlanarImage {
            y_plane,
            y_stride: sw,
            uv_plane,
            uv_stride: sw.div_ceil(2) * 2,
            width: sw,
            height: sh,
        };
        let range = if frame.color.full_range { YuvRange::Full } else { YuvRange::Limited };
        let matrix = if frame.color.bt709 { YuvStandardMatrix::Bt709 } else { YuvStandardMatrix::Bt601 };
        yuvutils_rs::yuv_nv12_to_bgr(&yuv, &mut self.src_bgr, sw * 3, range, matrix, YuvConversionMode::Balanced)?;

        let picture: &[u8] = if self.rotation == 0 {
            &self.src_bgr
        } else {
            let (pixels, _) = self.src_bgr.as_chunks::<3>();
            rotate(pixels, sw as usize, sw as usize, sh as usize, self.rotation, &mut self.rotated);
            self.rotated.as_flattened()
        };

        // Digital view: crop the rotated picture to the view window and scale it back to
        // the picture size, where the copy below places (and optionally mirrors) it.
        // At 1x this is skipped entirely. Stabilization eases the center towards the
        // target so pan/tilt movements do not jitter; off, the center snaps to target.
        if !self.enhance.stabilize || self.view_zoom <= VIEW_ZOOM_MIN {
            self.smooth_cx = self.view_cx;
            self.smooth_cy = self.view_cy;
        } else {
            self.smooth_cx += (self.view_cx - self.smooth_cx) * 0.18;
            self.smooth_cy += (self.view_cy - self.smooth_cy) * 0.18;
        }
        let picture: &[u8] = if self.view_zoom <= VIEW_ZOOM_MIN {
            picture
        } else {
            let (x, y, w, h) = view_rect(place.width, place.height, self.view_zoom, self.smooth_cx, self.smooth_cy);
            let row = place.width as usize * 3;
            let src = &picture[y as usize * row + x as usize * 3..];
            pack(&mut self.viewed, src, place.width * 3, w * 3, h);
            let r = &mut self.resizer;
            resize_plane(r, &self.viewed, (w, h), &mut self.view_scaled, (place.width, place.height), PixelType::U8x3)?;
            &self.view_scaled[..]
        };

        let row_len = place.width as usize * 3;
        let out_row_len = self.out_width as usize * 3;
        for (row_idx, row) in picture.chunks_exact(row_len).enumerate() {
            let start = (place.y as usize + row_idx) * out_row_len + place.x as usize * 3;
            let dst = &mut self.out[start..start + row_len];
            if self.mirror {
                for (d, s) in dst.chunks_exact_mut(3).zip(row.chunks_exact(3).rev()) {
                    d.copy_from_slice(s);
                }
            } else {
                dst.copy_from_slice(row);
            }
        }
        Ok(&self.out)
    }
}

/// Scales a tight plane of `pixel`s from `src_size` into `dst` at `dst_size`.
fn resize_plane(
    resizer: &mut Resizer,
    src: &[u8],
    src_size: (u32, u32),
    dst: &mut Vec<u8>,
    dst_size: (u32, u32),
    pixel: PixelType,
) -> Result<(), FrameError> {
    let err = |e: &dyn std::fmt::Display| FrameError::Resize(e.to_string());
    dst.resize(dst_size.0 as usize * dst_size.1 as usize * pixel.size(), 0);
    let src = ImageRef::new(src_size.0, src_size.1, src, pixel).map_err(|e| err(&e))?;
    let mut dst = Image::from_slice_u8(dst_size.0, dst_size.1, dst, pixel).map_err(|e| err(&e))?;
    let options = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Bilinear));
    resizer.resize(&src, &mut dst, &options).map_err(|e| err(&e))
}

/// Rotates a `w`x`h` plane (rows `stride` elements apart) clockwise into a tight buffer.
/// Works in tiles so both the reads and the scattered writes stay in cache.
fn rotate<T: Copy + Default>(src: &[T], stride: usize, w: usize, h: usize, degrees: u16, dst: &mut Vec<T>) {
    const TILE: usize = 32;
    dst.clear();
    if degrees == 180 {
        // Upside down is the same pixels in reverse order: one linear pass.
        for row in src.chunks(stride).take(h).rev() {
            dst.extend(row[..w].iter().rev());
        }
        return;
    }
    dst.resize(w * h, T::default());
    for tile_y in (0..h).step_by(TILE) {
        for tile_x in (0..w).step_by(TILE) {
            for y in tile_y..(tile_y + TILE).min(h) {
                let row = &src[y * stride..y * stride + w];
                for x in tile_x..(tile_x + TILE).min(w) {
                    let i = if degrees == 90 { x * h + (h - 1 - y) } else { (w - 1 - x) * h + y };
                    dst[i] = row[x];
                }
            }
        }
    }
}

/// 1st/99th luma percentiles of a tight Y plane, sampled every 4th pixel: the auto
/// grading black/white points. `None` on an empty plane.
fn auto_levels(y: &[u8], w: u32, h: u32) -> Option<(f32, f32)> {
    let (w, h) = (w as usize, h as usize);
    if w == 0 || h == 0 || y.len() < w * h {
        return None;
    }
    let mut hist = [0u32; 256];
    let mut total = 0u32;
    for row in (0..h).step_by(4) {
        for &px in y[row * w..(row + 1) * w].iter().step_by(4) {
            hist[px as usize] += 1;
            total += 1;
        }
    }
    if total == 0 {
        return None;
    }
    let percentile = |frac: f32| {
        let want = ((total as f32 * frac).ceil() as u32).max(1);
        let mut acc = 0u32;
        for (value, &count) in hist.iter().enumerate() {
            acc += count;
            if acc >= want {
                return value as f32;
            }
        }
        255.0
    };
    Some((percentile(0.01), percentile(0.99)))
}

/// Copies `rows` rows of `row_len` bytes from a plane with `stride` into a tight buffer.
fn pack(dst: &mut Vec<u8>, src: &[u8], stride: u32, row_len: u32, rows: u32) {
    dst.clear();
    for row in src.chunks(stride as usize).take(rows as usize) {
        dst.extend_from_slice(&row[..row_len as usize]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Solid NV12 picture of one YUV color.
    fn solid(w: u32, h: u32, yuv: [u8; 3]) -> (Vec<u8>, Vec<u8>) {
        let y = vec![yuv[0]; (w * h) as usize];
        let uv = [yuv[1], yuv[2]].repeat((w * h / 4) as usize);
        (y, uv)
    }

    fn frame<'a>(w: u32, h: u32, y: &'a [u8], uv: &'a [u8]) -> Nv12Frame<'a> {
        Nv12Frame { width: w, height: h, y, y_stride: w, uv, uv_stride: w, color: ColorInfo::default() }
    }

    fn pixel(buf: &[u8], out_w: u32, x: u32, y: u32) -> [u8; 3] {
        let i = ((y * out_w + x) * 3) as usize;
        [buf[i], buf[i + 1], buf[i + 2]]
    }

    fn close(a: [u8; 3], b: [u8; 3]) -> bool {
        a.iter().zip(b).all(|(&x, y)| x.abs_diff(y) <= 3)
    }

    #[test]
    fn full_range_bt601_colors() {
        // (Y, U, V) → expected BGR, full-range BT.601 (JPEG) values.
        let cases = [
            ([128, 128, 128], [128, 128, 128]), // gray
            ([255, 128, 128], [255, 255, 255]), // white
            ([0, 128, 128], [0, 0, 0]),         // black
            ([76, 85, 255], [0, 0, 254]),       // red
            ([150, 44, 21], [1, 255, 0]),       // green
            ([29, 255, 107], [255, 0, 0]),      // blue
        ];
        for (yuv, bgr) in cases {
            let (y, uv) = solid(8, 4, yuv);
            let mut conv = FrameConverter::new(8, 4);
            let out = conv.convert(&frame(8, 4, &y, &uv)).unwrap();
            assert!(close(pixel(out, 8, 3, 2), bgr), "{yuv:?} → {:?}, want {bgr:?}", pixel(out, 8, 3, 2));
        }
    }

    #[test]
    fn limited_range_is_expanded() {
        let (y, uv) = solid(8, 4, [235, 128, 128]);
        let mut f = frame(8, 4, &y, &uv);
        f.color.full_range = false;
        let mut conv = FrameConverter::new(8, 4);
        assert!(close(pixel(conv.convert(&f).unwrap(), 8, 0, 0), [255, 255, 255]));
    }

    #[test]
    fn fit_letterbox_and_pillarbox() {
        assert_eq!(fit(1920, 1080, 1920, 1080), Placement { width: 1920, height: 1080, x: 0, y: 0 });
        assert_eq!(fit(1440, 1080, 1920, 1080), Placement { width: 1440, height: 1080, x: 240, y: 0 });
        assert_eq!(fit(1080, 1920, 1920, 1080), Placement { width: 608, height: 1080, x: 656, y: 0 });
        assert_eq!(fit(2560, 1080, 1920, 1080), Placement { width: 1920, height: 810, x: 0, y: 135 });
        assert_eq!(fit(1280, 720, 1920, 1080), Placement { width: 1920, height: 1080, x: 0, y: 0 });
    }

    #[test]
    fn pillarbox_bars_are_black() {
        // 4:3 white picture into a 16:9 frame: 2 px bars left and right of a 12 px picture.
        let (y, uv) = solid(12, 12, [255, 128, 128]);
        let mut conv = FrameConverter::new(16, 12);
        let out = conv.convert(&frame(12, 12, &y, &uv)).unwrap();
        assert_eq!(pixel(out, 16, 0, 6), [0, 0, 0]);
        assert_eq!(pixel(out, 16, 1, 6), [0, 0, 0]);
        assert!(close(pixel(out, 16, 2, 6), [255, 255, 255]));
        assert!(close(pixel(out, 16, 13, 6), [255, 255, 255]));
        assert_eq!(pixel(out, 16, 14, 6), [0, 0, 0]);
    }

    #[test]
    fn scaling_keeps_a_solid_color() {
        let (y, uv) = solid(64, 36, [76, 85, 255]);
        let mut conv = FrameConverter::new(32, 18);
        let out = conv.convert(&frame(64, 36, &y, &uv)).unwrap();
        assert!(close(pixel(out, 32, 16, 9), [0, 0, 254]));
    }

    #[test]
    fn padded_stride_is_handled() {
        // 12x4 picture in planes with stride 16, padding filled with garbage.
        let (w, h, stride) = (12u32, 4u32, 16u32);
        let y: Vec<u8> = (0..stride * h).map(|i| if i % stride < w { 255 } else { 7 }).collect();
        let uv: Vec<u8> = (0..stride * h / 2).map(|i| if i % stride < w { 128 } else { 7 }).collect();
        let f = Nv12Frame { width: w, height: h, y: &y, y_stride: stride, uv: &uv, uv_stride: stride, color: ColorInfo::default() };
        let mut conv = FrameConverter::new(w, h);
        let out = conv.convert(&f).unwrap();
        for x in 0..w {
            assert!(close(pixel(out, w, x, 3), [255, 255, 255]), "x={x}");
        }
    }

    #[test]
    fn rotate_plane() {
        // 3x2 with stride 4:  1 2 3 .
        //                     4 5 6 .
        let src = [1u8, 2, 3, 0, 4, 5, 6, 0];
        let mut dst = Vec::new();
        rotate(&src, 4, 3, 2, 90, &mut dst);
        assert_eq!(dst, [4, 1, 5, 2, 6, 3]);
        rotate(&src, 4, 3, 2, 180, &mut dst);
        assert_eq!(dst, [6, 5, 4, 3, 2, 1]);
        rotate(&src, 4, 3, 2, 270, &mut dst);
        assert_eq!(dst, [3, 6, 2, 5, 1, 4]);
    }

    #[test]
    fn rotation_turns_the_picture() {
        // 8x4, left half white: turned 90 degrees clockwise into a 4x8 frame, white is on top.
        let (w, h) = (8u32, 4u32);
        let y: Vec<u8> = (0..w * h).map(|i| if i % w < w / 2 { 255 } else { 0 }).collect();
        let uv = vec![128u8; (w * h / 2) as usize];
        let mut conv = FrameConverter::new(h, w);
        conv.set_rotation(90);
        let out = conv.convert(&frame(w, h, &y, &uv)).unwrap().to_vec();
        assert!(close(pixel(&out, h, 1, 1), [255, 255, 255]));
        assert!(close(pixel(&out, h, 1, 6), [0, 0, 0]));
        conv.set_rotation(270);
        let out = conv.convert(&frame(w, h, &y, &uv)).unwrap().to_vec();
        assert!(close(pixel(&out, h, 1, 1), [0, 0, 0]));
        assert!(close(pixel(&out, h, 1, 6), [255, 255, 255]));

        // 180 keeps the size and moves the white half to the right.
        let mut conv = FrameConverter::new(w, h);
        conv.set_rotation(180);
        let out = conv.convert(&frame(w, h, &y, &uv)).unwrap();
        assert!(close(pixel(out, w, 0, 1), [0, 0, 0]));
        assert!(close(pixel(out, w, 7, 1), [255, 255, 255]));
    }

    #[test]
    fn neutral_adjustments_change_nothing() {
        let (y, uv) = solid(8, 4, [76, 85, 255]);
        let mut conv = FrameConverter::new(8, 4);
        let plain = conv.convert(&frame(8, 4, &y, &uv)).unwrap().to_vec();
        conv.set_color(ColorAdjust { saturation: 30, ..Default::default() });
        assert_ne!(conv.convert(&frame(8, 4, &y, &uv)).unwrap(), plain);
        conv.set_color(ColorAdjust::default());
        assert_eq!(conv.convert(&frame(8, 4, &y, &uv)).unwrap(), plain);
    }

    #[test]
    fn brightness_lifts_mid_tones_but_keeps_black_and_white() {
        let y = ColorLuts::new(ColorAdjust { brightness: 50, ..Default::default() }, true, FilterPreset::Natural, None).y.unwrap();
        assert_eq!((y[0], y[255]), (0, 255));
        assert!(y[64] > 90 && y[128] > 150, "{} {}", y[64], y[128]);
        let limited = ColorLuts::new(ColorAdjust { brightness: 50, ..Default::default() }, false, FilterPreset::Natural, None).y.unwrap();
        assert_eq!((limited[16], limited[235]), (16, 235));
    }

    #[test]
    fn saturation_and_warmth_move_the_chroma() {
        let gray = ColorLuts::new(ColorAdjust { saturation: -100, ..Default::default() }, true, FilterPreset::Natural, None);
        assert!(gray.y.is_none());
        assert_eq!((gray.u[20], gray.v[240]), (128, 128));

        let warm = ColorLuts::new(ColorAdjust { warmth: 100, ..Default::default() }, true, FilterPreset::Natural, None);
        assert!(warm.u[128] < 110 && warm.v[128] > 146, "{} {}", warm.u[128], warm.v[128]);
        // A light gray picture made warmer turns orange: more red than blue.
        let (y, uv) = solid(8, 4, [200, 128, 128]);
        let mut conv = FrameConverter::new(8, 4);
        conv.set_color(ColorAdjust { warmth: 100, ..Default::default() });
        let [b, _, r] = pixel(conv.convert(&frame(8, 4, &y, &uv)).unwrap(), 8, 1, 1);
        assert!(r > b + 40, "r {r} b {b}");
    }

    #[test]
    fn odd_color_values_are_clamped_not_rejected() {
        let c: ColorAdjust = serde_json::from_str(r#"{"brightness": 500, "contrast": -1000, "saturation": null, "warmth": 12.6}"#).unwrap();
        assert_eq!(c, ColorAdjust { brightness: 100, contrast: -100, saturation: 0, warmth: 13 });
    }

    #[test]
    fn color_adjust_round_trips_through_bits() {
        let c = ColorAdjust { brightness: -100, contrast: 7, saturation: 100, warmth: -1 };
        assert_eq!(ColorAdjust::from_bits(c.to_bits()), c);
    }

    /// `cargo test --release convert_speed -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn convert_speed() {
        let (w, h) = (1920u32, 1080u32);
        let (y, uv) = solid(w, h, [120, 100, 150]);
        let mut conv = FrameConverter::new(w, h);
        for deg in [0u16, 90, 180] {
            conv.set_rotation(deg);
            let t = std::time::Instant::now();
            for _ in 0..20 {
                conv.convert(&frame(w, h, &y, &uv)).unwrap();
            }
            println!("1080p at {deg}: {:.2} ms per frame", t.elapsed().as_secs_f64() * 1000.0 / 20.0);
        }
        conv.set_rotation(0);
        conv.set_color(ColorAdjust { brightness: 20, contrast: 10, saturation: 10, warmth: 10 });
        let t = std::time::Instant::now();
        for _ in 0..20 {
            conv.convert(&frame(w, h, &y, &uv)).unwrap();
        }
        println!("1080p with color adjustments: {:.2} ms per frame", t.elapsed().as_secs_f64() * 1000.0 / 20.0);
    }

    #[test]
    fn view_rect_and_sanitize() {
        assert_eq!(sanitize_view(1.0, 0.1, 0.9), (1.0, 0.5, 0.5));
        assert_eq!(sanitize_view(0.5, 0.2, 0.2), (1.0, 0.5, 0.5));
        assert_eq!(sanitize_view(f32::NAN, 0.2, 0.2), (1.0, 0.5, 0.5));
        // Zoom clamps to 8x; the center then stays a sixteenth from each edge.
        assert_eq!(sanitize_view(100.0, 0.0, 1.0), (8.0, 0.0625, 0.9375));
        assert_eq!(sanitize_view(2.0, f32::INFINITY, 0.5), (2.0, 0.5, 0.5));

        assert_eq!(view_rect(1920, 1080, 1.0, 0.5, 0.5), (0, 0, 1920, 1080));
        assert_eq!(view_rect(1920, 1080, 2.0, 0.5, 0.5), (480, 270, 960, 540));
        assert_eq!(view_rect(1920, 1080, 2.0, 0.25, 0.5), (0, 270, 960, 540));
        // A center past the edge clamps to the nearest window that fits.
        assert_eq!(view_rect(1920, 1080, 2.0, 0.0, 1.0), (0, 540, 960, 540));
        assert_eq!(view_rect(1920, 1080, 8.0, 1.0, 1.0), (1680, 945, 240, 135));
    }

    #[test]
    fn digital_view_crops_the_picture() {
        // 16x8, left half white, right half black.
        let (w, h) = (16u32, 8u32);
        let mut y = vec![128u8; (w * h) as usize];
        for row in y.chunks_exact_mut(w as usize) {
            row[..w as usize / 2].fill(255);
            row[w as usize / 2..].fill(0);
        }
        let uv = vec![128u8; (w * h / 2) as usize];
        let f = Nv12Frame { width: w, height: h, y: &y, y_stride: w, uv: &uv, uv_stride: w, color: ColorInfo::default() };

        let mut conv = FrameConverter::new(w, h);
        let plain = conv.convert(&f).unwrap().to_vec();
        assert!(close(pixel(&plain, w, 2, 4), [255, 255, 255]));
        assert!(close(pixel(&plain, w, 13, 4), [0, 0, 0]));

        // Zoomed into the left half: everything shown is white.
        conv.set_view(2.0, 0.25, 0.5);
        let out = conv.convert(&f).unwrap().to_vec();
        assert!(close(pixel(&out, w, 2, 4), [255, 255, 255]), "{:?}", pixel(&out, w, 2, 4));
        assert!(close(pixel(&out, w, 13, 4), [255, 255, 255]), "{:?}", pixel(&out, w, 13, 4));

        // And into the right half: everything is black.
        conv.set_view(2.0, 0.75, 0.5);
        let out = conv.convert(&f).unwrap().to_vec();
        assert!(close(pixel(&out, w, 2, 4), [0, 0, 0]), "{:?}", pixel(&out, w, 2, 4));
        assert!(close(pixel(&out, w, 13, 4), [0, 0, 0]), "{:?}", pixel(&out, w, 13, 4));

        // A center outside the picture clamps to the edge window (left, here).
        conv.set_view(2.0, -1.0, 0.5);
        assert_eq!(conv.view(), (2.0, 0.25, 0.5));
        let out = conv.convert(&f).unwrap().to_vec();
        assert!(close(pixel(&out, w, 13, 4), [255, 255, 255]), "{:?}", pixel(&out, w, 13, 4));

        // Resetting to 1x restores the whole picture.
        conv.set_view(1.0, 0.25, 0.5);
        assert_eq!(conv.view(), (1.0, 0.5, 0.5));
        assert_eq!(conv.convert(&f).unwrap(), plain);
    }

    #[test]
    fn enhance_bits_round_trip() {
        let e = Enhance { filter: FilterPreset::Vintage, beauty: 42, auto: true, stabilize: true, letterbox: true };
        assert_eq!(Enhance::from_bits(e.to_bits()), e);
        assert_eq!(Enhance::from_bits(0), Enhance::default());
        assert_eq!(FilterPreset::from_id("nope"), FilterPreset::None);
        assert_eq!(FilterPreset::from_id("cinematic"), FilterPreset::Cinematic);
        assert_eq!(FilterPreset::Mono.params().saturation_mul, 0.0);
    }

    #[test]
    fn cinematic_grade_lifts_blacks_and_softens_highlights() {
        let y = ColorLuts::new(ColorAdjust::default(), true, FilterPreset::Cinematic, None).y.unwrap();
        assert!(y[0] > 0, "blacks lifted: {}", y[0]);
        assert!(y[255] <= 255);
        let params = FilterPreset::Cinematic.params();
        assert!(params.saturation_mul < 1.0 && params.white_soften > 0.0 && params.black_lift > 0.0);
        // Still composable with the manual sliders.
        let brighter = ColorLuts::new(ColorAdjust { brightness: 40, ..Default::default() }, true, FilterPreset::Cinematic, None).y.unwrap();
        assert!(brighter[128] > y[128]);
    }

    #[test]
    fn letterbox_adds_black_bars_and_keeps_the_picture() {
        let (y, uv) = solid(16, 12, [235, 128, 128]);
        let f = frame(16, 12, &y, &uv);
        let mut conv = FrameConverter::new(16, 12);
        conv.set_enhance(Enhance { letterbox: true, ..Default::default() });
        let out = conv.convert(&f).unwrap();
        assert_eq!(pixel(out, 16, 8, 0), [0, 0, 0]);
        assert_eq!(pixel(out, 16, 8, 1), [0, 0, 0]);
        assert!(pixel(out, 16, 8, 6)[0] > 200, "picture in the middle: {:?}", pixel(out, 16, 8, 6));
        assert_eq!(pixel(out, 16, 8, 10), [0, 0, 0]);
        // Turning letterbox off restores the full-height picture.
        conv.set_enhance(Enhance::default());
        let out = conv.convert(&f).unwrap();
        assert!(pixel(out, 16, 8, 0)[0] > 200);
    }

    #[test]
    fn strong_auto_caps_saturation_and_keeps_headroom() {
        // Saturation +100 with auto on stays under the mild cap instead of maxing out.
        let luts = ColorLuts::new(ColorAdjust { saturation: 100, ..Default::default() }, true, FilterPreset::Natural, Some((40.0, 80.0)));
        assert!(luts.u[200] < 230, "harsh saturation: {}", luts.u[200]);
        let y = luts.y.unwrap();
        assert!(y[0] > 0, "shadow lift: {}", y[0]);
        assert!(y[255] < 255, "highlight roll-off: {}", y[255]);
    }

    #[test]
    fn filters_change_colour_as_named() {
        let (w, h) = (8u32, 4u32);
        let (yy, uv) = solid(w, h, [120, 110, 165]);
        let f = frame(w, h, &yy, &uv);
        let run = |e: Enhance| {
            let mut conv = FrameConverter::new(w, h);
            conv.set_enhance(e);
            pixel(conv.convert(&f).unwrap(), w, 3, 2)
        };
        let natural = run(Enhance::default());
        let mono = run(Enhance { filter: FilterPreset::Mono, ..Default::default() });
        assert!(mono[0] == mono[1] && mono[1] == mono[2], "mono {mono:?}");
        // Vivid pushes the red further from its grey neighbours than Natural does.
        let vivid = run(Enhance { filter: FilterPreset::Vivid, ..Default::default() });
        let spread = |p: [u8; 3]| p[2].abs_diff(p[1]);
        assert!(spread(vivid) > spread(natural), "vivid {vivid:?} vs natural {natural:?}");
        let warm = run(Enhance { filter: FilterPreset::Warm, ..Default::default() });
        let cool = run(Enhance { filter: FilterPreset::Cool, ..Default::default() });
        assert!(warm[2] > cool[2], "warm {warm:?} should have more red than cool {cool:?}");
    }

    #[test]
    fn beauty_preserves_strong_edges() {
        // Strong edges should remain intact under beauty smoothing.
        let (w, h) = (32u32, 16u32);
        let mut y = vec![0u8; (w * h) as usize];
        for (i, px) in y.iter_mut().enumerate() {
            *px = if (i % w as usize + i / w as usize) % 2 == 0 { 255 } else { 0 };
        }
        let uv = vec![128u8; (w * h / 2) as usize];
        let f = Nv12Frame { width: w, height: h, y: &y, y_stride: w, uv: &uv, uv_stride: w, color: ColorInfo::default() };
        let spread = |e: Enhance| {
            let mut conv = FrameConverter::new(w, h);
            conv.set_enhance(e);
            let out = conv.convert(&f).unwrap().to_vec();
            let a = pixel(&out, w, 10, 8)[0] as i32;
            let b = pixel(&out, w, 11, 8)[0] as i32;
            (a - b).abs()
        };
        let plain = spread(Enhance::default());
        let soft = spread(Enhance { beauty: 100, ..Default::default() });
        assert!(plain > 150, "plain checker spread {plain}");
        assert_eq!(soft, plain, "beauty should preserve strong edges");
    }

    #[test]
    fn auto_grade_stretches_dark_frames() {
        // A dark gradient squeezed into luma 40..80; auto levels should expand it.
        let (w, h) = (32u32, 16u32);
        let mut y = vec![0u8; (w * h) as usize];
        for (i, px) in y.iter_mut().enumerate() {
            *px = (40 + (i % w as usize) * 40 / (w as usize - 1)) as u8;
        }
        let uv = vec![128u8; (w * h / 2) as usize];
        let f = Nv12Frame { width: w, height: h, y: &y, y_stride: w, uv: &uv, uv_stride: w, color: ColorInfo::default() };
        let mut conv = FrameConverter::new(w, h);
        conv.set_enhance(Enhance { auto: true, ..Default::default() });
        let mut out = Vec::new();
        for _ in 0..35 {
            out = conv.convert(&f).unwrap().to_vec();
        }
        let dark = pixel(&out, w, 1, 8)[0];
        let bright = pixel(&out, w, w - 2, 8)[0];
        assert!(bright > 85, "auto should lift the bright end, got {bright}");
        assert!(dark < bright / 2, "dark {dark} vs bright {bright}");
    }

    #[test]
    fn stabilize_eases_the_view_center() {
        let (w, h) = (16u32, 8u32);
        let mut y = vec![128u8; (w * h) as usize];
        for row in y.chunks_exact_mut(w as usize) {
            row[..w as usize / 2].fill(255);
            row[w as usize / 2..].fill(0);
        }
        let uv = vec![128u8; (w * h / 2) as usize];
        let f = Nv12Frame { width: w, height: h, y: &y, y_stride: w, uv: &uv, uv_stride: w, color: ColorInfo::default() };
        let mut conv = FrameConverter::new(w, h);
        conv.set_enhance(Enhance { stabilize: true, ..Default::default() });
        conv.set_view(2.0, 0.75, 0.5);
        // First frame still shows both halves (center easing from the middle)...
        let mut out = conv.convert(&f).unwrap().to_vec();
        assert!(close(pixel(&out, w, 2, 4), [255, 255, 255]), "{:?}", pixel(&out, w, 2, 4));
        // ...and after converging, the right (black) half fills the view.
        for _ in 0..40 {
            out = conv.convert(&f).unwrap().to_vec();
        }
        assert!(close(pixel(&out, w, 2, 4), [0, 0, 0]), "{:?}", pixel(&out, w, 2, 4));
    }

    #[test]
    fn mirror_swaps_left_and_right() {
        // Left half white, right half black.
        let (w, h) = (8u32, 4u32);
        let y: Vec<u8> = (0..w * h).map(|i| if i % w < w / 2 { 255 } else { 0 }).collect();
        let uv = vec![128u8; (w * h / 2) as usize];
        let mut conv = FrameConverter::new(w, h);
        let plain = conv.convert(&frame(w, h, &y, &uv)).unwrap().to_vec();
        conv.set_mirror(true);
        let mirrored = conv.convert(&frame(w, h, &y, &uv)).unwrap();
        assert!(close(pixel(&plain, w, 0, 1), [255, 255, 255]));
        assert!(close(pixel(&plain, w, 7, 1), [0, 0, 0]));
        assert!(close(pixel(mirrored, w, 0, 1), [0, 0, 0]));
        assert!(close(pixel(mirrored, w, 7, 1), [255, 255, 255]));
    }
}
