use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_language")]
    pub language: String,
}

fn default_theme() -> String {
    "light-blue".into()
}

fn default_language() -> String {
    "es-ES".into()
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: default_theme(),
            language: default_language(),
        }
    }
}

fn path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
    Some(base.join("novahub").join("settings.json"))
}

pub fn load() -> Settings {
    let Some(path) = path() else {
        return Settings::default();
    };
    let Ok(text) = std::fs::read_to_string(path) else {
        return Settings::default();
    };
    let mut settings: Settings = serde_json::from_str(&text).unwrap_or_default();
    settings.theme = migrate_theme(&settings.theme).to_string();
    if !matches!(settings.language.as_str(), "pt-BR" | "en-US" | "es-ES") {
        settings.language = default_language();
    }
    settings
}

pub fn save(settings: &Settings) {
    let Some(path) = path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(text) = serde_json::to_string_pretty(settings) {
        let _ = std::fs::write(path, text);
    }
}

fn migrate_theme(key: &str) -> &str {
    match key {
        "cyan" => "light-blue",
        "violet" => "space-purple",
        "amber" => "golden-yellow",
        "dark-blue" => "midnight-blue",
        "" => "light-blue",
        other => other,
    }
}
