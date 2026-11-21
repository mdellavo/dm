//! The tools Claude plays a round with: real dice, checked changes to the world, and
//! the round's ending, which carries what the party is shown.

use std::fmt;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::state::{Change, GameState, TILES};

pub const ROLL_DICE: &str = "roll_dice";
pub const UPDATE_STATE: &str = "update_state";
pub const END_ROUND: &str = "end_round";

const MAX_DICE: u32 = 20;
const SIDES: [u32; 8] = [2, 4, 6, 8, 10, 12, 20, 100];
const MAX_MODIFIER: i32 = 100;
const MAX_ROLLS: usize = 30;
const MAX_NARRATION_CHARS: usize = 3_000;
const MAX_SUMMARY_CHARS: usize = 200;
/// Next moves the DM can suggest at the end of a round, offered to players as
/// commands they can pick and change.
const MAX_SUGGESTIONS: usize = 4;
const MAX_SUGGESTION_CHARS: usize = 80;
/// Missiles, spells and blows a round can draw on the map.
const MAX_EFFECTS: usize = 8;
/// Lines spoken aloud a round can show over the speakers' heads.
const MAX_SPEECH: usize = 6;
const MAX_LINE_CHARS: usize = 120;

/// One roll of the dice, kept so the party can see it: what it was for, each die's
/// face, and the total.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Roll {
    /// What it was for, like "Alice attacks the wolf". May be empty.
    pub reason: String,
    /// As Claude asked for it, like `1d20+3`.
    pub dice: String,
    pub sides: u32,
    /// Each die's face, in order. Empty for rolls kept before faces were.
    #[serde(default)]
    pub faces: Vec<u32>,
    #[serde(default)]
    pub modifier: i32,
    pub total: i64,
}

impl Roll {
    /// The faces and modifier, like "rolled 14, +3".
    pub fn detail(&self) -> String {
        let shown: Vec<String> = self.faces.iter().map(u32::to_string).collect();
        match self.modifier {
            0 => format!("rolled {}", shown.join(", ")),
            modifier => format!("rolled {}, {modifier:+}", shown.join(", ")),
        }
    }

    /// A roll from the one-line form rounds used to be kept in, like
    /// "Alice attacks: 1d20+3 → 17". Its faces weren't kept, so there are none.
    pub fn from_line(line: &str) -> Option<Self> {
        let (rest, total) = line.rsplit_once(" → ")?;
        let (reason, dice) = rest.rsplit_once(": ").unwrap_or(("", rest));
        let (_, sides, modifier) = parse_dice(dice).ok()?;
        Some(Self { reason: reason.to_string(), dice: dice.to_string(), sides, faces: Vec::new(), modifier, total: total.trim().parse().ok()? })
    }
}

/// The one-line form: "Alice attacks: 1d20+3 → 17".
impl fmt::Display for Roll {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.reason.is_empty() { write!(f, "{} → {}", self.dice, self.total) } else { write!(f, "{}: {} → {}", self.reason, self.dice, self.total) }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Ending {
    pub narration: String,
    pub summary: String,
    #[serde(default)]
    pub game_over: bool,
    /// A few things the party might do next, as short actions like "Search the altar".
    #[serde(default)]
    pub suggestions: Vec<String>,
    /// What flew across the map this round, for the map to draw: arrows, shots and
    /// spells, from one thing on it to another.
    #[serde(default)]
    pub effects: Vec<Effect>,
    /// What characters on the map say aloud this round, shown over their heads.
    #[serde(default)]
    pub speech: Vec<Speech>,
}

/// A line said aloud by someone on the map.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Speech {
    pub id: String,
    pub line: String,
}

/// Something that flew from one thing on the map to another: an arrow, a shot, a
/// spell. Only drawn; what it did is in the changes and the narration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Effect {
    pub from: String,
    pub to: String,
    pub kind: EffectKind,
    /// It missed, and lands beside its target.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub missed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EffectKind {
    /// A blow in melee: the attacker lunges and strikes.
    Melee,
    Arrow,
    Bullet,
    Laser,
    Fire,
    Frost,
    Lightning,
    Magic,
    Rock,
    Thrown,
}

impl EffectKind {
    pub const NAMES: &str = "melee, arrow, bullet, laser, fire, frost, lightning, magic, rock, or thrown";
}

/// The narration so far from `end_round`'s input while it's still being written:
/// the start of a JSON object, cut off anywhere. `None` until the narration's value
/// has begun. Escapes are decoded; one cut off partway is left for the next call.
pub fn narration_so_far(partial: &str) -> Option<String> {
    let mut chars = partial.chars().peekable();
    let skip_space = |chars: &mut std::iter::Peekable<std::str::Chars<'_>>| {
        while chars.next_if(|c| c.is_whitespace()).is_some() {}
    };
    skip_space(&mut chars);
    if chars.next()? != '{' {
        return None;
    }
    loop {
        skip_space(&mut chars);
        match chars.next()? {
            ',' => continue,
            '"' => {}
            _ => return None,
        }
        let (key, closed) = read_string(&mut chars);
        if !closed {
            return None;
        }
        skip_space(&mut chars);
        if chars.next()? != ':' {
            return None;
        }
        skip_space(&mut chars);
        if key == "narration" {
            return if chars.next()? == '"' { Some(read_string(&mut chars).0) } else { None };
        }
        skip_value(&mut chars)?;
    }
}

/// A JSON string's contents after its opening quote, and whether it was closed.
fn read_string(chars: &mut impl Iterator<Item = char>) -> (String, bool) {
    let mut text = String::new();
    while let Some(c) = chars.next() {
        match c {
            '"' => return (text, true),
            '\\' => {
                let Some(escaped) = chars.next() else { break };
                match escaped {
                    'n' => text.push('\n'),
                    't' => text.push('\t'),
                    'r' => text.push('\r'),
                    'b' | 'f' => {}
                    'u' => {
                        let hex: String = chars.take(4).collect();
                        if hex.len() < 4 {
                            break;
                        }
                        // A surrogate pair's halves arrive as two escapes; a lone half is dropped.
                        if let Some(c) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                            text.push(c);
                        }
                    }
                    other => text.push(other),
                }
            }
            c => text.push(c),
        }
    }
    (text, false)
}

/// Skips one JSON value that isn't the narration. `None` if it's cut off.
fn skip_value(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> Option<()> {
    let mut depth = 0usize;
    loop {
        match chars.peek()? {
            '"' => {
                chars.next();
                if !read_string(chars).1 {
                    return None;
                }
            }
            '{' | '[' => {
                chars.next();
                depth += 1;
            }
            '}' | ']' if depth > 0 => {
                chars.next();
                depth -= 1;
            }
            ',' | '}' | ']' if depth == 0 => return Some(()),
            _ => {
                chars.next();
            }
        }
        if depth == 0 && matches!(chars.peek(), Some(',' | '}')) {
            return Some(());
        }
    }
}

/// One round's tools, holding the world as Claude changes it.
pub struct RoundTools {
    pub state: Mutex<GameState>,
    pub rolls: Mutex<Vec<Roll>>,
    pub ending: Mutex<Option<Ending>>,
    /// Every call in order, with what it was given and what it said back, for the
    /// game log.
    pub calls: Mutex<Vec<Value>>,
}

impl RoundTools {
    pub fn new(state: GameState) -> Self {
        Self { state: Mutex::new(state), rolls: Mutex::new(Vec::new()), ending: Mutex::new(None), calls: Mutex::new(Vec::new()) }
    }

    /// Runs a tool, recording the call, and returns what to tell Claude: its result, or
    /// an error explaining what was refused.
    pub fn run(&self, name: &str, input: &Value) -> Result<String, String> {
        let result = self.run_tool(name, input);
        let (output, refused) = match &result {
            Ok(output) => (output.as_str(), false),
            Err(error) => (error.as_str(), true),
        };
        self.calls.lock().expect("calls mutex poisoned").push(json!({"tool": name, "input": input, "output": output, "refused": refused}));
        result
    }

    fn run_tool(&self, name: &str, input: &Value) -> Result<String, String> {
        match name {
            ROLL_DICE => {
                let dice = input["dice"].as_str().ok_or("dice is required, like 1d20+3")?;
                let reason = input["reason"].as_str().unwrap_or("").trim();
                let mut rolls = self.rolls.lock().expect("rolls mutex poisoned");
                if rolls.len() >= MAX_ROLLS {
                    return Err(format!("that's {MAX_ROLLS} rolls this round; resolve the rest without dice"));
                }
                let mut rolled = roll(dice, |sides| rand::random_range(1..=sides))?;
                rolled.reason = reason.to_string();
                let told = format!("{dice} = {} ({})", rolled.total, rolled.detail());
                rolls.push(rolled);
                Ok(told)
            }
            UPDATE_STATE => {
                let changes: Vec<Change> = serde_json::from_value(input["changes"].clone()).map_err(|error| format!("the changes couldn't be read: {error}"))?;
                let mut state = self.state.lock().expect("state mutex poisoned");
                let before = state.clone();
                state.apply(&changes)?;
                Ok(what_changed(&before, &state))
            }
            END_ROUND => {
                let ending: Ending = serde_json::from_value(input.clone()).map_err(|error| format!("the ending couldn't be read: {error}"))?;
                // Effects between things on the map, and not something at itself; lines
                // from things on it, short.
                let (effects, speech) = {
                    let state = self.state.lock().expect("state mutex poisoned");
                    let here = |id: &str| state.entities.iter().any(|entity| entity.id == id);
                    let effects = ending.effects.iter().filter(|effect| effect.from != effect.to && here(&effect.from) && here(&effect.to)).take(MAX_EFFECTS).cloned().collect();
                    let speech: Vec<Speech> = ending
                        .speech
                        .iter()
                        .filter(|said| here(&said.id) && !said.line.trim().is_empty())
                        .take(MAX_SPEECH)
                        .map(|said| Speech { id: said.id.clone(), line: truncate(said.line.split_whitespace().collect::<Vec<_>>().join(" ").as_str(), MAX_LINE_CHARS) })
                        .collect();
                    (effects, speech)
                };
                if ending.narration.trim().is_empty() || ending.summary.trim().is_empty() {
                    return Err("both narration and summary are needed".to_string());
                }
                let ending = Ending {
                    narration: truncate(ending.narration.trim(), MAX_NARRATION_CHARS),
                    summary: truncate(ending.summary.trim(), MAX_SUMMARY_CHARS),
                    game_over: ending.game_over,
                    suggestions: ending
                        .suggestions
                        .iter()
                        .map(|suggestion| suggestion.trim())
                        .filter(|suggestion| !suggestion.is_empty())
                        .take(MAX_SUGGESTIONS)
                        .map(|suggestion| truncate(suggestion, MAX_SUGGESTION_CHARS))
                        .collect(),
                    effects,
                    speech,
                };
                *self.ending.lock().expect("ending mutex poisoned") = Some(ending);
                Ok("The round is over and will be shown to the party. Stop here.".to_string())
            }
            _ => Err(format!("there's no tool called {name}")),
        }
    }
}

impl RoundTools {
    /// The tools' definitions for the Messages API.
    pub fn definitions(&self) -> Vec<Value> {
        let legend: Vec<String> = TILES.iter().map(|(tile, meaning)| format!("'{tile}' {meaning}")).collect();
        vec![
            json!({
                "name": ROLL_DICE,
                "description": "Roll real dice for anything uncertain: attacks, damage, sneaking, persuading, \
                    searching. Use the result as it comes; never make up a roll.",
                "input_schema": {
                    "type": "object",
                    "properties": {
                        "dice": {"type": "string", "description": "Like 1d20, 2d6+3, or 1d8-1. Up to 20 dice of 2, 4, 6, 8, 10, 12, 20, or 100 sides."},
                        "reason": {"type": "string", "description": "What it's for, shown to the players, like \"Alice attacks the wolf\"."}
                    },
                    "required": ["dice", "reason"]
                }
            }),
            json!({
                "name": UPDATE_STATE,
                "description": format!(
                    "Change the world so the map matches the story. Changes are made together, or not at all if \
                    one is wrong. Squares run from (0, 0) at the top left. Map characters: {}. Ops: \
                    set_map {{rows, name?}} replaces the map for a new area, up to {} wide and {} tall, every row the same length, \
                    and clears its props; name it (a short title, like \"The Drowned Crypt\"), which the party sees as they arrive; \
                    set_tile {{x, y, tile}}; set_initiative {{order: [ids]}} as a fight starts, everyone in it, quickest first \
                    (roll for it), and set_initiative {{order: []}} when it's over; add {{id, kind: monster|npc|item|feature, name, x, y, hp?, max_hp?, look?, description?}}, where a \
                    feature is a place worth naming, like an altar, a den, or a glowing crystal; \
                    set_look {{id, look}}, for anything including players, like one who says they're a wizard; \
                    move {{id, x, y}}; set_hp {{id, hp}}, where 0 means fallen; remove {{id}}, not for players; \
                    give {{id, item, description?}}; take {{id, item}}; describe {{id, description}} for anything on the map, \
                    players included, or describe {{item, description}} for something carried; \
                    set_stat {{id, stat, value}}, for counts like gold, rations, or renown, up to 8 each, with a null value \
                    removing one; set_quest {{quest}}; set_notes {{notes}} replaces your private notebook, up to {} \
                    characters, which only you see; set_weather {{weather}}, one of clear, rain, storm, snow, or fog, \
                    drawn over open ground outdoors; reveal {{x, y, radius}} shows the party a circle of the map they \
                    haven't seen, and reveal {{}} all of it, for a map, a scout's report, or a flare. Scenery: place {{look, x, y}} \
                    puts a prop on a square: a look drawn there with no name or story, like barrels, tables, or stalls, \
                    for set dressing that nobody needs to pick up or fight; stamp {{set, x, y}} puts a whole set piece \
                    of props around a square, one of: {}; clear_props {{x, y}} clears a square's props, and \
                    clear_props {{}} all of them. At most {} props. Character sheets: set_sheet {{id, class?, level?, xp?, ac?, max_hp?, \
                    abilities?: {{str?, dex?, con?, int?, wis?, cha?}}}}, any of them, with class like \"Elf ranger\", level 1 to 20, \
                    and scores 1 to 30; add_condition {{id, condition}} and remove_condition {{id, condition}}, like poisoned, \
                    prone, or hidden, up to 6; add_talent {{id, talent, description?}} and remove_talent {{id, talent}} for \
                    skills, spells, and gifts, up to 12; equip {{id, item}} and unequip {{id, item}} for carried items in hand or \
                    worn. A look draws it as a picture, \
                    and must be one of: {}. Give every person and creature a look, the closest even if it's rough (an alien for \
                    a strange creature, a civilian or villager for a stranger, a soldier for a trooper); without one they're \
                    drawn as a bare letter. Places and things take the closest look too, and go without only when nothing is \
                    near.",
                    legend.join(", "),
                    crate::state::MAX_WIDTH,
                    crate::state::MAX_HEIGHT,
                    crate::state::MAX_NOTES_CHARS,
                    crate::sets::SETS.iter().map(|set| format!("{} ({})", set.name, set.about)).collect::<Vec<_>>().join(", "),
                    crate::state::MAX_PROPS,
                    crate::looks::names().join(", ")
                ),
                "input_schema": {
                    "type": "object",
                    "properties": {
                        "changes": {"type": "array", "items": {"type": "object", "properties": {"op": {"type": "string"}}, "required": ["op"]}}
                    },
                    "required": ["changes"]
                }
            }),
            json!({
                "name": END_ROUND,
                "description": "End the round with what to post. Call it once, last.",
                "input_schema": {
                    "type": "object",
                    "properties": {
                        "narration": {"type": "string", "description": "What happens, told to the party beside the map."},
                        "summary": {"type": "string", "description": "One short line on what happened, in the third person, shown in the game list and kept as the story so far."},
                        "game_over": {"type": "boolean", "description": "True only when the story has ended."},
                        "suggestions": {
                            "type": "array",
                            "items": {"type": "string"},
                            "description": "Two to four things the party might do next, each a short action in the imperative, like \"Search the altar\" or \"Ask Mira about the key\". Players can pick one and change it, or write their own."
                        },
                        "effects": {
                            "type": "array",
                            "items": {
                                "type": "object",
                                "properties": {
                                    "from": {"type": "string", "description": "The id of who or what shot, threw or cast it."},
                                    "to": {"type": "string", "description": "The id of who or what it was aimed at."},
                                    "kind": {"type": "string", "enum": ["melee", "arrow", "bullet", "laser", "fire", "frost", "lightning", "magic", "rock", "thrown"]},
                                    "missed": {"type": "boolean", "description": "True if it missed."}
                                },
                                "required": ["from", "to", "kind"]
                            },
                            "description": format!("The round's attacks and spells, in the order they happened, drawn on the map: up to {MAX_EFFECTS}, each from one thing on the map to another, of kind {}. Melee for a blow struck in reach, the others for what flies.", EffectKind::NAMES)
                        },
                        "speech": {
                            "type": "array",
                            "items": {
                                "type": "object",
                                "properties": {
                                    "id": {"type": "string", "description": "The id of who says it: anyone on the map but the party."},
                                    "line": {"type": "string", "description": "What they say, in their own words, short."}
                                },
                                "required": ["id", "line"]
                            },
                            "description": format!("Up to {MAX_SPEECH} lines that people and creatures on the map say aloud this round, shown over their heads: a taunt, a plea, a warning, a shopkeeper's greeting. At most {MAX_LINE_CHARS} characters each.")
                        }
                    },
                    "required": ["narration", "summary"]
                }
            }),
        ]
    }
}

/// Rolls dice like `2d6+3`, with `die` giving each die's result, so tests can fix it.
fn roll(dice: &str, mut die: impl FnMut(u32) -> u32) -> Result<Roll, String> {
    let (count, sides, modifier) = parse_dice(dice)?;
    let faces: Vec<u32> = (0..count).map(|_| die(sides)).collect();
    let total = faces.iter().map(|&face| i64::from(face)).sum::<i64>() + i64::from(modifier);
    Ok(Roll { reason: String::new(), dice: dice.trim().to_string(), sides, faces, modifier, total })
}

/// How many dice, of how many sides, and the modifier: `2d6+3` is (2, 6, 3).
fn parse_dice(dice: &str) -> Result<(u32, u32, i32), String> {
    let spec = dice.trim().to_ascii_lowercase().replace(' ', "");
    let bad = || format!("{dice} isn't dice like 1d20 or 2d6+3");
    let (count, rest) = spec.split_once('d').ok_or_else(bad)?;
    let count: u32 = if count.is_empty() { 1 } else { count.parse().map_err(|_| bad())? };
    let (sides, modifier) = match rest.find(['+', '-']) {
        Some(at) => (&rest[..at], rest[at..].parse::<i32>().map_err(|_| bad())?),
        None => (rest, 0),
    };
    let sides: u32 = sides.parse().map_err(|_| bad())?;
    if !(1..=MAX_DICE).contains(&count) || !SIDES.contains(&sides) || modifier.abs() > MAX_MODIFIER {
        return Err(format!("{dice}: use 1 to {MAX_DICE} dice of 2, 4, 6, 8, 10, 12, 20, or 100 sides, and a modifier up to ±{MAX_MODIFIER}"));
    }
    Ok((count, sides, modifier))
}

fn truncate(text: &str, chars: usize) -> String {
    if text.chars().count() <= chars {
        return text.to_string();
    }
    let kept: String = text.chars().take(chars - 1).collect();
    format!("{}…", kept.trim_end())
}


/// What `update_state` says back: that it's done, and what changed, in short. Not
/// the whole world, which Claude was given already and which would be paid for
/// again in every request after.
pub fn what_changed(before: &GameState, after: &GameState) -> String {
    let mut lines = vec!["Done.".to_string()];
    if before.rows != after.rows {
        lines.push(if before.width != after.width || before.height != after.height {
            format!("The map is now {}x{}{}.", after.width, after.height, if after.area.is_empty() { String::new() } else { format!(", {}", after.area) })
        } else {
            "The map has changed.".to_string()
        });
    }
    let was: std::collections::HashMap<&str, &crate::state::Entity> = before.entities.iter().map(|entity| (entity.id.as_str(), entity)).collect();
    let mut changed = Vec::new();
    for entity in &after.entities {
        if was.get(entity.id.as_str()).is_none_or(|old| serde_json::to_value(old).ok() != serde_json::to_value(entity).ok()) {
            changed.push(serde_json::to_string(entity).unwrap_or_default());
        }
    }
    if !changed.is_empty() {
        lines.push(format!("Now:\n{}", changed.join("\n")));
    }
    let gone: Vec<&str> = before.entities.iter().filter(|entity| !after.entities.iter().any(|now| now.id == entity.id)).map(|entity| entity.id.as_str()).collect();
    if !gone.is_empty() {
        lines.push(format!("Gone: {}.", gone.join(", ")));
    }
    if before.props.len() != after.props.len() {
        lines.push(format!("Props on the map: {}.", after.props.len()));
    }
    lines.join("\n")
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rolls_dice() {
        let rolled = roll("1d20+3", |_| 14).unwrap();
        assert_eq!((rolled.total, rolled.sides, rolled.faces.as_slice(), rolled.modifier), (17, 20, &[14][..], 3));
        assert_eq!(rolled.detail(), "rolled 14, +3");
        let rolled = roll("2d6", |_| 4).unwrap();
        assert_eq!((rolled.total, rolled.faces.as_slice(), rolled.detail().as_str()), (8, &[4, 4][..], "rolled 4, 4"));
        assert_eq!(roll("d8-1", |_| 1).unwrap().detail(), "rolled 1, -1");
        assert_eq!(roll("d8-1", |_| 1).unwrap().total, 0);
        assert_eq!(roll(" 1D20 ", |_| 20).unwrap().total, 20);
        for bad in ["", "20", "1d7", "0d6", "21d6", "1d6+500", "xd6", "1d20+a"] {
            assert!(roll(bad, |_| 1).is_err(), "{bad}");
        }
        for _ in 0..200 {
            let rolled = roll("1d20", |sides| rand::random_range(1..=sides)).unwrap();
            assert!((1..=20).contains(&rolled.total));
        }
    }

    #[test]
    fn reads_rolls_kept_as_lines() {
        let old = Roll::from_line("Alice attacks: the wolf: 1d20+3 → 17").unwrap();
        assert_eq!((old.reason.as_str(), old.dice.as_str(), old.sides, old.modifier, old.total), ("Alice attacks: the wolf", "1d20+3", 20, 3, 17));
        assert!(old.faces.is_empty());
        assert_eq!(old.to_string(), "Alice attacks: the wolf: 1d20+3 → 17");
        let bare = Roll::from_line("2d6 → 9").unwrap();
        assert_eq!((bare.reason.as_str(), bare.sides, bare.total), ("", 6, 9));
        assert_eq!(Roll::from_line("nonsense"), None);
    }

    #[test]
    fn reads_the_narration_while_it_is_written() {
        let whole = json!({"summary": "s, with {braces} and \"quotes\"", "suggestions": ["a", "b"], "narration": "The **wolf** howls.\n\nIt's \"near\" — très près."}).to_string();
        let mut seen = Vec::new();
        for end in 0..=whole.len() {
            if whole.is_char_boundary(end) {
                seen.push(narration_so_far(&whole[..end]));
            }
        }
        assert_eq!(seen.last().unwrap().as_deref(), Some("The **wolf** howls.\n\nIt's \"near\" — très près."));
        let texts: Vec<String> = seen.into_iter().flatten().collect();
        assert!(texts.first().unwrap().is_empty(), "it starts empty, once the value has begun");
        assert!(texts.windows(2).all(|pair| pair[1].starts_with(pair[0].as_str())), "it only ever grows");
        assert_eq!(narration_so_far(r#"{"narration": "caf\u00e"#).as_deref(), Some("caf"), "a cut-off escape waits");
        assert_eq!(narration_so_far(r#"{"summary": "the narr"#), None);
        assert_eq!(narration_so_far(""), None);
    }

    #[test]
    fn keeps_a_few_short_suggestions() {
        let tools = RoundTools::new(GameState::new(&[]));
        let long = "x".repeat(200);
        let suggestions = json!(["  Search the altar ", "", "Ask Mira about the key", long, "Run", "Hide"]);
        tools.run_tool(END_ROUND, &json!({"narration": "n", "summary": "s", "suggestions": suggestions})).unwrap();
        let kept = tools.ending.lock().unwrap().clone().unwrap().suggestions;
        assert_eq!(kept.len(), MAX_SUGGESTIONS);
        assert_eq!(kept[..2], ["Search the altar", "Ask Mira about the key"]);
        assert!(kept[2].chars().count() <= MAX_SUGGESTION_CHARS);
    }

    #[test]
    fn keeps_effects_between_things_on_the_map() {
        let tools = RoundTools::new(GameState::new(&[("u1".to_string(), "Alice".to_string(), "alice".to_string())]));
        tools.run_tool(UPDATE_STATE, &json!({"changes": [{"op": "add", "id": "wolf", "kind": "monster", "name": "Wolf", "x": 3, "y": 3, "hp": 5}]})).unwrap();
        let effects = json!([
            {"from": "alice", "to": "wolf", "kind": "arrow"},
            {"from": "wolf", "to": "alice", "kind": "rock", "missed": true},
            {"from": "alice", "to": "nobody", "kind": "fire"},
            {"from": "alice", "to": "alice", "kind": "magic"},
        ]);
        tools.run_tool(END_ROUND, &json!({"narration": "n", "summary": "s", "effects": effects})).unwrap();
        let kept = tools.ending.lock().unwrap().clone().unwrap().effects;
        assert_eq!(kept, [
            Effect { from: "alice".into(), to: "wolf".into(), kind: EffectKind::Arrow, missed: false },
            Effect { from: "wolf".into(), to: "alice".into(), kind: EffectKind::Rock, missed: true },
        ]);
        let many: Vec<Value> = (0..20).map(|_| json!({"from": "alice", "to": "wolf", "kind": "laser"})).collect();
        tools.run_tool(END_ROUND, &json!({"narration": "n", "summary": "s", "effects": many})).unwrap();
        assert_eq!(tools.ending.lock().unwrap().clone().unwrap().effects.len(), MAX_EFFECTS);
        assert!(tools.run_tool(END_ROUND, &json!({"narration": "n", "summary": "s", "effects": [{"from": "alice", "to": "wolf", "kind": "custard"}]})).is_err(), "an unknown kind");
    }

    #[test]
    fn keeps_a_few_short_lines_from_things_on_the_map() {
        let tools = RoundTools::new(GameState::new(&[("u1".to_string(), "Alice".to_string(), "alice".to_string())]));
        tools.run_tool(UPDATE_STATE, &json!({"changes": [{"op": "add", "id": "mira", "kind": "npc", "name": "Mira", "x": 3, "y": 3}]})).unwrap();
        let long = "word ".repeat(60);
        let speech = json!([{"id": "mira", "line": "  Welcome,\n traveller! "}, {"id": "ghost", "line": "Boo"}, {"id": "mira", "line": "  "}, {"id": "mira", "line": long}]);
        tools.run_tool(END_ROUND, &json!({"narration": "n", "summary": "s", "speech": speech, "effects": [{"from": "mira", "to": "alice", "kind": "melee"}]})).unwrap();
        let ending = tools.ending.lock().unwrap().clone().unwrap();
        assert_eq!(ending.speech[0], Speech { id: "mira".into(), line: "Welcome, traveller!".into() });
        assert_eq!(ending.speech.len(), 2, "nobody who isn't there, and no empty lines");
        assert!(ending.speech[1].line.chars().count() <= MAX_LINE_CHARS);
        assert_eq!(ending.effects[0].kind, EffectKind::Melee);
    }

    #[test]
    fn plays_a_round_through_its_tools() {
        let tools = RoundTools::new(GameState::new(&[("u1".to_string(), "Alice".to_string(), "alice".to_string())]));
        let rolled = tools.run_tool(ROLL_DICE, &json!({"dice": "1d20", "reason": "Alice attacks"})).unwrap();
        assert!(rolled.starts_with("1d20 = "), "{rolled}");
        let kept = tools.rolls.lock().unwrap()[0].clone();
        assert_eq!((kept.reason.as_str(), kept.sides, kept.faces.len()), ("Alice attacks", 20, 1));
        assert!(kept.to_string().starts_with("Alice attacks: 1d20 → "), "{kept}");

        let moved = tools.run_tool(UPDATE_STATE, &json!({"changes": [{"op": "move", "id": "alice", "x": 0, "y": 0}]})).unwrap();
        assert!(moved.contains("\"x\":0"), "{moved}");
        let refused = tools.run_tool(UPDATE_STATE, &json!({"changes": [{"op": "fly", "id": "alice"}]})).unwrap_err();
        assert!(refused.contains("couldn't be read"), "{refused}");

        assert!(tools.run_tool(END_ROUND, &json!({"narration": " ", "summary": "x"})).is_err());
        tools.run_tool(END_ROUND, &json!({"narration": "The wolves flee.", "summary": "the wolves ran away"})).unwrap();
        assert_eq!(
            *tools.ending.lock().unwrap(),
            Some(Ending { narration: "The wolves flee.".to_string(), summary: "the wolves ran away".to_string(), game_over: false, suggestions: Vec::new(), effects: Vec::new(), speech: Vec::new() })
        );
        assert!(tools.run_tool("teleport", &json!({})).is_err());
    }
}
