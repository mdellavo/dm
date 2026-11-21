//! A game's records, and the prompt Claude is given each round from them.

use serde::{Deserialize, Serialize};

use crate::state::{GameState, Kind};

/// How many of the latest rounds Claude sees in full. Earlier ones are only their
/// summaries.
pub const RECENT_ROUNDS: usize = 5;

/// The most characters of an action Claude is given.
pub const MAX_ACTION_CHARS: usize = 500;

/// What the round prompt needs to know about a game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Game {
    pub name: String,
    pub premise: String,
    /// The story's tone, like "eerie" or "comedy", which the DM writes in.
    #[serde(default)]
    pub tone: String,
    /// What the DM knows of the story that the players don't: a library prompt's
    /// length, difficulty, cast, secrets and ending. Empty for a custom premise.
    #[serde(default)]
    pub guide: String,
    /// Rounds played so far. Round 0 is the opening, played before anyone acts.
    pub round: u32,
    pub state: GameState,
}

impl Game {
    /// A game that hasn't opened yet, with the party on a blank field.
    pub fn new(name: String, premise: String, players: &[Player]) -> Self {
        let party: Vec<(String, String, String)> =
            players.iter().map(|player| (player.user_id.clone(), player.name.clone(), player.entity_id.clone())).collect();
        Self { name, premise, tone: String::new(), guide: String::new(), round: 0, state: GameState::new(&party) }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Player {
    pub user_id: String,
    pub name: String,
    /// Their character's ID on the map.
    pub entity_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Action {
    pub user_id: String,
    pub text: String,
    pub sent_at_ms: i64,
}

impl Action {
    /// An action, cut to `MAX_ACTION_CHARS`.
    pub fn new(user_id: impl Into<String>, text: &str, sent_at_ms: i64) -> Self {
        Self { user_id: user_id.into(), text: text.trim().chars().take(MAX_ACTION_CHARS).collect(), sent_at_ms }
    }
}

/// A round that was played.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Round {
    /// Which round this was, from 0 for the opening.
    pub round: u32,
    pub actions: Vec<Action>,
    pub narration: String,
    pub summary: String,
}

/// Players' characters, each with a short map ID made from their name, in the order
/// given. `party` is each player's user ID and display name.
pub fn players(party: &[(String, String)]) -> Vec<Player> {
    let mut players: Vec<Player> = Vec::new();
    for (user_id, name) in party {
        let base = {
            let id: String = name.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).take(16).collect();
            if id.is_empty() { "player".to_string() } else { id }
        };
        let mut entity_id = base.clone();
        let mut n = 2;
        while players.iter().any(|player| player.entity_id == entity_id) {
            entity_id = format!("{base}{n}");
            n += 1;
        }
        players.push(Player { user_id: user_id.clone(), name: name.clone(), entity_id });
    }
    players
}

/// What Claude gets each round: the game, the party, the story so far, the world,
/// and this round's actions.
pub fn round_prompt(game: &Game, players: &[Player], rounds: &[Round], actions: &[Action]) -> String {
    let (stable, rest) = round_prompt_parts(game, players, rounds, actions);
    stable + &rest
}

/// The round prompt in two parts: what's the same every round (the game, its
/// premise, tone and guide), which is cached from one round to the next, and the
/// rest.
pub fn round_prompt_parts(game: &Game, players: &[Player], rounds: &[Round], actions: &[Action]) -> (String, String) {
    let name_of = |user_id: &str| players.iter().find(|player| player.user_id == user_id).map_or(user_id, |player| player.name.as_str()).to_string();
    let mut stable = format!("Game: {}\nPremise: {}\n", game.name, game.premise);
    if !game.tone.is_empty() {
        stable.push_str(&format!("Tone: {}\n", game.tone));
    }
    if !game.guide.trim().is_empty() {
        stable.push_str(&format!("\nFor you alone, never to be told to the players as it is:\n{}\n", game.guide.trim()));
    }
    let mut prompt = String::new();
    if game.state.notes.is_empty() {
        prompt.push_str("\nYour notes: none yet. Keep your plan in them with set_notes.\n");
    } else {
        prompt.push_str(&format!("\nYour notes, which only you see:\n{}\n", game.state.notes));
    }
    prompt.push_str("\nParty:\n");
    for player in players {
        prompt.push_str(&format!("- {}, whose character is \"{}\" on the map\n", player.name, player.entity_id));
    }

    let older = rounds.len().saturating_sub(RECENT_ROUNDS);
    if older > 0 {
        prompt.push_str("\nThe story so far:\n");
        for round in &rounds[..older] {
            prompt.push_str(&format!("- Round {}: {}\n", round.round + 1, round.summary));
        }
    }
    for round in &rounds[older..] {
        prompt.push_str(&format!("\nRound {}:\n", round.round + 1));
        for action in &round.actions {
            prompt.push_str(&format!("[{}] {}\n", name_of(&action.user_id), action.text));
        }
        prompt.push_str(&format!("You narrated: {}\n", round.narration));
    }

    prompt.push_str(&format!("\nThe world now:\n{}\n", world_json(&game.state)));
    prompt.push_str(&props_summary(&game.state));
    if game.round == 0 {
        prompt.push_str(
            "\nThis is the opening. Set the scene from the premise: draw the map with set_map, put the party and \
             everything in the area on it, set their first goal, write your plan with set_notes, and end on \
             something to act on.\n",
        );
    } else {
        prompt.push_str(&in_sight(&game.state));
        prompt.push_str(&lookless(&game.state));
        prompt.push_str(&format!("\nRound {}. What the party does:\n", game.round + 1));
        for action in actions {
            prompt.push_str(&format!("[{}] {}\n", name_of(&action.user_id), action.text));
        }
        let idle: Vec<String> = players
            .iter()
            .filter(|player| !actions.iter().any(|action| action.user_id == player.user_id))
            .map(|player| player.name.clone())
            .collect();
        if !idle.is_empty() {
            prompt.push_str(&format!("No action from: {}\n", idle.join(", ")));
        }
    }
    (stable, prompt)
}

/// The world as JSON, without the fog's bits, which mean nothing to Claude, or the
/// props, which are summed up after it (`props_summary`).
fn world_json(state: &GameState) -> String {
    let mut world = state.clone();
    world.explored.clear();
    world.visible.clear();
    world.props.clear();
    // Given on their own, above.
    world.notes.clear();
    serde_json::to_string(&world).unwrap_or_default()
}

/// The map's scenery in a line: how many of each look, so it costs little to know.
fn props_summary(state: &GameState) -> String {
    if state.props.is_empty() {
        return String::new();
    }
    let mut counts: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    for prop in &state.props {
        *counts.entry(prop.look.as_str()).or_default() += 1;
    }
    let each: Vec<String> = counts.iter().map(|(look, count)| if *count == 1 { (*look).to_string() } else { format!("{look} x{count}") }).collect();
    format!("Props on the map ({} of {}): {}.\n", state.props.len(), crate::state::MAX_PROPS, each.join(", "))
}

/// What the party can see now, besides themselves, so the narration keeps to it.
/// Nothing without fog, where they see everything.
fn in_sight(state: &GameState) -> String {
    if state.explored.is_empty() {
        return String::new();
    }
    let seen: Vec<&str> = state
        .entities
        .iter()
        .filter(|entity| entity.kind != Kind::Player && state.in_sight(entity.x, entity.y))
        .map(|entity| entity.id.as_str())
        .collect();
    if seen.is_empty() {
        "\nIn the party's sight: nothing but themselves.\n".to_string()
    } else {
        format!("\nIn the party's sight: {}. Everything else is out of sight.\n", seen.join(", "))
    }
}

/// People and creatures on the map with no look, which are drawn as bare letters,
/// so the DM gives them one with set_look. Players are drawn as stand-in heroes,
/// and places and things may go without.
fn lookless(state: &GameState) -> String {
    let missing: Vec<String> = state
        .entities
        .iter()
        .filter(|entity| matches!(entity.kind, Kind::Npc | Kind::Monster) && entity.look.as_deref().is_none_or(str::is_empty))
        .map(|entity| format!("{} ({})", entity.id, entity.name))
        .collect();
    if missing.is_empty() {
        return String::new();
    }
    format!("\nNo look yet, so they're drawn as bare letters: {}. Give each the closest look with set_look this round.\n", missing.join(", "))
}

/// A game's name from the premise's first words, without the opening "you found a",
/// plus a random suffix so names don't collide.
pub fn name_for(premise: &str) -> String {
    format!("{}-{}", slug(premise), suffix())
}

fn slug(premise: &str) -> String {
    const SKIP: &[&str] = &["you", "we", "they", "the", "party", "a", "an", "found", "find", "discover", "discovered", "are", "enter", "entered", "come", "across", "upon"];
    let words: Vec<String> = premise
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .skip_while(|word| SKIP.contains(&word.as_str()))
        .take(5)
        .collect();
    let mut slug = words.join("-");
    if slug.is_empty() {
        slug = "adventure".to_string();
    }
    slug.chars().take(40).collect::<String>().trim_end_matches('-').to_string()
}

fn suffix() -> String {
    const LETTERS: &[u8] = b"abcdefghijkmnpqrstuvwxyz23456789";
    (0..4).map(|_| LETTERS[rand::random_range(0..LETTERS.len())] as char).collect()
}

/// The first sentence of a text, for a summary when Claude didn't give one.
pub fn first_sentence(text: &str) -> String {
    let end = text.find(['.', '!', '?']).map_or(text.len(), |at| at + 1);
    text[..end].chars().take(150).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn party() -> Vec<Player> {
        players(&[("u1".to_string(), "Alice".to_string()), ("u2".to_string(), "Bob".to_string())])
    }

    fn game(round: u32) -> Game {
        Game { round, ..Game::new("cave-xxxx".to_string(), "a cave".to_string(), &party()) }
    }

    #[test]
    fn names_games_from_their_premise() {
        assert_eq!(slug("you found a cave in the woods"), "cave-in-the-woods");
        assert_eq!(slug("The party enters the Tomb of Horrors!"), "enters-the-tomb-of-horrors");
        assert_eq!(slug("a dragon's hoard, guarded by 3 kobolds"), "dragon-s-hoard-guarded-by");
        assert_eq!(slug("!!!"), "adventure");
        let name = name_for("you found a cave");
        let suffix = name.strip_prefix("cave-").unwrap();
        assert_eq!(suffix.len(), 4);
        assert!(suffix.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()), "{suffix}");
    }

    #[test]
    fn gives_each_player_a_map_id() {
        let party = [("u1", "Procyon"), ("u2", "Foo!"), ("u3", "procyon"), ("u4", "🦝"), ("u5", "")];
        let party: Vec<(String, String)> = party.iter().map(|(id, name)| (id.to_string(), name.to_string())).collect();
        let ids: Vec<String> = players(&party).into_iter().map(|player| player.entity_id).collect();
        assert_eq!(ids, ["procyon", "foo", "procyon2", "player", "player2"]);
    }

    #[test]
    fn starts_with_the_party_on_the_map() {
        let game = game(0);
        assert_eq!(game.state.entity("bob").unwrap().player.as_deref(), Some("u2"));
    }

    #[test]
    fn cuts_long_actions() {
        let action = Action::new("u1", &format!("  {}  ", "a".repeat(600)), 0);
        assert_eq!(action.text.len(), MAX_ACTION_CHARS);
    }

    #[test]
    fn opens_with_the_premise_and_the_world() {
        let prompt = round_prompt(&game(0), &party(), &[], &[]);
        assert!(prompt.starts_with("Game: cave-xxxx\nPremise: a cave\n\nYour notes: none yet."), "{prompt}");
        assert!(prompt.contains("\nParty:\n- Alice, whose character is \"alice\" on the map\n"), "{prompt}");
        assert!(prompt.contains("\"entities\""), "{prompt}");
        assert!(prompt.contains("This is the opening."), "{prompt}");
        assert!(!prompt.contains("\"explored\"") && !prompt.contains("\"visible\""), "no fog bits: {prompt}");
        assert!(!prompt.contains("In the party's sight"), "{prompt}");
    }

    #[test]
    fn gives_the_tone_the_guide_and_the_notes_but_keeps_them_from_the_party() {
        let mut game = Game { tone: "eerie".to_string(), guide: "The keeper is the ghost.".to_string(), ..game(1) };
        let changes: Vec<crate::state::Change> = serde_json::from_str(r#"[{"op": "set_notes", "notes": "The lamp is lit by the dead."}]"#).unwrap();
        game.state.apply(&changes).unwrap();
        let prompt = round_prompt(&game, &party(), &[], &[]);
        assert!(prompt.contains("Tone: eerie\n"), "{prompt}");
        assert!(prompt.contains("For you alone, never to be told to the players as it is:\nThe keeper is the ghost.\n"), "{prompt}");
        assert!(prompt.contains("Your notes, which only you see:\nThe lamp is lit by the dead.\n"), "{prompt}");
        assert_eq!(prompt.matches("lit by the dead").count(), 1, "the notes aren't in the world's JSON too: {prompt}");
        assert!(game.state.party_view().notes.is_empty(), "players never get the notes");
        let too_long: Vec<crate::state::Change> = serde_json::from_str(&format!(r#"[{{"op": "set_notes", "notes": "{}"}}]"#, "x".repeat(crate::state::MAX_NOTES_CHARS + 1))).unwrap();
        assert!(game.state.apply(&too_long).is_err());
    }

    #[test]
    fn asks_for_a_look_for_people_and_creatures_drawn_as_letters() {
        let mut game = game(1);
        let changes: Vec<crate::state::Change> = serde_json::from_str(
            r#"[{"op": "add", "id": "shrike", "kind": "monster", "name": "The Shrike", "x": 1, "y": 1},
                {"op": "add", "id": "vent", "kind": "feature", "name": "Coolant Vent", "x": 2, "y": 1},
                {"op": "add", "id": "rat", "kind": "monster", "name": "Rat", "x": 1, "y": 2, "look": "rat"}]"#,
        )
        .unwrap();
        game.state.apply(&changes).unwrap();
        let prompt = round_prompt(&game, &party(), &[], &[]);
        assert!(prompt.contains("No look yet, so they're drawn as bare letters: shrike (The Shrike)."), "{prompt}");
        assert!(!prompt.contains("vent (Coolant Vent)") && !prompt.contains("rat (Rat)"), "{prompt}");
        let set: Vec<crate::state::Change> = serde_json::from_str(r#"[{"op": "set_look", "id": "shrike", "look": "alien"}]"#).unwrap();
        game.state.apply(&set).unwrap();
        assert!(!round_prompt(&game, &party(), &[], &[]).contains("No look yet"));
    }

    #[test]
    fn says_what_the_party_can_see() {
        let mut game = game(1);
        let changes: Vec<crate::state::Change> = serde_json::from_str(
            r#"[{"op": "set_map", "rows": ["....#...", "....#...", "....#...", "....#..."]},
                {"op": "move", "id": "alice", "x": 0, "y": 0}, {"op": "move", "id": "bob", "x": 1, "y": 0},
                {"op": "add", "id": "rat", "kind": "monster", "name": "Rat", "x": 2, "y": 2},
                {"op": "add", "id": "ghoul", "kind": "monster", "name": "Ghoul", "x": 6, "y": 1}]"#,
        )
        .unwrap();
        game.state.apply(&changes).unwrap();
        let prompt = round_prompt(&game, &party(), &[], &[]);
        assert!(prompt.contains("\nIn the party's sight: rat. Everything else is out of sight.\n"), "{prompt}");
    }

    #[test]
    fn plays_on_from_the_story_so_far() {
        let action = |user: &str, text: &str| Action { user_id: user.to_string(), text: text.to_string(), sent_at_ms: 0 };
        let rounds: Vec<Round> = (0..7)
            .map(|round| Round { round, actions: vec![action("u1", &format!("act {round}"))], narration: format!("story {round}"), summary: format!("summary {round}") })
            .collect();
        let prompt = round_prompt(&game(7), &party(), &rounds, &[action("u1", "attack the closest wolf")]);
        // Older rounds are only their summaries, and the last five are in full.
        assert!(prompt.contains("The story so far:\n- Round 1: summary 0\n- Round 2: summary 1\n"), "{prompt}");
        assert!(!prompt.contains("story 1\n"), "{prompt}");
        assert!(prompt.contains("\nRound 3:\n[Alice] act 2\nYou narrated: story 2\n"), "{prompt}");
        assert!(prompt.contains("\nRound 8. What the party does:\n[Alice] attack the closest wolf\nNo action from: Bob\n"), "{prompt}");
    }

    #[test]
    fn first_sentence_stops_at_the_first_stop() {
        assert_eq!(first_sentence("The wolves flee. You win."), "The wolves flee.");
        assert_eq!(first_sentence("No stop"), "No stop");
    }
}
