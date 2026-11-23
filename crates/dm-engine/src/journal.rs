//! The party's journal: everyone and everything it has come across, built from the
//! world after each round as the party saw it (`party_view`), so it holds only
//! what the party has seen, and keeps it after it's gone from sight. Each entry has
//! its latest description and the rounds it was first and last seen.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::state::{GameState, Kind};

#[derive(Debug, Default, Clone, PartialEq, Serialize)]
pub struct Journal {
    /// Creatures and people, besides the party.
    pub people: Vec<Entry>,
    /// Places worth naming: altars, dens, doors, crystals.
    pub places: Vec<Entry>,
    /// Things found lying about, and what the party carries.
    pub things: Vec<Entry>,
    /// The areas the party has been, by name, in the order they came.
    pub areas: Vec<Area>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Entry {
    pub name: String,
    /// monster, npc, feature or item; "carried" for what the party carries.
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub look: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Rounds as the party counts them, from 1.
    pub first_round: u32,
    pub last_round: u32,
    /// Where it was last seen, if the area had a name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub area: Option<String>,
    /// For creatures: last seen fallen.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub fallen: bool,
    /// For what's carried: who has it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub held_by: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Area {
    pub name: String,
    pub first_round: u32,
}

/// The journal from the world after each round, in order: `(round, world)`, with
/// rounds counted from 0 as the game counts them. Each world is cut down to what the
/// party saw before it's read.
pub fn journal(worlds: &[(u32, GameState)]) -> Journal {
    // By key, kept in the order first seen.
    let mut entries: BTreeMap<String, (usize, Entry)> = BTreeMap::new();
    let mut areas: Vec<Area> = Vec::new();
    let mut seen = 0;
    for (round, world) in worlds {
        let shown = round + 1;
        let view = world.party_view();
        let area = (!view.area.trim().is_empty()).then(|| view.area.trim().to_string());
        if let Some(name) = &area
            && !areas.iter().any(|known| &known.name == name)
        {
            areas.push(Area { name: name.clone(), first_round: shown });
        }
        let mut note = |key: String, entry: Entry| {
            match entries.get_mut(&key) {
                Some((_, known)) => {
                    known.last_round = shown;
                    known.name = entry.name;
                    if entry.description.is_some() {
                        known.description = entry.description;
                    }
                    if entry.look.is_some() {
                        known.look = entry.look;
                    }
                    if entry.area.is_some() {
                        known.area = entry.area;
                    }
                    known.fallen = entry.fallen;
                    known.held_by = entry.held_by;
                }
                None => {
                    seen += 1;
                    entries.insert(key, (seen, entry));
                }
            }
        };
        for entity in &view.entities {
            if entity.kind == Kind::Player {
                for item in &entity.items {
                    let description = view.item_descriptions.get(&item.trim().to_lowercase()).cloned();
                    note(format!("carried:{}", item.trim().to_lowercase()), entry(item, "carried", None, description, shown, &area, false, Some(entity.name.clone())));
                }
                continue;
            }
            let kind = match entity.kind {
                Kind::Monster => "monster",
                Kind::Npc => "npc",
                Kind::Feature => "feature",
                Kind::Item => "item",
                Kind::Player => unreachable!(),
            };
            note(format!("{kind}:{}", entity.id), entry(&entity.name, kind, entity.look.clone(), entity.description.clone(), shown, &area, entity.hp == Some(0), None));
        }
    }
    let mut ordered: Vec<(usize, Entry)> = entries.into_values().collect();
    ordered.sort_by_key(|(order, _)| *order);
    let mut journal = Journal { areas, ..Journal::default() };
    for (_, entry) in ordered {
        match entry.kind.as_str() {
            "monster" | "npc" => journal.people.push(entry),
            "feature" => journal.places.push(entry),
            _ => journal.things.push(entry),
        }
    }
    journal
}

#[allow(clippy::too_many_arguments)]
fn entry(name: &str, kind: &str, look: Option<String>, description: Option<String>, round: u32, area: &Option<String>, fallen: bool, held_by: Option<String>) -> Entry {
    Entry { name: name.trim().to_string(), kind: kind.to_string(), look, description, first_round: round, last_round: round, area: area.clone(), fallen, held_by }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Change;

    fn changes(json: &str) -> Vec<Change> {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn keeps_what_the_party_saw_after_its_gone_and_never_what_it_didnt() {
        let mut world = GameState::new(&[("u1".to_string(), "Alice".to_string(), "alice".to_string())]);
        world
            .apply(&changes(
                r#"[{"op": "set_map", "name": "The Old Road", "rows": ["........", "........", "........", "........"]}, {"op": "move", "id": "alice", "x": 0, "y": 0},
                    {"op": "add", "id": "wolf", "kind": "monster", "name": "Wolf", "x": 2, "y": 1, "hp": 4, "look": "wolf", "description": "Grey and hungry."},
                    {"op": "give", "id": "alice", "item": "Torch", "description": "Pitch on a stick."}]"#,
            ))
            .unwrap();
        let first = world.clone();
        world
            .apply(&changes(
                r#"[{"op": "set_map", "name": "The Deep Wood", "rows": ["TTTTTTTTTT", "T........T", "T....#...T", "T....#...T"]}, {"op": "move", "id": "alice", "x": 1, "y": 1},
                    {"op": "remove", "id": "wolf"}, {"op": "add", "id": "witch", "kind": "npc", "name": "Witch", "x": 7, "y": 2}]"#,
            ))
            .unwrap();
        let journal = journal(&[(0, first), (1, world)]);
        let names: Vec<&str> = journal.people.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(names, ["Wolf"], "the witch behind the wall was never seen");
        assert_eq!((journal.people[0].first_round, journal.people[0].description.as_deref()), (1, Some("Grey and hungry.")));
        assert_eq!(journal.things[0].held_by.as_deref(), Some("Alice"));
        assert_eq!(journal.things[0].last_round, 2, "still carried");
        let areas: Vec<&str> = journal.areas.iter().map(|area| area.name.as_str()).collect();
        assert_eq!(areas, ["The Old Road", "The Deep Wood"]);
    }
}
