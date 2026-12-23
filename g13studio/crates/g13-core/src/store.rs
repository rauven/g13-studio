//! Saving profiles/settings as JSON files, and picking the active profile.

use crate::model::{AppWhen, Preset, Profile, Settings};
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

pub struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn new(dir: impl Into<PathBuf>) -> std::io::Result<Self> {
        let dir = dir.into();
        fs::create_dir_all(dir.join("profiles"))?;
        Ok(Store { dir })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn profile_path(&self, id: Uuid) -> PathBuf {
        self.dir.join("profiles").join(format!("{id}.json"))
    }

    /// Load all profiles (sorted by name) and report files that failed.
    pub fn load_profiles(&self) -> (Vec<Profile>, Vec<String>) {
        let mut out = Vec::new();
        let mut errors = Vec::new();
        if let Ok(rd) = fs::read_dir(self.dir.join("profiles")) {
            for e in rd.flatten() {
                let path = e.path();
                if path.extension().and_then(|s| s.to_str()) != Some("json") {
                    continue;
                }
                match fs::read_to_string(&path).map_err(|e| e.to_string())
                    .and_then(|s| serde_json::from_str::<Profile>(&s).map_err(|e| e.to_string()))
                {
                    Ok(mut p) => {
                        p.upgrade();
                        out.push(p);
                    }
                    Err(err) => errors.push(format!("{}: {err}", path.display())),
                }
            }
        }
        out.sort_by_key(|p| p.name.to_lowercase());
        (out, errors)
    }

    pub fn save_profile(&self, p: &Profile) -> std::io::Result<()> {
        write_atomic(&self.profile_path(p.id), &serde_json::to_vec_pretty(p)?)
    }

    pub fn delete_profile(&self, id: Uuid) -> std::io::Result<()> {
        let path = self.profile_path(id);
        if path.exists() {
            fs::remove_file(path)?;
        }
        Ok(())
    }

    pub fn load_settings(&self) -> Settings {
        fs::read_to_string(self.dir.join("settings.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save_settings(&self, s: &Settings) -> std::io::Result<()> {
        write_atomic(&self.dir.join("settings.json"), &serde_json::to_vec_pretty(s)?)
    }

    /// Saved key presets (presets.json), sorted by name.
    pub fn load_presets(&self) -> Vec<Preset> {
        let mut v: Vec<Preset> = fs::read_to_string(self.dir.join("presets.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        v.sort_by_key(|p| p.name.to_lowercase());
        v
    }

    pub fn save_presets(&self, v: &[Preset]) -> std::io::Result<()> {
        write_atomic(&self.dir.join("presets.json"), &serde_json::to_vec_pretty(v)?)
    }
}

fn write_atomic(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, data)?;
    fs::rename(&tmp, path)
}

/// Why a profile is active.
#[derive(Clone, Debug, PartialEq)]
pub enum ActiveReason {
    Focused(String),
    Running(String),
    Default,
    /// Auto-switch is off or nothing matched and there is no default.
    Manual,
}

/// Pick the active profile: an app focused-rule first, then a running-rule,
/// then the default profile.
pub fn choose_profile(
    profiles: &[Profile],
    settings: &Settings,
    foreground: Option<&str>,
    running: &[String],
) -> (Option<Uuid>, ActiveReason) {
    if settings.auto_switch {
        if let Some(fg) = foreground {
            for p in profiles {
                if let Some(r) = p.apps.iter().find(|r| r.when == AppWhen::Focused && r.matches(fg)) {
                    return (Some(p.id), ActiveReason::Focused(r.file_name().to_string()));
                }
            }
        }
        for p in profiles {
            for r in p.apps.iter().filter(|r| r.when == AppWhen::Running) {
                if running.iter().any(|exe| r.matches(exe)) {
                    return (Some(p.id), ActiveReason::Running(r.file_name().to_string()));
                }
            }
        }
    }
    let default = settings.default_profile.filter(|id| profiles.iter().any(|p| p.id == *id));
    match default {
        Some(id) => (Some(id), ActiveReason::Default),
        None => (profiles.first().map(|p| p.id), ActiveReason::Manual),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::AppRule;

    #[test]
    fn chooses_by_focus_then_running_then_default() {
        let mut game = Profile::new("Game");
        game.apps.push(AppRule { exe: "game.exe".into(), when: AppWhen::Focused });
        let mut music = Profile::new("Music");
        music.apps.push(AppRule { exe: "spotify.exe".into(), when: AppWhen::Running });
        let base = Profile::new("Base");
        let settings = Settings { default_profile: Some(base.id), ..Default::default() };
        let all = vec![game.clone(), music.clone(), base.clone()];
        let running = vec![r"C:\x\Spotify.exe".to_string()];

        assert_eq!(choose_profile(&all, &settings, Some(r"D:\g\Game.exe"), &running).0, Some(game.id));
        assert_eq!(choose_profile(&all, &settings, Some(r"C:\notepad.exe"), &running).0, Some(music.id));
        assert_eq!(choose_profile(&all, &settings, Some(r"C:\notepad.exe"), &[]),
                   (Some(base.id), ActiveReason::Default));
        let off = Settings { auto_switch: false, ..settings };
        assert_eq!(choose_profile(&all, &off, Some(r"D:\g\Game.exe"), &running).0, Some(base.id));
    }

    #[test]
    fn save_and_load() {
        let dir = std::env::temp_dir().join(format!("g13-store-test-{}", Uuid::new_v4()));
        let store = Store::new(&dir).unwrap();
        let p = Profile::new("Saved");
        store.save_profile(&p).unwrap();
        let (loaded, errs) = store.load_profiles();
        assert!(errs.is_empty());
        assert_eq!(loaded, vec![p.clone()]);
        store.delete_profile(p.id).unwrap();
        assert!(store.load_profiles().0.is_empty());
        let _ = fs::remove_dir_all(dir);
    }
}
