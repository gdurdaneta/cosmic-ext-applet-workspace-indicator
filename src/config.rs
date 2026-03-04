use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ColorPreset {
    Accent,
    Cyan,
    Green,
    Purple,
    Orange,
    Pink,
    White,
}

impl Default for ColorPreset {
    fn default() -> Self {
        Self::Accent
    }
}

impl ColorPreset {
    pub const ALL: &[ColorPreset] = &[
        ColorPreset::Accent,
        ColorPreset::Cyan,
        ColorPreset::Green,
        ColorPreset::Purple,
        ColorPreset::Orange,
        ColorPreset::Pink,
        ColorPreset::White,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            Self::Accent => "Acento",
            Self::Cyan => "Cyan",
            Self::Green => "Verde",
            Self::Purple => "Violeta",
            Self::Orange => "Naranja",
            Self::Pink => "Rosa",
            Self::White => "Blanco",
        }
    }

    pub fn to_rgba(&self) -> [f32; 4] {
        match self {
            Self::Accent => [0.0, 0.0, 0.0, 0.0],
            Self::Cyan => [0.0, 0.85, 0.87, 1.0],
            Self::Green => [0.30, 0.85, 0.40, 1.0],
            Self::Purple => [0.65, 0.35, 0.90, 1.0],
            Self::Orange => [1.0, 0.60, 0.20, 1.0],
            Self::Pink => [0.95, 0.35, 0.60, 1.0],
            Self::White => [0.92, 0.92, 0.92, 1.0],
        }
    }

    pub fn is_accent(&self) -> bool {
        matches!(self, Self::Accent)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub active_color: ColorPreset,
    pub inactive_opacity: f32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            active_color: ColorPreset::default(),
            inactive_opacity: 0.35,
        }
    }
}

fn config_path() -> PathBuf {
    let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("~/.config"));
    base.join("cosmic")
        .join(crate::applet::APP_ID)
        .join("config.json")
}

impl Config {
    pub fn load() -> Self {
        let path = config_path();
        match std::fs::read_to_string(&path) {
            Ok(json) => serde_json::from_str(&json).unwrap_or_default(),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) {
        let path = config_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(&path, json);
        }
    }
}
