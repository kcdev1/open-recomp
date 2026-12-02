//! Game catalog entries: `kb/games/<platform>-<id>.toml`.
//!
//! A game's scope is `platform/<platform>/game/<id lowercase>`, which ties it
//! to every finding and attempt about it.

use serde::{Deserialize, Serialize};

pub const GAMES_DIR: &str = "kb/games";
pub const COVERS_DIR: &str = "kb/games/covers";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Game {
    /// The original game's name.
    pub name: String,
    /// The recomp project's own name, if it has one (e.g. "Longshot").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Platform slug: n64, ps1, ps2, ps3, psp, gc, wii, x360, xbox, switch, ...
    pub platform: String,
    /// Title id or serial, e.g. 4D5307E6 or SLUS-20062.
    pub id: String,
    pub status: GameStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub year: Option<u16>,
    /// Recomp repos (`owner/name`) working on this game.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub repos: Vec<String>,
    /// `https://...` image, or a file under `kb/games/covers/`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    /// PC platforms the recomp runs on: windows, linux, macos, android, web.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub targets: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Current state per PC platform, e.g. windows = "works", linux = "planned".
    /// Platforms listed in `targets` but not here count as "works".
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub support: std::collections::BTreeMap<String, Support>,
}

/// How well a recomp runs on a PC platform right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Support {
    Works,
    Partial,
    Broken,
    Planned,
}

impl std::str::FromStr for Support {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        serde_json::from_value(serde_json::Value::String(s.to_lowercase()))
            .map_err(|_| format!("unknown support {s:?} (works, partial, broken, planned)"))
    }
}

impl Game {
    /// Effective support per platform (`support`, plus `targets` as works).
    pub fn support_map(&self) -> std::collections::BTreeMap<String, Support> {
        let mut m = self.support.clone();
        for t in &self.targets {
            m.entry(t.clone()).or_insert(Support::Works);
        }
        m
    }

    /// Platforms it runs on today (works or partial).
    pub fn runs_on(&self) -> Vec<String> {
        self.support_map()
            .into_iter()
            .filter(|(_, s)| matches!(s, Support::Works | Support::Partial))
            .map(|(k, _)| k)
            .collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GameStatus {
    /// Someone wants to start.
    Planned,
    /// Recompilation work under way, doesn't boot yet.
    InProgress,
    /// Boots, gets in game with problems.
    Boots,
    /// Playable start to finish with known issues.
    Playable,
    /// Done.
    Complete,
}

impl std::str::FromStr for GameStatus {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        serde_json::from_value(serde_json::Value::String(s.into()))
            .map_err(|_| format!("unknown status {s:?} (planned, in-progress, boots, playable, complete)"))
    }
}

impl Game {
    pub fn scope(&self) -> String {
        format!("platform/{}/game/{}", self.platform, self.id.to_lowercase())
    }

    pub fn path(&self) -> String {
        format!("{GAMES_DIR}/{}-{}.toml", self.platform, self.id.to_lowercase())
    }

    pub fn render(&self) -> String {
        toml::to_string(self).expect("Game always serializes")
    }
}

pub const TARGETS: &[&str] = &["windows", "linux", "macos", "android", "web"];

pub fn is_platform(s: &str) -> bool {
    (2..=12).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

pub fn is_game_id(s: &str) -> bool {
    (1..=32).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Cover is an https URL or a `kb/games/covers/<name>.{png,jpg,jpeg,webp}` path.
pub fn is_cover(s: &str) -> bool {
    if let Some(rest) = s.strip_prefix("https://") {
        return s.len() <= 300 && !rest.is_empty() && !s.contains(char::is_whitespace) && !s.contains('"');
    }
    let Some(name) = s.strip_prefix(&format!("{COVERS_DIR}/")) else { return false };
    let ok_ext = [".png", ".jpg", ".jpeg", ".webp"].iter().any(|e| name.to_ascii_lowercase().ends_with(e));
    ok_ext
        && name.len() <= 80
        && !name.starts_with('.')
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn sample() -> Game {
        Game {
            name: "Example Racer".into(),
            title: Some("Turbo Recomp".into()),
            targets: vec!["windows".into(), "linux".into()],
            platform: "x360".into(),
            id: "4D5307E6".into(),
            status: GameStatus::InProgress,
            region: Some("NTSC-U".into()),
            year: Some(2007),
            repos: vec!["someone/example-racer-recomp".into()],
            cover: Some("kb/games/covers/x360-4d5307e6.png".into()),
            tags: vec!["racing".into()],
            description: None,
            support: [("macos".to_string(), Support::Planned)].into_iter().collect(),
        }
    }

    #[test]
    fn roundtrip_and_paths() {
        let g = sample();
        assert_eq!(toml::from_str::<Game>(&g.render()).unwrap(), g);
        assert_eq!(g.scope(), "platform/x360/game/4d5307e6");
        assert_eq!(g.path(), "kb/games/x360-4d5307e6.toml");
    }

    #[test]
    fn support() {
        let g = sample();
        let m = g.support_map();
        assert_eq!(m["windows"], Support::Works);
        assert_eq!(m["macos"], Support::Planned);
        assert_eq!(g.runs_on(), vec!["linux", "windows"]);
        assert_eq!(toml::from_str::<Game>(&g.render()).unwrap(), g);
        assert!(g.render().contains("[support]\nmacos = \"planned\""));
    }

    #[test]
    fn covers() {
        assert!(is_cover("https://example.com/a.png"));
        assert!(is_cover(
            "https://raw.githubusercontent.com/libretro-thumbnails/Nintendo_-_Nintendo_64/master/Named_Boxarts/Super%20Mario%2064%20(USA).png"
        ));
        assert!(is_cover("kb/games/covers/x360-4d5307e6.webp"));
        assert!(!is_cover("http://example.com/a.png"));
        assert!(!is_cover("kb/games/covers/../../secret.png"));
        assert!(!is_cover("kb/games/covers/a.svg"));
        assert!(!is_cover("javascript:alert(1)"));
    }

    #[test]
    fn ids() {
        assert!(is_platform("x360") && is_platform("n64") && !is_platform("X360"));
        assert!(is_game_id("SLUS-20062") && !is_game_id("a b"));
    }
}
