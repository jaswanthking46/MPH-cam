//! User settings, stored as JSON in the app's config folder. Missing or unknown fields fall
//! back to defaults, so older and newer files both load.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::frame::{ColorAdjust, Enhance, FilterPreset};
use crate::scrcpy::protocol::Codec;
use crate::scrcpy::server::{CameraParams, Facing};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub onboarding_done: bool,
    /// `back` or `front`.
    pub facing: String,
    /// A specific lens; `None` = the phone's default camera for `facing`.
    pub camera_id: Option<String>,
    /// 30 or 60; a lens without a regular 60 runs at 30 unless high-speed (see
    /// `cameras::capture_mode`).
    pub fps: u32,
    /// Let 60 fps come from a high-speed (slow-motion) session on phones without a
    /// regular 60: smoother, but with worse colors and noise. On by default so the
    /// 60 fps setting is smooth on those phones too; turn it off for color fidelity.
    #[serde(default = "default_true")]
    pub allow_high_speed: bool,
    /// Presets of 0.1.x (`economy`, `standard`, `smooth`), read once and turned into the
    /// fields above by `sanitized`.
    #[serde(skip_serializing)]
    pub quality: Option<String>,
    pub mirror: bool,
    /// Clockwise degrees of the picture: 0, 90, 180 or 270.
    pub rotation: u16,
    /// Picture adjustments made on the PC.
    pub color: ColorAdjust,
    /// Filter preset id (`natural`, `vivid`, ...; see `frame::FilterPreset`), applied
    /// on top of `color` on the PC.
    pub filter: String,
    /// Beauty smoothing 0..100 (softens fine detail/noise); 0 = off.
    pub beauty: u32,
    /// Automatic level grading: track the frame histogram and stretch black/white.
    pub auto_grade: bool,
    /// Ease the digital view center so pan/tilt movements do not jitter.
    pub stabilize: bool,
    /// Cinematic 2.39:1 letterbox bars in the output frame.
    #[serde(default, rename = "cinematicBars")]
    pub cinematic_bars: bool,
    /// Per-phone/lens/transport profiles (see `Profile`); the key `*` holds the default
    /// profile. Missing keys fall back to `*`, then to the built-in defaults.
    #[serde(default)]
    pub profiles: BTreeMap<String, Profile>,
    /// Named color looks shared across devices.
    #[serde(default)]
    pub color_presets: BTreeMap<String, ColorPreset>,
    /// 0 in files from before per-device profiles: their settings become the default profile.
    #[serde(default)]
    pub profiles_version: u32,
    /// `None` = automatic, by resolution and fps.
    pub bitrate_mbps: Option<u32>,
    /// The codec the phone's encoder uses: `h264` (default) or `h265`.
    pub codec: Codec,
    /// The resolution picked in the window: the virtual camera's size, and the size the phone
    /// captures in when its lens offers it.
    pub vcam_width: u32,
    pub vcam_height: u32,
    pub launch_at_login: bool,
    pub close_to_tray: bool,
    pub auto_start_camera: bool,
    /// UI language code (see `app::i18n`); `None` = same as Windows.
    pub language: Option<String>,
    /// Lenses that sent no picture, by phone model; hidden from the lens picker.
    pub broken_cameras: BTreeMap<String, Vec<String>>,
    /// Look for a new version at start and once a day.
    pub check_updates: bool,
    /// The version whose "What's new" was last shown; `None` on a fresh install.
    pub last_seen_version: Option<String>,
    /// The phone picked in the app: a USB phone's serial, or a Wi-Fi phone's id (see
    /// `WifiPhone::id`), which stays the same when its address changes. `None` = the first
    /// ready one, USB first.
    pub phone: Option<String>,
    /// Phones used over Wi-Fi, connected again whenever they are on the network.
    #[serde(deserialize_with = "skip_bad_entries")]
    pub wifi_phones: Vec<WifiPhone>,
    /// Ids of Wi-Fi phones the user forgot. They stay paired, so adb may connect them by
    /// itself; the app then leaves them alone until they are picked or added again.
    #[serde(deserialize_with = "skip_bad_entries")]
    pub forgotten_wifi: Vec<String>,
    /// Write a detailed log to a file for bug reports (see `crate::diag`).
    pub detailed_log: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ColorPreset {
    pub color: ColorAdjust,
    pub filter: String,
    pub beauty: u32,
    pub auto_grade: bool,
    pub cinematic_bars: bool,
}
impl Default for ColorPreset {
    fn default() -> Self {
        Self { color: ColorAdjust::default(), filter: "none".into(), beauty: 0, auto_grade: false, cinematic_bars: false }
    }
}

fn default_true() -> bool {
    true
}

/// Profile key of the default profile (the settings from before per-device profiles, or
/// the built-in defaults on a fresh install).
pub const DEFAULT_PROFILE_KEY: &str = "*";
/// Current profile schema version (see `Settings::profiles_version`).
pub const PROFILES_VERSION: u32 = 1;

/// Remembered settings for one phone/lens/transport combination. Keyed by
/// `"{phoneId}|{cameraId or facing}|{usb|wifi}"`; absent keys fall back to the default
/// profile, then to the built-in defaults. Switching applies the profile without a restart
/// unless the capture mode (size/fps/high-speed) or bitrate actually changes.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Profile {
    pub fps: Option<u32>,
    pub allow_high_speed: Option<bool>,
    pub mirror: Option<bool>,
    pub rotation: Option<u16>,
    pub color: Option<ColorAdjust>,
    pub filter: Option<String>,
    pub beauty: Option<u32>,
    pub auto_grade: Option<bool>,
    pub stabilize: Option<bool>,
    pub cinematic_bars: Option<bool>,
    pub bitrate_mbps: Option<u32>,
    pub vcam_width: Option<u32>,
    pub vcam_height: Option<u32>,
}

impl Profile {
    /// Snapshot of the profile-managed fields of `s`.
    fn from_settings(s: &Settings) -> Self {
        Self {
            fps: Some(s.fps),
            allow_high_speed: Some(s.allow_high_speed),
            mirror: Some(s.mirror),
            rotation: Some(s.rotation),
            color: Some(s.color),
            filter: Some(s.filter.clone()),
            beauty: Some(s.beauty),
            auto_grade: Some(s.auto_grade),
            stabilize: Some(s.stabilize),
            cinematic_bars: Some(s.cinematic_bars),
            bitrate_mbps: s.bitrate_mbps,
            vcam_width: Some(s.vcam_width),
            vcam_height: Some(s.vcam_height),
        }
    }
}

/// A list where entries that do not parse are dropped, rather than the whole settings file.
fn skip_bad_entries<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    let items = match value {
        serde_json::Value::Array(items) => items,
        _ => Vec::new(),
    };
    Ok(items.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect())
}

/// A phone remembered for Wi-Fi.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WifiPhone {
    /// Its mDNS name (`adb-<serial>-<id>`) when paired, which survives new addresses; `ip:port`
    /// when it was switched over from the cable.
    pub id: String,
    /// Human name, e.g. `OnePlus PHK110`, once known.
    pub name: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            onboarding_done: false,
            facing: "back".into(),
            camera_id: None,
            fps: 30,
            allow_high_speed: true,
            quality: None,
            mirror: false,
            rotation: 0,
            color: ColorAdjust::default(),
            filter: "none".into(),
            beauty: 0,
            auto_grade: false,
            stabilize: true,
            cinematic_bars: false,
            profiles: BTreeMap::new(),
            color_presets: BTreeMap::new(),
            profiles_version: PROFILES_VERSION,
            bitrate_mbps: None,
            codec: Codec::default(),
            vcam_width: 1920,
            vcam_height: 1080,
            launch_at_login: false,
            close_to_tray: true,
            auto_start_camera: false,
            language: None,
            broken_cameras: BTreeMap::new(),
            check_updates: true,
            last_seen_version: None,
            phone: None,
            wifi_phones: Vec::new(),
            forgotten_wifi: Vec::new(),
            detailed_log: false,
        }
    }
}

pub const VCAM_SIZES: [(u32, u32); 4] = [(1280, 720), (1920, 1080), (2560, 1440), (3840, 2160)];

impl Settings {
    pub fn load(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(text) => serde_json::from_str::<Settings>(&text)
                .map(Settings::sanitized)
                .unwrap_or_else(|e| {
                    log::warn!("{}: {e}; using defaults", path.display());
                    Settings::default()
                }),
            Err(_) => Settings::default(),
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        // Write then rename, so a crash never leaves half a file.
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self).expect("settings serialize"))?;
        std::fs::rename(tmp, path)
    }

    /// Replaces out-of-range values with defaults.
    pub fn sanitized(mut self) -> Self {
        // Older versions permanently hid lenses after a single startup failure.
        self.broken_cameras.clear();
        let d = Settings::default();
        if !matches!(self.facing.as_str(), "back" | "front") {
            self.facing = d.facing;
        }
        match self.quality.take().as_deref() {
            Some("smooth") => self.fps = 60,
            // Saver captured 720p; the camera size stays if it was changed from the default.
            Some("economy") if (self.vcam_width, self.vcam_height) == (d.vcam_width, d.vcam_height) => {
                (self.vcam_width, self.vcam_height) = (1280, 720)
            }
            _ => {}
        }
        if !matches!(self.fps, 30 | 60) {
            self.fps = d.fps;
        }
        // 0 is what a settings file from before this field existed loads as.
        if !matches!(self.rotation, 0 | 90 | 180 | 270) {
            self.rotation = 0;
        }
        if !VCAM_SIZES.contains(&(self.vcam_width, self.vcam_height)) {
            (self.vcam_width, self.vcam_height) = (d.vcam_width, d.vcam_height);
        }
        self.bitrate_mbps = self.bitrate_mbps.map(|b| b.clamp(4, 40));
        self.color = self.color.clamped();
        if FilterPreset::ALL.iter().all(|f| f.id() != self.filter) {
            self.filter = d.filter.clone();
        }
        self.beauty = self.beauty.clamp(0, 100);
        // Profiles: drop unknown filters / out-of-range numbers per entry, keep the rest.
        self.profiles.retain(|_, p| {
            if let Some(f) = &p.filter {
                if FilterPreset::ALL.iter().all(|x| x.id() != f) {
                    p.filter = None;
                }
            }
            if let Some(b) = &mut p.beauty {
                *b = (*b).clamp(0, 100);
            }
            if let Some(f) = p.fps {
                if !matches!(f, 30 | 60) {
                    p.fps = None;
                }
            }
            if let Some(r) = p.rotation {
                if !matches!(r, 0 | 90 | 180 | 270) {
                    p.rotation = None;
                }
            }
            if let (Some(w), Some(h)) = (p.vcam_width, p.vcam_height) {
                if !VCAM_SIZES.contains(&(w, h)) {
                    p.vcam_width = None;
                    p.vcam_height = None;
                }
            }

            if let Some(b) = &mut p.bitrate_mbps {
                *b = (*b).clamp(4, 40);
            }
            true
        });
        // Migration: settings from before per-device profiles become the default profile,
        // so every new phone/lens/transport starts from what the user already had.
        if self.profiles_version < PROFILES_VERSION {
            let snapshot = Profile::from_settings(&self);
            self.profiles.entry(DEFAULT_PROFILE_KEY.to_string()).or_insert(snapshot);
            self.profiles_version = PROFILES_VERSION;
        }
        if self.language.as_deref().is_some_and(|l| !crate::app::i18n::SUPPORTED_LANGUAGES.contains(&l)) {
            self.language = None;
        }
        let mut seen = std::collections::HashSet::new();
        self.wifi_phones.retain(|p| !p.id.is_empty() && seen.insert(p.id.clone()));
        let mut seen = std::collections::HashSet::new();
        self.forgotten_wifi.retain(|id| !id.is_empty() && seen.insert(id.clone()));
        self
    }

    /// Updates a named color preset atomically in memory.
    pub fn change_color_preset(&mut self, action: &str, name: &str, new_name: Option<&str>,
        preset: Option<ColorPreset>, replace: bool) -> Result<(), String> {
        let valid = |n: &str| !n.is_empty() && n == n.trim() && n.chars().count() <= 64
            && !n.chars().any(char::is_control) && !n.eq_ignore_ascii_case("Default");
        match action {
            "save" => {
                if !valid(name) { return Err("Choose a valid name other than Default.".into()) }
                if self.color_presets.contains_key(name) && !replace { return Err("A preset with that name already exists.".into()) }
                let mut p = preset.ok_or("Missing preset")?;
                if !FilterPreset::ALL.iter().any(|f| f.id() == p.filter) { return Err("Invalid filter".into()) }
                p.color = p.color.clamped();
                p.beauty = p.beauty.min(100);
                self.color_presets.insert(name.into(), p);
            }
            "rename" => {
                let target = new_name.ok_or("Missing new name")?;
                if !valid(target) { return Err("Choose a valid name other than Default.".into()) }
                if self.color_presets.contains_key(target) { return Err("A preset with that name already exists.".into()) }
                let p = self.color_presets.remove(name).ok_or("Preset not found")?;
                self.color_presets.insert(target.into(), p);
            }
            "delete" => { self.color_presets.remove(name).ok_or("Preset not found")?; }
            _ => return Err("Unknown preset action".into()),
        }
        Ok(())
    }

    /// Drops a Wi-Fi phone and remembers not to use it.
    pub fn forget_wifi_phone(&mut self, id: &str) {
        self.wifi_phones.retain(|p| p.id != id);
        if !self.forgotten_wifi.iter().any(|i| i == id) {
            self.forgotten_wifi.push(id.to_string());
        }
    }

    /// Adds a Wi-Fi phone, or refreshes its name if it is known.
    pub fn remember_wifi_phone(&mut self, id: &str, name: Option<String>) {
        self.forgotten_wifi.retain(|i| i != id);
        match self.wifi_phones.iter_mut().find(|p| p.id == id) {
            Some(p) => p.name = name.or(p.name.take()),
            None => self.wifi_phones.push(WifiPhone { id: id.to_string(), name }),
        }
    }

    /// Bit rate for the phone's encoder: the user's choice, or one that suits the resolution
    /// and frame rate (a third more for 60 fps). Over Wi-Fi the pipeline starts far below
    /// this and steps up/down by congestion, so these higher USB-friendly defaults do not
    /// hurt wireless latency.
    pub fn bitrate(&self) -> u32 {
        let auto = || {
            let mbps = match self.vcam_height {
                ..=720 => 8,
                ..=1080 => 16,
                ..=1440 => 24,
                _ => 40,
            };
            if self.fps >= 60 { mbps * 4 / 3 } else { mbps }
        };
        self.bitrate_mbps.unwrap_or_else(auto) * 1_000_000
    }

    /// The live picture enhancement (filter, beauty, auto grading, stabilization).
    pub fn enhance(&self) -> Enhance {
        Enhance {
            filter: FilterPreset::from_id(&self.filter),
            beauty: self.beauty.min(100) as u8,
            auto: self.auto_grade,
            stabilize: self.stabilize,
            letterbox: self.cinematic_bars,
        }
    }

    /// Profile key for a phone/lens/transport combination.
    pub fn profile_key(phone_id: &str, camera: &str, wifi: bool) -> String {
        format!("{phone_id}|{camera}|{}", if wifi { "wifi" } else { "usb" })
    }

    /// Applies the remembered profile for `key`, or the default profile when `key` has
    /// none, over these settings. The lens selection (`facing`, `camera_id`) and the
    /// computer-wide options are left alone. Returns true if anything changed.
    pub fn apply_profile(&mut self, key: &str) -> bool {
        let p = self.profiles.get(key).or_else(|| self.profiles.get(DEFAULT_PROFILE_KEY)).cloned().unwrap_or_default();
        let d = Settings::default();
        let mut changed = false;
        macro_rules! set {
            ($field:ident, $val:expr) => {{
                let v = $val;
                if self.$field != v {
                    self.$field = v;
                    changed = true;
                }
            }};
        }
        set!(fps, p.fps.unwrap_or(d.fps));
        set!(allow_high_speed, p.allow_high_speed.unwrap_or(d.allow_high_speed));
        set!(mirror, p.mirror.unwrap_or(d.mirror));
        set!(rotation, p.rotation.unwrap_or(d.rotation));
        set!(color, p.color.unwrap_or(d.color).clamped());
        let filter = p.filter.unwrap_or_else(|| d.filter.clone());
        let filter = if FilterPreset::ALL.iter().any(|f| f.id() == filter) { filter } else { d.filter.clone() };
        set!(filter, filter);
        set!(beauty, p.beauty.unwrap_or(d.beauty).clamp(0, 100));
        set!(auto_grade, p.auto_grade.unwrap_or(d.auto_grade));
        set!(stabilize, p.stabilize.unwrap_or(d.stabilize));
        set!(cinematic_bars, p.cinematic_bars.unwrap_or(d.cinematic_bars));
        set!(bitrate_mbps, p.bitrate_mbps.map(|b| b.clamp(4, 40)));
        let (w, h) = match (p.vcam_width, p.vcam_height) {
            (Some(w), Some(h)) if VCAM_SIZES.contains(&(w, h)) => (w, h),
            _ => (d.vcam_width, d.vcam_height),
        };
        set!(vcam_width, w);
        set!(vcam_height, h);
        changed
    }

    /// Remembers the current settings under `key`.
    pub fn remember_profile(&mut self, key: &str) {
        let p = Profile::from_settings(self);
        self.profiles.insert(key.to_string(), p);
    }

    /// Server parameters without the capture mode (size, fps), which depends on the camera.
    pub fn camera_params(&self) -> CameraParams {
        CameraParams {
            camera_id: self.camera_id.clone(),
            facing: Some(if self.facing == "front" { Facing::Front } else { Facing::Back }),
            size: None,
            fps: 30,
            high_speed: false,
            bit_rate: Some(self.bitrate()),
            orientation: 0, // rotation is done on the PC, see `PipelineConfig::rotation`
            torch: false,
            zoom: None,
            key_frame_interval: None,
            codec: self.codec,
        }
    }

    pub fn is_broken(&self, model: &str, camera_id: &str) -> bool {
        camera_id != "0" && self.broken_cameras.get(model).is_some_and(|ids| ids.iter().any(|i| i == camera_id))
    }

    /// Shows this phone's hidden lenses again; false if none were hidden.
    pub fn clear_broken(&mut self, model: &str) -> bool {
        self.broken_cameras.remove(model).is_some()
    }
}

/// `%APPDATA%\MPHcam\settings.json` unless the app passes its own folder.
pub fn default_path() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("MPHcam").join("settings.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_presets_rename_without_losing_values() {
        let mut s = Settings::default();
        let p = ColorPreset { color: ColorAdjust { warmth: -25, ..Default::default() }, ..Default::default() };
        s.change_color_preset("save", "Warm", None, Some(p.clone()), false).unwrap();
        assert!(s.change_color_preset("rename", "Warm", Some("Default"), None, false).is_err());
        s.change_color_preset("rename", "Warm", Some("Evening"), None, false).unwrap();
        assert!(!s.color_presets.contains_key("Warm"));
        assert_eq!(s.color_presets["Evening"], p);
        assert!(s.change_color_preset("save", "Evening", None, Some(p), false).is_err());
        s.change_color_preset("delete", "Evening", None, None, false).unwrap();
        assert!(s.color_presets.is_empty());
    }

    #[test]
    fn legacy_hidden_cameras_are_restored() {
        let s = Settings::sanitized(serde_json::from_str(r#"{"brokenCameras":{"phone":["0","2"]}}"#).unwrap());
        assert!(!s.is_broken("phone", "0"));
        assert!(!s.is_broken("phone", "2"));
        assert!(s.broken_cameras.is_empty());
    }

    #[test]
    fn roundtrip_and_partial_files() {
        let dir = std::env::temp_dir().join(format!("plugcam-settings-{}", std::process::id()));
        let path = dir.join("settings.json");
        let mut s = Settings { mirror: true, fps: 60, allow_high_speed: false, ..Settings::default() };
        s.save(&path).unwrap();
        assert_eq!(Settings::load(&path), s);
        assert!(!s.clear_broken("PHK110"));

        std::fs::write(&path, r#"{"mirror": true, "rotation": 45, "vcamWidth": 1000, "futureField": 1}"#).unwrap();
        let s = Settings::load(&path);
        assert!(s.mirror);
        assert_eq!(s.rotation, 0);
        assert_eq!((s.vcam_width, s.vcam_height), (1920, 1080));

        std::fs::write(&path, r#"{"wifiPhones": [{"id": "a"}, {"id": "a", "name": "x"}, {"id": ""}]}"#).unwrap();
        assert_eq!(Settings::load(&path).wifi_phones, [WifiPhone { id: "a".into(), name: None }]);

        // A bad entry costs only itself.
        std::fs::write(
            &path,
            r#"{"mirror": true, "wifiPhones": [{"name": "no id"}, "text", {"id": 5}, {"id": "b", "name": 7}, {"id": "c"}]}"#,
        )
        .unwrap();
        let s = Settings::load(&path);
        assert!(s.mirror);
        assert_eq!(s.wifi_phones, [WifiPhone { id: "c".into(), name: None }]);
        std::fs::write(&path, r#"{"mirror": true, "wifiPhones": {"id": "c"}}"#).unwrap();
        let s = Settings::load(&path);
        assert!(s.mirror && s.wifi_phones.is_empty());

        std::fs::write(&path, "not json").unwrap();
        assert_eq!(Settings::load(&path), Settings::default());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn remembers_wifi_phones_once() {
        let mut s = Settings::default();
        s.remember_wifi_phone("adb-1-x", None);
        s.remember_wifi_phone("adb-1-x", Some("Pixel 8".into()));
        s.remember_wifi_phone("adb-1-x", None);
        s.remember_wifi_phone("10.0.0.2:5555", None);
        assert_eq!(s.wifi_phones.len(), 2);
        assert_eq!(s.wifi_phones[0].name.as_deref(), Some("Pixel 8"));
    }

    #[test]
    fn forgotten_wifi_phones() {
        let mut s = Settings::default();
        s.remember_wifi_phone("adb-1-x", None);
        s.forget_wifi_phone("adb-1-x");
        s.forget_wifi_phone("adb-1-x");
        assert!(s.wifi_phones.is_empty());
        assert_eq!(s.forgotten_wifi, ["adb-1-x"]);
        s.remember_wifi_phone("adb-1-x", None);
        assert!(s.forgotten_wifi.is_empty());

        let s: Settings =
            serde_json::from_str(r#"{"forgottenWifi": ["adb-1-x", 5, "", "adb-1-x", "10.0.0.2:5555"]}"#).unwrap();
        assert_eq!(s.sanitized().forgotten_wifi, ["adb-1-x", "10.0.0.2:5555"]);
        let s: Settings = serde_json::from_str(r#"{"mirror": true, "forgottenWifi": "adb-1-x"}"#).unwrap();
        assert!(s.mirror && s.forgotten_wifi.is_empty());
    }

    #[test]
    fn legacy_gyro_settings_are_ignored() {
        let s = Settings::sanitized(serde_json::from_str(r#"{"gyroEnabled":true,"gyroSensitivity":9000}"#).unwrap());
        let json = serde_json::to_string(&s).unwrap();
        assert!(!json.contains("gyro"));
    }

    #[test]
    fn profiles_remember_and_restore() {
        assert_eq!(Settings::profile_key("adb-X", "0", true), "adb-X|0|wifi");
        let mut s = Settings::default();
        s.fps = 60;
        s.filter = "cinematic".into();
        s.cinematic_bars = true;
        s.remember_profile("p|0|usb");
        let mut back = Settings::default();
        back.profiles = s.profiles.clone();
        assert!(back.apply_profile("p|0|usb"));
        assert_eq!((back.fps, back.filter.as_str(), back.cinematic_bars), (60, "cinematic", true));
        assert!(!back.apply_profile("p|0|usb"), "second apply changes nothing");
        assert!(!Settings::default().apply_profile("missing"), "unknown and default key change nothing");
        // An unknown key falls back to the default profile, then built-in defaults.
        let mut s = Settings::default();
        s.fps = 60;
        s.beauty = 40;
        s.profiles.insert("*".into(), Profile::from_settings(&s));
        let mut other = Settings::default();
        other.profiles = s.profiles.clone();
        assert!(other.apply_profile("other|0|usb"));
        assert_eq!((other.fps, other.beauty), (60, 40));
        let mut fresh = s.clone();
        fresh.profiles.clear();
        assert!(fresh.apply_profile("other|0|usb"));
        assert_eq!((fresh.fps, fresh.beauty), (30, 0));
        // Older profile shapes still load; bad filter ids are dropped per entry.
        let s = Settings::sanitized(serde_json::from_str(r#"{"profiles": {"k": {"filter": "nope", "fps": 45, "beauty": 250}}}"#).unwrap());
        let p = &s.profiles["k"];
        assert!(p.filter.is_none() && p.fps.is_none());
        assert_eq!(p.beauty, Some(100));
    }

    #[test]
    fn old_settings_become_the_default_profile() {
        // A file from before profiles: its values are copied into the default profile.
        let s = Settings::sanitized(
            serde_json::from_str(r#"{"fps": 60, "filter": "vivid", "autoGrade": false, "rotation": 90}"#).unwrap(),
        );
        assert_eq!(s.profiles_version, PROFILES_VERSION);
        let d = &s.profiles[DEFAULT_PROFILE_KEY];
        assert_eq!((d.fps, d.filter.as_deref(), d.auto_grade, d.rotation), (Some(60), Some("vivid"), Some(false), Some(90)));
        // Fresh install: built-in defaults, no default profile stored.
        assert_eq!(Settings::default().profiles.len(), 0);
        assert!(!Settings::default().auto_grade && Settings::default().stabilize);
        assert_eq!((Settings::default().fps, Settings::default().beauty, Settings::default().cinematic_bars), (30, 0, false));
    }

    #[test]
    fn enhance_fields_sanitize() {
        let s = Settings::sanitized(serde_json::from_str(r#"{"filter": "nope", "beauty": 9000, "autoGrade": true, "stabilize": true}"#).unwrap());
        assert_eq!(s.filter, "none");
        assert_eq!(s.beauty, 100);
        assert!(s.auto_grade && s.stabilize);
        assert_eq!(s.enhance().filter, FilterPreset::None);
        let s = Settings::sanitized(serde_json::from_str(r#"{"filter": "vivid", "beauty": 25}"#).unwrap());
        // Missing fields load as the first-run defaults: auto-grade and stabilization on.
        assert_eq!(s.enhance(), Enhance { filter: FilterPreset::Vivid, beauty: 25, auto: false, stabilize: true, letterbox: false });
    }

    #[test]
    fn codec_defaults_to_h264_and_reads_h265() {
        let settings = Settings::default();
        assert_eq!(settings.codec, Codec::H264);
        let h265 = Settings::sanitized(serde_json::from_str::<Settings>(r#"{"codec":"h265","fps":60}"#).unwrap());
        assert_eq!(h265.codec, Codec::H265);
        let bad = Settings::sanitized(serde_json::from_str::<Settings>(r#"{"codec":null,"fps":60}"#).unwrap());
        assert_eq!((bad.codec, bad.fps), (Codec::H264, 60));
    }

    #[test]
    fn bitrate_follows_resolution_and_fps_unless_set() {
        let mut s = Settings::default();
        assert_eq!(s.bitrate(), 16_000_000);
        s.fps = 60;
        assert_eq!(s.bitrate(), 21_000_000);
        (s.vcam_width, s.vcam_height, s.fps) = (1280, 720, 30);
        assert_eq!(s.bitrate(), 8_000_000);
        (s.vcam_width, s.vcam_height) = (3840, 2160);
        assert_eq!(s.bitrate(), 40_000_000);
        s.bitrate_mbps = Some(25);
        assert_eq!(s.bitrate(), 25_000_000);
    }

    #[test]
    fn presets_of_0_1_migrate() {
        let load = |json: &str| Settings::sanitized(serde_json::from_str(json).unwrap());
        let s = load(r#"{"quality": "smooth"}"#);
        assert_eq!((s.fps, s.allow_high_speed, s.vcam_height, s.quality), (60, true, 1080, None));
        let s = load(r#"{"quality": "economy"}"#);
        assert_eq!((s.fps, s.vcam_width, s.vcam_height), (30, 1280, 720));
        let s = load(r#"{"quality": "economy", "vcamWidth": 3840, "vcamHeight": 2160}"#);
        assert_eq!(s.vcam_height, 2160);
        let s = load(r#"{"quality": "standard", "fps": 45}"#);
        assert_eq!((s.fps, s.vcam_height), (30, 1080));
        assert!(!serde_json::to_string(&s).unwrap().contains("quality"));
    }
}
