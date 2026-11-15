//! What things can look like, by name. Claude picks a look from `names()`, and each
//! tileset says how to draw it, so the game never depends on a sprite sheet.
//!
//! The list lives in `assets/looks.json`, which the web app reads too, so the two
//! can't disagree about what a look is called.

use std::collections::HashMap;
use std::sync::OnceLock;

use serde::Deserialize;

#[derive(Deserialize)]
struct Looks {
    looks: Vec<String>,
    player_looks: Vec<String>,
    item_words: HashMap<String, String>,
}

fn looks() -> &'static Looks {
    static LOOKS: OnceLock<Looks> = OnceLock::new();
    LOOKS.get_or_init(|| serde_json::from_str(include_str!("../../../assets/looks.json")).expect("assets/looks.json is valid"))
}

/// Every look, grouped as monsters, people, items, then places.
pub fn names() -> &'static [String] {
    &looks().looks
}

/// What players look like until the story says otherwise, in the order they joined.
pub fn player_looks() -> &'static [String] {
    &looks().player_looks
}

pub fn is_look(name: &str) -> bool {
    names().iter().any(|look| look == name)
}

/// The look for an inventory item, from a word in its name, like `sword` for "rusty
/// sword". The last such word wins, since English puts the noun last.
pub fn item_look(item: &str) -> Option<&'static str> {
    let lower = item.to_lowercase();
    lower.split(|c: char| !c.is_alphanumeric()).rev().find_map(|word| looks().item_words.get(word).map(String::as_str))
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use serde_json::Value;

    use super::*;
    use crate::state::TILES;

    #[test]
    fn every_look_is_named_once_and_items_point_at_real_looks() {
        let unique: HashSet<&String> = names().iter().collect();
        assert_eq!(unique.len(), names().len());
        assert!(player_looks().iter().all(|look| is_look(look)));
        assert!(looks().item_words.values().all(|look| is_look(look)));
    }

    #[test]
    fn pictures_items_by_their_last_known_word() {
        assert_eq!(item_look("Rusty Sword"), Some("sword"));
        assert_eq!(item_look("a bag of gold coins"), Some("coin"));
        assert_eq!(item_look("sword-breaker shield"), Some("shield"));
        assert_eq!(item_look("old map"), None);
        assert_eq!(item_look("Swordfish"), None, "whole words only");
    }

    /// Every tileset the web app ships draws every look and every kind of ground,
    /// with tiles that are on their sheets.
    #[test]
    fn every_tileset_draws_everything() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../web/public/tilesets");
        let mut found = 0;
        for entry in std::fs::read_dir(dir).expect("web/public/tilesets exists") {
            let path = entry.unwrap().path().join("manifest.json");
            let Ok(text) = std::fs::read_to_string(&path) else { continue };
            found += 1;
            let manifest: Value = serde_json::from_str(&text).unwrap_or_else(|err| panic!("{}: {err}", path.display()));
            let name = path.display();
            let sheets = manifest["sheets"].as_object().unwrap_or_else(|| panic!("{name} has no sheets"));
            let check_tile = |what: &str, tile: &Value| {
                let sheet = tile["sheet"].as_str().unwrap_or_else(|| panic!("{name}: {what} has no sheet"));
                let info = &sheets.get(sheet).unwrap_or_else(|| panic!("{name}: {what} is on a sheet called {sheet}, which there isn't"));
                let count = info["columns"].as_u64().unwrap() * info["rows"].as_u64().unwrap();
                for key in ["index", "top"] {
                    if let Some(index) = tile[key].as_u64() {
                        assert!(index < count, "{name}: {what}'s {key} is off its sheet");
                    }
                }
            };
            for look in names() {
                let tile = &manifest["looks"][look];
                assert!(tile.is_object(), "{name} has no look called {look}");
                check_tile(look, tile);
            }
            for (char, _) in TILES {
                let ground = &manifest["ground"][char.to_string()];
                assert!(ground.is_object(), "{name} doesn't draw {char:?}");
                for layer in ["tiles", "over", "block", "half"] {
                    for tile in ground[layer].as_array().into_iter().flatten() {
                        check_tile(&format!("ground {char:?}"), tile);
                    }
                }
                // A base is another kind of ground drawn underneath, like grass under a tree.
                if let Some(base) = ground["base"].as_str() {
                    assert!(manifest["ground"][base]["tiles"].is_array(), "{name}: ground {char:?} stands on {base:?}, which has no tiles");
                }
                let drawn = ground["tiles"].is_array() || ground["effect"].is_string() || ground["base"].is_string() || ground["block"].is_array();
                assert!(drawn, "{name}: ground {char:?} draws nothing");
            }
        }
        assert!(found > 0, "no tilesets in {dir}");
    }

    /// Every model kit a tileset names (for the 3D map) has the files it names, and
    /// draws only looks and ground there are, with models it has.
    #[test]
    fn every_model_kit_is_whole() {
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../web/public/tilesets"));
        let mut found = 0;
        for entry in std::fs::read_dir(dir).unwrap() {
            let folder = entry.unwrap().path();
            let Ok(text) = std::fs::read_to_string(folder.join("manifest.json")) else { continue };
            let manifest: Value = serde_json::from_str(&text).unwrap();
            let Some(kit) = manifest["models"].as_str() else { continue };
            found += 1;
            let path = folder.join(kit);
            let name = path.display();
            let kit: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap_or_else(|err| panic!("{name}: {err}"))).unwrap();
            let models = kit["models"].as_object().unwrap_or_else(|| panic!("{name} has no models"));
            for (model, def) in models {
                let src = def["src"].as_str().unwrap_or_else(|| panic!("{name}: {model} has no src"));
                assert!(path.parent().unwrap().join(src).is_file(), "{name}: {model}'s {src} is missing");
                if let Some(rig) = def["rig"].as_str() {
                    assert!(kit["rigs"][rig].is_object(), "{name}: {model} has a rig called {rig}, which there isn't");
                }
            }
            let known = |what: &str, model: &str| assert!(models.contains_key(model), "{name}: {what} uses {model}, which there isn't");
            let looks = names();
            for (look, models) in kit["looks"].as_object().unwrap() {
                assert!(looks.contains(look), "{name} draws {look}, which isn't a look");
                // One model, or several to vary among.
                let list = models.as_array().cloned().unwrap_or_else(|| vec![models.clone()]);
                assert!(!list.is_empty(), "{name}: {look} has no models");
                for model in list {
                    known(look, model.as_str().unwrap());
                }
            }
            for (char, ground) in kit["ground"].as_object().unwrap() {
                assert!(TILES.iter().any(|(tile, _)| tile.to_string() == *char), "{name} builds {char:?}, which isn't ground");
                for part in ["floor", "wall", "block", "over", "scatter"] {
                    for pick in ground[part].as_array().into_iter().flatten() {
                        known(&format!("ground {char:?}"), pick["model"].as_str().unwrap());
                    }
                }
                for part in ["pillar", "door", "bridge"] {
                    if let Some(model) = ground[part].as_str() {
                        known(&format!("ground {char:?}"), model);
                    }
                }
            }
        }
        assert!(found > 0, "no tileset has a model kit");
    }
}
