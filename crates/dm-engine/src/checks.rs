//! Checks on a round the DM played: things that are allowed but are usually
//! mistakes, like a creature with no look (drawn as a bare letter), a new map
//! with no name, someone standing in a wall, or an arrow from someone who isn't
//! there. The server records them with each round's numbers, so the admin can
//! find prompt problems; `dm eval` reports them over test rounds.

use crate::state::{GameState, Kind, impassable};
use crate::tools::Ending;

/// The longest narration that still reads well beside the map.
const LONG_NARRATION: usize = 2500;

/// What looks wrong with a round that turned `before` into `after` and ended with
/// `ending`, in plain sentences. Empty when nothing does.
pub fn check_round(before: &GameState, after: &GameState, ending: &Ending, opening: bool) -> Vec<String> {
    let mut issues = Vec::new();
    for entity in &after.entities {
        let living = matches!(entity.kind, Kind::Monster | Kind::Npc);
        if living && entity.look.as_deref().is_none_or(str::is_empty) {
            issues.push(format!("{} ({}) has no look, so it's drawn as a letter", entity.id, entity.name));
        }
        if entity.kind != Kind::Feature && impassable(after.tile(entity.x, entity.y)) && after.tile(entity.x, entity.y) != ' ' {
            issues.push(format!("{} stands on '{}' at ({}, {}), which nobody can stand on", entity.id, after.tile(entity.x, entity.y), entity.x, entity.y));
        }
    }
    let new_map = before.rows != after.rows && (before.width != after.width || before.height != after.height || opening);
    if new_map && after.area.trim().is_empty() {
        issues.push("the new map has no name".to_string());
    }
    let known = |id: &str| after.entities.iter().any(|entity| entity.id == id) || before.entities.iter().any(|entity| entity.id == id);
    for effect in &ending.effects {
        for id in [&effect.from, &effect.to] {
            if !known(id) {
                issues.push(format!("an effect names {id}, who isn't on the map"));
            }
        }
    }
    for said in &ending.speech {
        if !known(&said.id) {
            issues.push(format!("{} speaks, but isn't on the map", said.id));
        }
    }
    if ending.narration.trim().is_empty() {
        issues.push("the narration is empty".to_string());
    } else if ending.narration.chars().count() > LONG_NARRATION {
        issues.push(format!("the narration is {} characters, more than {LONG_NARRATION}", ending.narration.chars().count()));
    }
    if ending.summary.trim().is_empty() {
        issues.push("there's no summary".to_string());
    }
    if after.notes.trim().is_empty() {
        issues.push("the DM's notes are empty".to_string());
    }
    if after.quest.trim().is_empty() && !ending.game_over {
        issues.push("there's no quest".to_string());
    }
    if !after.initiative.is_empty() && !after.in_fight() && !ending.game_over {
        issues.push("a turn order is set, but no enemy is in sight".to_string());
    }
    issues
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Change;

    fn ending(narration: &str) -> Ending {
        Ending { narration: narration.into(), summary: "s".into(), game_over: false, suggestions: vec![], effects: vec![], speech: vec![] }
    }

    fn state() -> GameState {
        let mut state = GameState::new(&[("u1".to_string(), "Alice".to_string(), "alice".to_string())]);
        state.apply(&[Change::SetQuest { quest: "Find the key".into() }, Change::SetNotes { notes: "plan".into() }]).unwrap();
        state
    }

    #[test]
    fn a_good_round_has_nothing_to_say() {
        let before = state();
        assert!(check_round(&before, &before.clone(), &ending("Alice looks around."), false).is_empty());
    }

    #[test]
    fn finds_the_usual_mistakes() {
        let before = state();
        let mut after = before.clone();
        let changes: Vec<Change> = serde_json::from_str(
            r######"[{"op": "set_map", "rows": ["#####", "#...#", "#...#", "#####"]}, {"op": "move", "id": "alice", "x": 1, "y": 1},
                {"op": "add", "id": "rat", "kind": "monster", "name": "Rat", "x": 2, "y": 2}]"######,
        )
        .unwrap();
        after.apply(&changes).unwrap();
        let mut ended = ending("");
        ended.speech = vec![crate::tools::Speech { id: "ghost".into(), line: "Boo".into() }];
        let issues = check_round(&before, &after, &ended, false).join("\n");
        for expected in ["rat (Rat) has no look", "the new map has no name", "ghost speaks", "the narration is empty"] {
            assert!(issues.contains(expected), "{expected} in {issues}");
        }
    }
}
