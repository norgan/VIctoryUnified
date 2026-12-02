//! What the player chose, kept in `launcher-settings.toml` in the install folder.
//!
//! The game's configuration is one text of `NAME=value` lines ([`Settings::config`],
//! `crate::config`): the Game Options page's controls, the presets and the upscaler
//! and frame-generation choices all read and write that text, so there is one place
//! for each setting. Only what is not a game variable is kept beside it: the game
//! folder, saved profiles, and the launcher's own tools (OptiScaler, Smooth Motion).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::config;

/// A starting point a beginner picks: it sets a few variables in the configuration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    Balanced,
    MaxPerformance,
    Quality,
    Custom,
}

impl Preset {
    pub const PICKABLE: [Preset; 3] = [Preset::MaxPerformance, Preset::Balanced, Preset::Quality];

    pub fn name(self) -> &'static str {
        match self {
            Preset::Balanced => "Balanced",
            Preset::MaxPerformance => "Max performance",
            Preset::Quality => "Quality",
            Preset::Custom => "Custom",
        }
    }

    /// What the card says (measured on an RTX 4060 8 GB + i7-14700F, 2026-11-27).
    pub fn blurb(self) -> &'static str {
        match self {
            Preset::Balanced => "Default settings with FSR upscaling at half render size.",
            Preset::MaxPerformance => "Half render size with the in-place and fine-grained descriptor sync options enabled.",
            Preset::Quality => "The game's 2/3 render scale for a sharper image.",
            Preset::Custom => "Your own mix of settings (Game Options).",
        }
    }

    /// The variables the preset decides (`None`: not set).
    fn values(self) -> &'static [(&'static str, Option<&'static str>)] {
        match self {
            Preset::Balanced => &[("VICTORY_RENDER_SCALE", Some("0.5")), ("VICTORY_SYNC_IN_PLACE", None), ("VICTORY_SYNC_FINE", None), ("VICTORY_THIN_THREADS", Some("6")), ("VICTORY_LAND_THREADS", None), ("VICTORY_BVH_BUILDER", None)],
            Preset::MaxPerformance => &[("VICTORY_RENDER_SCALE", Some("0.5")), ("VICTORY_SYNC_IN_PLACE", Some("1")), ("VICTORY_SYNC_FINE", Some("1")), ("VICTORY_THIN_THREADS", Some("6")), ("VICTORY_LAND_THREADS", None), ("VICTORY_BVH_BUILDER", None)],
            Preset::Quality => &[("VICTORY_RENDER_SCALE", None), ("VICTORY_SYNC_IN_PLACE", None), ("VICTORY_SYNC_FINE", None), ("VICTORY_THIN_THREADS", Some("6")), ("VICTORY_LAND_THREADS", None), ("VICTORY_BVH_BUILDER", None)],
            Preset::Custom => &[],
        }
    }
}

/// Who upscales (shown as one choice; all but OptiScaler are game variables).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Upscaler {
    Off,
    Fsr,
    DlssNative,
    DlssOptiScaler,
}

/// Who generates frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameGen {
    Off,
    Dlss,
    OpticalFlow,
    OptiScaler,
    SmoothMotion,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub game_dir: String,
    /// The game's configuration: `NAME=value` lines (`crate::config`).
    pub config: String,
    /// Saved configurations by name.
    pub profiles: BTreeMap<String, String>,
    /// DLSS through OptiScaler (a launcher tool: set up and started by the launcher).
    pub optiscaler_upscaling: bool,
    /// OptiScaler's FSR frame generation (End toggles it in game).
    pub optiscaler_fg: bool,
    /// OptiScaler's frame generation on from the start.
    pub framegen_at_start: bool,
    /// NVIDIA Smooth Motion (the driver's own; needs administrator rights to turn on).
    pub smooth_motion: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            game_dir: String::new(),
            config: config::defaults(),
            profiles: BTreeMap::new(),
            optiscaler_upscaling: false,
            optiscaler_fg: false,
            framegen_at_start: false,
            smooth_motion: false,
        }
    }
}

/// Whether the game runs native DLSS with `text`, as its settings read it
/// (`apps/victory/src/session_settings.rs`): `VICTORY_DLSS=0` is off; otherwise a DLSS
/// quality other than `off`, or `VICTORY_DLSS=1`, turns it on.
pub fn dlss_on(text: &str) -> bool {
    match config::get(text, "VICTORY_DLSS").map(str::trim) {
        Some("0") => false,
        dlss => config::get(text, "VICTORY_DLSS_MODE").map_or(dlss == Some("1"), |m| !m.trim().eq_ignore_ascii_case("off")),
    }
}

/// Whether the game runs DLSS Frame Generation with `text`: `VICTORY_FRAMEGEN=1`, or,
/// with it not set, a multiplier (`VICTORY_FRAMEGEN_X`) and a type other than `fsr`.
pub fn framegen_on(text: &str) -> bool {
    let fsr = config::get(text, "VICTORY_MENU_FG_TYPE").is_some_and(|t| t.trim() == "fsr");
    match config::get(text, "VICTORY_FRAMEGEN").map(str::trim) {
        Some(v) => v == "1" && !fsr,
        None => config::get(text, "VICTORY_FRAMEGEN_X").is_some() && !fsr,
    }
}

fn is_on(text: &str, name: &str) -> bool {
    crate::vars::find(name).is_some_and(|v| match v.kind {
        crate::vars::Kind::Switch(on) => on.is_on(config::get(text, name)),
        _ => config::get(text, name).is_some(),
    })
}

impl Settings {
    pub fn get(&self, name: &str) -> Option<&str> {
        config::get(&self.config, name)
    }

    pub fn set(&mut self, name: &str, value: Option<&str>) {
        config::set(&mut self.config, name, value);
    }

    /// Sets what `preset` decides; everything else stays.
    pub fn apply(&mut self, preset: Preset) {
        for (name, value) in preset.values() {
            self.set(name, *value);
        }
    }

    /// The preset the configuration is, or Custom.
    pub fn preset(&self) -> Preset {
        Preset::PICKABLE
            .into_iter()
            .find(|p| p.values().iter().all(|(name, value)| match value {
                Some(v) => self.get(name).map(str::trim) == Some(*v),
                None => self.get(name).is_none() || (name.starts_with("VICTORY_SYNC") && self.get(name) == Some("0")),
            }))
            .unwrap_or(Preset::Custom)
    }

    pub fn upscaler(&self) -> Upscaler {
        if self.optiscaler_upscaling {
            Upscaler::DlssOptiScaler
        } else if dlss_on(&self.config) {
            Upscaler::DlssNative
        } else if is_on(&self.config, "VICTORY_OWN_UPSCALER")
            && self.get("VICTORY_RENDER_SCALE").and_then(|v| v.trim().parse::<f64>().ok()) == Some(1.0)
        {
            Upscaler::Off
        } else {
            Upscaler::Fsr
        }
    }

    /// Sets the variables `choice` means (all visible in the configuration).
    pub fn set_upscaler(&mut self, choice: Upscaler) {
        if choice == self.upscaler() {
            return;
        }
        let was_off = self.upscaler() == Upscaler::Off;
        self.optiscaler_upscaling = choice == Upscaler::DlssOptiScaler;
        // Off is written as 0 while a DLSS quality is set: the game turns DLSS on from that alone.
        let off = self.get("VICTORY_DLSS_MODE").is_some().then_some("0");
        self.set("VICTORY_DLSS", if choice == Upscaler::DlssNative { Some("1") } else { off });
        if choice == Upscaler::DlssNative && self.get("VICTORY_DLSS_MODE").is_none() {
            self.set("VICTORY_DLSS_MODE", Some("quality"));
        }
        if choice == Upscaler::Off {
            self.set("VICTORY_OWN_UPSCALER", Some("1"));
            self.set("VICTORY_RENDER_SCALE", Some("1.0"));
        } else {
            self.set("VICTORY_OWN_UPSCALER", None);
            if was_off {
                self.set("VICTORY_RENDER_SCALE", Some("0.5"));
            }
        }
    }

    pub fn framegen(&self) -> FrameGen {
        if self.smooth_motion {
            FrameGen::SmoothMotion
        } else if self.optiscaler_fg {
            FrameGen::OptiScaler
        } else if framegen_on(&self.config) {
            FrameGen::Dlss
        } else if self.get("VICTORY_OFG_X").is_some_and(|x| matches!(x.trim(), "2" | "3" | "4" | "6")) {
            FrameGen::OpticalFlow
        } else {
            FrameGen::Off
        }
    }

    /// Sets the variables `choice` means. DLSS Frame Generation needs ordered
    /// submission: thin lists off and async submit on (written, not hidden).
    pub fn set_framegen(&mut self, choice: FrameGen) {
        let was = self.framegen();
        self.smooth_motion = choice == FrameGen::SmoothMotion;
        self.optiscaler_fg = choice == FrameGen::OptiScaler;
        if choice == FrameGen::OpticalFlow {
            if was != FrameGen::OpticalFlow {
                self.set("VICTORY_OFG_X", Some("2"));
            }
        } else {
            self.set("VICTORY_OFG_X", None);
        }
        if choice == FrameGen::Dlss {
            self.set("VICTORY_FRAMEGEN", Some("1"));
            if self.get("VICTORY_FRAMEGEN_X").is_none_or(|x| x.trim() == "0") {
                self.set("VICTORY_FRAMEGEN_X", Some("2"));
            }
            self.set("VICTORY_THIN", Some("0"));
            self.set("VICTORY_ASYNC_SUBMIT", Some("1"));
            if self.get("VICTORY_MENU_FG_TYPE") == Some("fsr") {
                self.set("VICTORY_MENU_FG_TYPE", None);
            }
        } else {
            self.set("VICTORY_FRAMEGEN", None);
            self.set("VICTORY_FRAMEGEN_X", None);
            if was == FrameGen::Dlss {
                self.set("VICTORY_THIN", Some("1"));
                self.set("VICTORY_ASYNC_SUBMIT", None);
            }
        }
    }

    pub fn file(root: &Path) -> PathBuf {
        root.join("launcher-settings.toml")
    }

    pub fn load(root: &Path) -> Settings {
        std::fs::read_to_string(Self::file(root))
            .ok()
            .and_then(|text| Self::parse(&text))
            .unwrap_or_default()
    }

    /// Settings from a file's text; a file from before the Game Options page is
    /// turned into a configuration with the same effect.
    pub fn parse(text: &str) -> Option<Settings> {
        let has_config = text.lines().any(|l| l.trim_start().starts_with("config"));
        if has_config {
            return toml::from_str(text).ok();
        }
        let old: Legacy = toml::from_str(text).ok()?;
        Some(old.into_settings(text))
    }

    pub fn save(&self, root: &Path) -> std::io::Result<()> {
        let text = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        let file = Self::file(root);
        let tmp = file.with_extension("toml.tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(tmp, file)
    }
}

/// The settings file before the Game Options page.
#[derive(Deserialize)]
#[serde(default)]
struct Legacy {
    game_dir: String,
    scale: String,
    upscaler: String,
    dlss_mode: String,
    dlss_model: String,
    dlss_fg_multiplier: u32,
    framegen: String,
    framegen_at_start: bool,
    menus_60: bool,
    fps_cap: u32,
    options: BTreeMap<String, String>,
    sync_in_place: bool,
    sync_fine: bool,
    draw_threads: u32,
    landing_threads: u32,
    agility: String,
    raytracing: bool,
    extra_env: String,
}

impl Default for Legacy {
    fn default() -> Self {
        Legacy {
            game_dir: String::new(),
            scale: "Half".into(),
            upscaler: "Fsr".into(),
            dlss_mode: "quality".into(),
            dlss_model: "default".into(),
            dlss_fg_multiplier: 2,
            framegen: "Off".into(),
            framegen_at_start: false,
            menus_60: true,
            fps_cap: 0,
            options: BTreeMap::new(),
            sync_in_place: false,
            sync_fine: false,
            draw_threads: 6,
            landing_threads: 0,
            agility: "Auto".into(),
            raytracing: false,
            extra_env: String::new(),
        }
    }
}

impl Legacy {
    fn into_settings(self, text: &str) -> Settings {
        let mut s = Settings { game_dir: self.game_dir.clone(), ..Settings::default() };
        if self.scale == "TwoThirds" {
            s.set("VICTORY_RENDER_SCALE", None);
        }
        let cap = if text.lines().any(|l| l.trim_start().starts_with("fps_cap")) { self.fps_cap } else if self.menus_60 { 60 } else { 30 };
        s.set("VICTORY_FRAME_INTERVAL_MS", Some(match cap { 30 => "33.333", 120 => "8.333", 1000 => "1", _ => "16.667" }));
        if self.sync_in_place {
            s.set("VICTORY_SYNC_IN_PLACE", Some("1"));
        }
        if self.sync_fine {
            s.set("VICTORY_SYNC_FINE", Some("1"));
        }
        s.set("VICTORY_THIN_THREADS", Some(&self.draw_threads.clamp(1, 32).to_string()));
        if self.landing_threads > 0 {
            s.set("VICTORY_LAND_THREADS", Some(&self.landing_threads.clamp(1, 16).to_string()));
        }
        match self.agility.as_str() {
            "On" => s.set("VICTORY_AGILITY", Some("1")),
            "Off" => s.set("VICTORY_AGILITY", Some("0")),
            _ => {}
        }
        if self.raytracing {
            for name in ["VICTORY_BVH_BUILDER", "VICTORY_BVH_SIZES_WAIT", "VICTORY_NO_WATCHDOG"] {
                s.set(name, Some("1"));
            }
            s.set("VICTORY_RENDER_SCALE", None);
        }
        match self.upscaler.as_str() {
            "DlssNative" => {
                s.set_upscaler(Upscaler::DlssNative);
                s.set("VICTORY_DLSS_MODE", Some(&self.dlss_mode));
                if self.dlss_model != "default" {
                    s.set("VICTORY_DLSS_PRESET", Some(&self.dlss_model));
                }
            }
            "DlssOptiScaler" => s.set_upscaler(Upscaler::DlssOptiScaler),
            "Off" => s.set_upscaler(Upscaler::Off),
            _ => {}
        }
        match self.framegen.as_str() {
            "DlssStreamline" => {
                s.set_framegen(FrameGen::Dlss);
                s.set("VICTORY_FRAMEGEN_X", Some(&self.dlss_fg_multiplier.clamp(2, 6).to_string()));
            }
            "OptiScaler" => s.set_framegen(FrameGen::OptiScaler),
            "SmoothMotion" => s.set_framegen(FrameGen::SmoothMotion),
            _ => {}
        }
        s.framegen_at_start = self.framegen_at_start;
        for (name, value) in &self.options {
            if !crate::vars::NO_EFFECT.contains(&name.as_str()) && !value.is_empty() {
                s.set(name, Some(value));
            }
        }
        if !self.extra_env.trim().is_empty() {
            config::merge(&mut s.config, &self.extra_env);
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_set_variables_and_changes_make_custom() {
        let mut s = Settings::default();
        assert_eq!(s.preset(), Preset::Balanced);
        s.apply(Preset::MaxPerformance);
        assert_eq!(s.preset(), Preset::MaxPerformance);
        assert_eq!(s.get("VICTORY_SYNC_FINE"), Some("1"));
        s.set("VICTORY_THIN_THREADS", Some("8"));
        assert_eq!(s.preset(), Preset::Custom);
        s.apply(Preset::Quality);
        assert_eq!((s.preset(), s.get("VICTORY_RENDER_SCALE")), (Preset::Quality, None));
        // A preset leaves everything it does not decide alone.
        assert_eq!(s.get("VICTORY_AMBIENT"), Some("0.8"));
        let text = toml::to_string_pretty(&s).unwrap();
        assert_eq!(Settings::parse(&text).unwrap(), s);
    }

    #[test]
    fn upscaler_and_frame_generation_are_views_of_the_variables() {
        let mut s = Settings::default();
        assert_eq!(s.upscaler(), Upscaler::Fsr);
        s.set_upscaler(Upscaler::Off);
        assert_eq!((s.get("VICTORY_OWN_UPSCALER"), s.get("VICTORY_RENDER_SCALE")), (Some("1"), Some("1.0")));
        s.set_upscaler(Upscaler::DlssNative);
        assert_eq!((s.get("VICTORY_DLSS"), s.get("VICTORY_OWN_UPSCALER"), s.get("VICTORY_RENDER_SCALE")), (Some("1"), None, Some("0.5")));
        // Typing the variables is the same as choosing: as the game reads them, a DLSS
        // quality alone turns DLSS on, and VICTORY_DLSS=0 turns it off.
        s.set("VICTORY_DLSS", None);
        assert_eq!(s.upscaler(), Upscaler::DlssNative);
        s.set("VICTORY_DLSS", Some("0"));
        assert_eq!(s.upscaler(), Upscaler::Fsr);
        s.set_upscaler(Upscaler::DlssNative);
        s.set_upscaler(Upscaler::Fsr);
        assert_eq!((s.get("VICTORY_DLSS"), s.upscaler()), (Some("0"), Upscaler::Fsr));
        assert!(framegen_on("VICTORY_FRAMEGEN_X=3\n") && !framegen_on("VICTORY_FRAMEGEN_X=3\nVICTORY_FRAMEGEN=0\n"));
        s.set_framegen(FrameGen::Dlss);
        assert_eq!((s.get("VICTORY_FRAMEGEN"), s.get("VICTORY_FRAMEGEN_X"), s.get("VICTORY_THIN"), s.get("VICTORY_ASYNC_SUBMIT")), (Some("1"), Some("2"), Some("0"), Some("1")));
        s.set_framegen(FrameGen::Off);
        assert_eq!((s.get("VICTORY_FRAMEGEN"), s.get("VICTORY_THIN"), s.get("VICTORY_ASYNC_SUBMIT")), (None, Some("1"), None));
    }

    #[test]
    fn an_old_settings_file_keeps_its_choices() {
        let old = "game_dir = 'D:\\game'\nscale = \"Half\"\nupscaler = \"DlssNative\"\ndlss_mode = \"performance\"\nframegen = \"DlssStreamline\"\ndlss_fg_multiplier = 3\nmenus_60 = false\nsync_in_place = true\ndraw_threads = 8\nextra_env = \"VICTORY_LOG=info\"\n[options]\nVICTORY_VSYNC = \"1\"\nVICTORY_WATER_LIGHT = \"0\"\n";
        let s = Settings::parse(old).unwrap();
        assert_eq!(s.game_dir, "D:\\game");
        for (k, v) in [("VICTORY_DLSS", "1"), ("VICTORY_DLSS_MODE", "performance"), ("VICTORY_FRAMEGEN_X", "3"), ("VICTORY_FRAME_INTERVAL_MS", "33.333"), ("VICTORY_SYNC_IN_PLACE", "1"), ("VICTORY_THIN_THREADS", "8"), ("VICTORY_LOG", "info"), ("VICTORY_VSYNC", "1")] {
            assert_eq!(s.get(k), Some(v), "{k}");
        }
        assert_eq!(s.get("VICTORY_WATER_LIGHT"), None);
        assert!(config::check(&s.config).iter().all(|i| i.severity != config::Severity::Error));
    }
}
