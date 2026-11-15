//! How the game looks in a terminal: a coloured text map with a key, the party, and
//! each round's story. Colour is left out when output isn't a terminal or
//! `NO_COLOR` is set.

use std::io::IsTerminal;
use std::sync::OnceLock;

use dm_claude::usage::UsageSnapshot;
use dm_engine::game::{Game, Player};
use dm_engine::state::{Entity, GameState, Kind, TILES};
use dm_engine::tools::{Ending, Roll};

const RESET: &str = "\x1b[0m";
const BOLD: &str = "\x1b[1m";
const DIM: &str = "\x1b[2m";
const RED: &str = "\x1b[31m";
const GREEN: &str = "\x1b[32m";
const YELLOW: &str = "\x1b[33m";
const BLUE: &str = "\x1b[34m";
const MAGENTA: &str = "\x1b[35m";
const CYAN: &str = "\x1b[36m";
const GREY: &str = "\x1b[90m";
const BROWN: &str = "\x1b[38;5;137m";

fn colour() -> bool {
    static COLOUR: OnceLock<bool> = OnceLock::new();
    *COLOUR.get_or_init(|| std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none())
}

fn paint(style: &str, text: &str) -> String {
    if colour() { format!("{style}{text}{RESET}") } else { text.to_string() }
}

pub fn muted(text: &str) -> String {
    paint(DIM, text)
}

pub fn title(game: &Game, players: &[Player]) -> String {
    let names: Vec<&str> = players.iter().map(|player| player.name.as_str()).collect();
    format!("{}\n{}\n{}", paint(BOLD, &game.name), game.premise, muted(&format!("Party: {}", names.join(", "))))
}

/// A round's story: its heading, the narration with names in bold, the goal, and
/// the dice.
pub fn round(round: u32, ending: &Ending, rolls: &[Roll], goal: &str) -> String {
    let mut out = format!("\n{}\n\n{}\n", paint(BOLD, &format!("── Round {round} ──")), bold_names(ending.narration.trim()));
    if !goal.trim().is_empty() && !ending.game_over {
        out.push_str(&format!("\n{} {}\n", paint(BOLD, "Goal:"), goal.trim()));
    }
    if !rolls.is_empty() {
        out.push_str(&format!("\n{}\n", paint(BOLD, "Rolls")));
        for roll in rolls {
            out.push_str(&format!("  🎲 {roll} {}\n", muted(&format!("({})", roll.detail()))));
        }
    }
    out
}

/// Turns the narration's `**bold**` into terminal bold, or drops the stars.
fn bold_names(text: &str) -> String {
    text.split("**").enumerate().map(|(index, part)| if index % 2 == 1 { paint(BOLD, part) } else { part.to_string() }).collect()
}

pub fn world(state: &GameState, players: &[Player]) -> String {
    format!("{}\n{}", map(state, players), party(state, players))
}

/// What marks each entity on the map: players by number, everything else by letter.
fn markers(state: &GameState) -> Vec<(char, &Entity)> {
    // Letters that are also map tiles, like `c` for a cave mouth, would be misread.
    let mut others = ('a'..='z').chain('A'..='Z').filter(|letter| !TILES.iter().any(|(tile, _)| tile == letter));
    let mut player = 0;
    state
        .entities
        .iter()
        .map(|entity| {
            let marker = if entity.kind == Kind::Player {
                player += 1;
                char::from_digit(player, 10).unwrap_or('@')
            } else {
                others.next().unwrap_or('?')
            };
            (marker, entity)
        })
        .collect()
}

fn entity_style(entity: &Entity) -> &'static str {
    if entity.hp == Some(0) {
        return GREY;
    }
    match entity.kind {
        Kind::Player => CYAN,
        Kind::Monster => RED,
        Kind::Npc => MAGENTA,
        Kind::Item => YELLOW,
        Kind::Feature => BLUE,
    }
}

fn tile_style(tile: char) -> &'static str {
    match tile {
        '.' | 'T' | 'h' | 'f' => GREEN,
        ',' | '+' | 'm' | 'w' | 'b' => BROWN,
        '~' | 'W' => BLUE,
        '*' | 'r' => MAGENTA,
        's' => YELLOW,
        'l' => RED,
        'S' => CYAN,
        _ => GREY,
    }
}

/// The map, two characters to a square so it isn't squashed, with a key.
pub fn map(state: &GameState, _players: &[Player]) -> String {
    let markers = markers(state);
    let mut out = String::new();
    for y in 0..state.height {
        for x in 0..state.width {
            // A living thing shows over an item or a fallen character on the same square.
            let here = markers
                .iter()
                .filter(|(_, entity)| entity.x == x && entity.y == y)
                .max_by_key(|(_, entity)| (entity.hp != Some(0), matches!(entity.kind, Kind::Player | Kind::Monster | Kind::Npc)));
            match here {
                Some((marker, entity)) => out.push_str(&paint(&format!("{BOLD}{}", entity_style(entity)), &format!("{marker} "))),
                None => {
                    let tile = state.tile(x, y);
                    out.push_str(&paint(tile_style(tile), &format!("{tile} ")));
                }
            }
        }
        out.push('\n');
    }

    let mut used: Vec<char> = state.rows.iter().flat_map(|row| row.chars()).collect();
    used.sort_unstable();
    used.dedup();
    let ground: Vec<String> = TILES
        .iter()
        .filter(|(tile, _)| used.contains(tile) && *tile != ' ')
        .map(|(tile, meaning)| format!("{} {meaning}", paint(tile_style(*tile), &tile.to_string())))
        .collect();
    for (marker, entity) in &markers {
        let mut line = format!("{} {}", paint(&format!("{BOLD}{}", entity_style(entity)), &marker.to_string()), entity.name);
        if let Some(look) = &entity.look {
            line.push_str(&muted(&format!(" ({look})")));
        }
        if let Some(hp) = entity.hp {
            line.push_str(&format!(" {}", hp_text(hp, entity.max_hp)));
        }
        out.push_str(&format!("  {line}\n"));
    }
    if !ground.is_empty() {
        out.push_str(&format!("  {}\n", ground.join("  ")));
    }
    out
}

fn hp_text(hp: i32, max_hp: Option<i32>) -> String {
    match (hp, max_hp) {
        (0, _) => paint(GREY, "fallen"),
        (hp, Some(max)) => format!("{hp}/{max} hp"),
        (hp, None) => format!("{hp} hp"),
    }
}

/// Each player's health, stats, and what they carry.
pub fn party(state: &GameState, players: &[Player]) -> String {
    let mut out = String::new();
    for player in players {
        let Some(entity) = state.entity(&player.entity_id) else { continue };
        let mut line = format!("{} {}", paint(&format!("{BOLD}{CYAN}"), &player.name), hp_bar(entity));
        if let Some(sheet) = &entity.sheet {
            let class = sheet.class.as_deref().map(|class| format!("{class}, ")).unwrap_or_default();
            line.push_str(&muted(&format!("  {class}level {}", sheet.level)));
            if let Some(ac) = sheet.ac {
                line.push_str(&format!("  AC {ac}"));
            }
            if !sheet.conditions.is_empty() {
                line.push_str(&paint(YELLOW, &format!("  {}", sheet.conditions.join(", "))));
            }
        }
        for (stat, value) in &entity.stats {
            line.push_str(&format!("  {stat} {value}"));
        }
        if !entity.items.is_empty() {
            line.push_str(&muted(&format!("  carrying {}", entity.items.join(", "))));
        }
        out.push_str(&line);
        out.push('\n');
    }
    out
}

fn hp_bar(entity: &Entity) -> String {
    let (hp, max) = (entity.hp.unwrap_or(0), entity.max_hp.unwrap_or(1).max(1));
    let filled = ((hp.max(0) * 10 + max - 1) / max).clamp(0, 10) as usize;
    let style = match hp * 3 {
        _ if hp == 0 => GREY,
        third if third <= max => RED,
        third if third <= max * 2 => YELLOW,
        _ => GREEN,
    };
    format!("{}{} {}", paint(style, &"█".repeat(filled)), paint(GREY, &"░".repeat(10 - filled)), hp_text(hp, entity.max_hp))
}

pub fn cost(usage: &UsageSnapshot) -> String {
    let overall = &usage.overall;
    format!(
        "Spent about ${:.3} over {} requests ({} tokens in, {} cached, {} out).",
        overall.estimated_cost_usd,
        overall.request_count,
        overall.input_tokens,
        overall.cache_read_tokens,
        overall.output_tokens
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use dm_engine::game::players;
    use dm_engine::state::Change;

    #[test]
    fn draws_the_map_with_a_key() {
        let party = players(&[("u1".to_string(), "Alice".to_string())]);
        let mut state = Game::new("x".to_string(), "y".to_string(), &party).state;
        let changes: Vec<Change> = serde_json::from_str(
            r#"[{"op": "set_map", "rows": ["TT..", "~~..", "....", "...."]},
                {"op": "move", "id": "alice", "x": 2, "y": 0},
                {"op": "add", "id": "wolf", "kind": "monster", "name": "Wolf", "x": 3, "y": 1, "hp": 5, "look": "wolf"},
                {"op": "add", "id": "coin", "kind": "item", "name": "Coin", "x": 3, "y": 1}]"#,
        )
        .unwrap();
        state.apply(&changes).unwrap();
        // Tests don't run in a terminal, so there's no colour.
        let drawn = map(&state, &party);
        assert!(drawn.starts_with("T T 1 . \n~ ~ . a \n. . . . \n"), "{drawn}");
        assert!(drawn.contains("  1 Alice 12/12 hp\n  a Wolf (wolf) 5/5 hp\n  d Coin\n"), "{drawn}");
        assert!(drawn.contains(". grass  T tree  ~ water"), "{drawn}");
        let line = party_line(&state, &party);
        assert!(line.contains("Alice ██████████ 12/12 hp"), "{line}");
    }

    fn party_line(state: &GameState, party: &[Player]) -> String {
        super::party(state, party)
    }

    #[test]
    fn shows_names_in_bold_without_stars() {
        assert_eq!(bold_names("You find **the wolf den**."), "You find the wolf den.");
    }
}
