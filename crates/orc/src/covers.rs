//! Box art from libretro-thumbnails (https://github.com/libretro-thumbnails),
//! the collection RetroArch uses: one repo per console, files named after
//! No-Intro/Redump titles, e.g. `Named_Boxarts/Super Mario 64 (USA).png`.
//! Covers are linked (raw.githubusercontent.com), never copied into the repo.
//! The directory listing is cached for a week.

use crate::forge;
use crate::project::data_dir;
use anyhow::{bail, Context, Result};
use orc_kb::text::term_set;
use std::collections::HashSet;

const ORG: &str = "libretro-thumbnails";

/// Our console slug -> libretro-thumbnails repo.
pub fn system(platform: &str) -> Option<&'static str> {
    Some(match platform {
        "n64" => "Nintendo_-_Nintendo_64",
        "gc" => "Nintendo_-_GameCube",
        "wii" => "Nintendo_-_Wii",
        "wiiu" => "Nintendo_-_Wii_U",
        "snes" => "Nintendo_-_Super_Nintendo_Entertainment_System",
        "nes" => "Nintendo_-_Nintendo_Entertainment_System",
        "gb" => "Nintendo_-_Game_Boy",
        "gbc" => "Nintendo_-_Game_Boy_Color",
        "gba" => "Nintendo_-_Game_Boy_Advance",
        "nds" => "Nintendo_-_Nintendo_DS",
        "3ds" => "Nintendo_-_Nintendo_3DS",
        "ps1" => "Sony_-_PlayStation",
        "ps2" => "Sony_-_PlayStation_2",
        "ps3" => "Sony_-_PlayStation_3",
        "ps4" => "Sony_-_PlayStation_4",
        "psp" => "Sony_-_PlayStation_Portable",
        "vita" => "Sony_-_PlayStation_Vita",
        "xbox" => "Microsoft_-_Xbox",
        "x360" => "Microsoft_-_Xbox_360",
        "dc" => "Sega_-_Dreamcast",
        "saturn" => "Sega_-_Saturn",
        "genesis" => "Sega_-_Mega_Drive_-_Genesis",
        "sms" => "Sega_-_Master_System_-_Mark_III",
        "segacd" => "Sega_-_Mega-CD_-_Sega_CD",
        "sega32x" => "Sega_-_32X",
        _ => return None,
    })
}

/// File names in `Named_Boxarts/`, cached for 7 days.
fn names(sys: &str) -> Result<Vec<String>> {
    let cache = data_dir().join("libretro").join(format!("{sys}.json"));
    if let Ok(meta) = std::fs::metadata(&cache) {
        let fresh = meta.modified().ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age.as_secs() < 7 * 86400);
        if fresh {
            if let Some(v) = std::fs::read_to_string(&cache).ok().and_then(|t| serde_json::from_str(&t).ok()) {
                return Ok(v);
            }
        }
    }
    let root = forge::api("GET", &format!("repos/{ORG}/{sys}/git/trees/HEAD"), None)?;
    let sha = root["tree"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|e| e["path"] == "Named_Boxarts")
        .and_then(|e| e["sha"].as_str())
        .with_context(|| format!("{sys} has no Named_Boxarts"))?
        .to_string();
    let tree = forge::api("GET", &format!("repos/{ORG}/{sys}/git/trees/{sha}"), None)?;
    let list: Vec<String> = tree["tree"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| e["path"].as_str())
        .filter(|p| p.ends_with(".png"))
        .map(String::from)
        .collect();
    std::fs::create_dir_all(cache.parent().expect("has parent"))?;
    std::fs::write(&cache, serde_json::to_string(&list)?)?;
    Ok(list)
}

/// "Super Mario 64 (USA) (Rev 1).png" -> ("Super Mario 64", ["USA", "Rev 1"]).
fn split_title(file: &str) -> (String, Vec<String>) {
    let stem = file.trim_end_matches(".png");
    let core = stem.split(" (").next().unwrap_or(stem).trim().to_string();
    let tags = stem.match_indices('(').filter_map(|(i, _)| stem[i + 1..].split(')').next()).map(String::from).collect();
    (core, tags)
}

fn region_rank(tags: &[String]) -> u8 {
    let has = |r: &str| tags.iter().any(|t| t.split(", ").any(|x| x == r));
    if has("USA") {
        0
    } else if has("World") {
        1
    } else if has("Europe") {
        2
    } else if has("Japan") {
        3
    } else {
        4
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    pub name: String,
    pub url: String,
    pub score: f64,
}

/// Rank box art files for a game name: shared words both ways, then region.
pub fn rank(files: &[String], query: &str, sys: &str) -> Vec<Candidate> {
    let q: HashSet<String> = term_set(query);
    if q.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<(f64, u8, &String)> = files
        .iter()
        .filter_map(|f| {
            let (core, tags) = split_title(f);
            let d = term_set(&core);
            if d.is_empty() {
                return None;
            }
            let common = q.intersection(&d).count() as f64;
            // Penalize extra words so "Super Mario 64" beats "Super Mario 64 DS".
            let score = common / (q.len().max(d.len()) as f64);
            let bad = tags
                .iter()
                .any(|t| t.contains("Beta") || t.contains("Proto") || t.contains("Demo") || t.contains("Sample"));
            (score >= 0.5 && !bad).then_some((score, region_rank(&tags), f))
        })
        .collect();
    out.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.len().cmp(&b.2.len())));
    out.into_iter()
        .take(5)
        .map(|(score, _, f)| Candidate {
            name: f.trim_end_matches(".png").to_string(),
            url: format!(
                "https://raw.githubusercontent.com/{ORG}/{sys}/master/Named_Boxarts/{}",
                f.replace('%', "%25").replace(' ', "%20").replace('#', "%23").replace('&', "%26")
            ),
            score,
        })
        .collect()
}

pub fn search(platform: &str, name: &str) -> Result<Vec<Candidate>> {
    let Some(sys) = system(platform) else { bail!("no libretro-thumbnails collection for {platform}") };
    Ok(rank(&names(sys)?, name, sys))
}

/// The best match only if it's an exact title match (score 1.0).
pub fn best(platform: &str, name: &str) -> Option<Candidate> {
    search(platform, name).ok()?.into_iter().next().filter(|c| c.score >= 0.999)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranks_exact_title_and_region() {
        let files: Vec<String> = [
            "Super Mario 64 (Japan).png",
            "Super Mario 64 (USA).png",
            "Super Mario 64 DS (USA).png",
            "Super Mario 64 (USA) (Beta).png",
            "Mario Kart 64 (USA).png",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let r = rank(&files, "Super Mario 64", "Nintendo_-_Nintendo_64");
        assert_eq!(r[0].name, "Super Mario 64 (USA)");
        assert!(r[0].url.ends_with("Named_Boxarts/Super%20Mario%2064%20(USA).png"), "{}", r[0].url);
        assert!(r.iter().all(|c| !c.name.contains("Beta")));
        assert!(r[0].score > r.iter().find(|c| c.name.contains("DS")).unwrap().score);
        assert!(rank(&files, "Zelda", "x").is_empty());
    }
}
