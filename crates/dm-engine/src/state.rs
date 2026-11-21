//! A game's world: the map, who and what is on it, and the party's goal. Claude
//! changes it only through `Change`, and every change is checked, so the map that's
//! drawn always matches what the story says.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::sheet::{AbilityChanges, Sheet, SheetChanges};

pub const MIN_SIZE: usize = 4;
/// The widest map. Fog keeps each row's squares as the bits of a `u64`, which
/// reaches players as a JSON number: JavaScript holds those exactly only up to 2^53,
/// so a map is never wider than 53.
pub const MAX_WIDTH: usize = 50;
pub const MAX_HEIGHT: usize = 50;
const _: () = assert!(MAX_WIDTH <= 53, "fog rows must stay exact as JavaScript numbers");
const MAX_ENTITIES: usize = 30;
/// Scenery placed with `place` or `stamp`: drawn, but not tracked.
pub const MAX_PROPS: usize = 120;
const MAX_NAME_CHARS: usize = 40;
const MAX_ITEMS: usize = 20;
const MAX_QUEST_CHARS: usize = 200;
/// The longest name an area can have: a title, like "The Drowned Crypt".
pub const MAX_AREA_CHARS: usize = 60;
/// The most in a fight's turn order.
pub const MAX_INITIATIVE: usize = 24;
/// The most the DM's private notes hold.
pub const MAX_NOTES_CHARS: usize = 2_000;
const MAX_STATS: usize = 8;
const MAX_STAT_NAME_CHARS: usize = 16;
const MAX_DESCRIPTION_CHARS: usize = 240;
const STAT_RANGE: std::ops::RangeInclusive<i32> = -999..=99_999;
const MAX_HP: i32 = 999;
pub const PLAYER_HP: i32 = 12;

/// The ground each map character stands for. Anything else is drawn as unknown.
pub const TILES: &[(char, &str)] = &[
    ('.', "grass"),
    (',', "dirt or path"),
    ('_', "stone floor"),
    ('#', "wall"),
    ('^', "rock or mountain"),
    ('T', "tree"),
    ('~', "water"),
    ('+', "door"),
    ('c', "cave mouth"),
    ('*', "glowing or magical spot"),
    ('s', "sand or beach"),
    ('S', "snow or ice"),
    ('m', "mud or swamp"),
    ('l', "lava"),
    ('f', "farmland or crops"),
    ('=', "paved road or cobbles"),
    ('w', "wooden floor or deck"),
    ('r', "rug or carpet"),
    ('b', "bridge"),
    ('W', "deep water"),
    ('h', "high ground: a hill, ledge, or raised platform"),
    (' ', "darkness or unexplored"),
];

/// Ground nobody stands on.
pub fn impassable(tile: char) -> bool {
    matches!(tile, '#' | '^' | '~' | 'W' | 'T' | 'l' | ' ')
}

/// Scenery on a square: a look, drawn there, with no name, hit points, or story.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Prop {
    pub look: String,
    pub x: usize,
    pub y: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Player,
    Monster,
    Npc,
    Item,
    /// A place or thing worth naming on the map, like an altar or a wolf den.
    Feature,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entity {
    pub id: String,
    pub kind: Kind,
    pub name: String,
    pub x: usize,
    pub y: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hp: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_hp: Option<i32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<String>,
    /// The user who plays this character.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub player: Option<String>,
    /// How it's drawn, from `looks::names()`. Without one it's a lettered token, or
    /// for a player, a look picked by the order they joined.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<String>,
    /// Whatever else the story keeps count of, like gold, XP, or armour, by name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub stats: BTreeMap<String, i32>,
    /// What it looks like, or what it is, in a sentence or two from the DM: shown when
    /// a player points at it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Class, level, abilities and the rest: every player's character has one, and
    /// anything else the DM gives one to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheet: Option<Sheet>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameState {
    pub width: usize,
    pub height: usize,
    /// One string per row, one character per square, from `TILES`.
    pub rows: Vec<String>,
    pub entities: Vec<Entity>,
    #[serde(default)]
    pub quest: String,
    /// What each carried item is, by its name in lower case: one description however
    /// many carry it. Kept only while someone carries it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub item_descriptions: BTreeMap<String, String>,
    /// Squares the party has seen on this map, a bit per square in each row's
    /// number. Empty in worlds saved before fog of war (see `fog`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub explored: Vec<u64>,
    /// Squares in the party's sight now, the same way.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub visible: Vec<u64>,
    /// The weather outdoors, from `WEATHERS`, or none for clear skies. The web app
    /// draws it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weather: Option<String>,
    /// Scenery: barrels, stalls, tables and the like, drawn but not tracked.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub props: Vec<Prop>,
    /// What the area on the map is called, from `set_map`: the party sees it as a
    /// title when they arrive. Empty when the DM gave none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub area: String,
    /// In a fight, who acts in what order, quickest first, by id: set by the DM as
    /// it starts and cleared when it's over. Empty out of a fight.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub initiative: Vec<String>,
    /// The DM's private notebook: the plan, the secrets, the clues placed and what's
    /// being set up. Claude gets it every round; players never do (`party_view`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
}

/// The weather `set_weather` takes. "clear" clears it.
pub const WEATHERS: &[&str] = &["clear", "rain", "storm", "snow", "fog"];

/// One change Claude asks for through `update_state`.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Change {
    /// A new area, replacing the whole map, and what it's called. Everything on it
    /// must be moved onto it.
    SetMap {
        rows: Vec<String>,
        #[serde(default)]
        name: Option<String>,
    },
    SetTile { x: usize, y: usize, tile: String },
    Add {
        id: String,
        kind: Kind,
        name: String,
        x: usize,
        y: usize,
        hp: Option<i32>,
        max_hp: Option<i32>,
        #[serde(default)]
        look: Option<String>,
        #[serde(default)]
        description: Option<String>,
    },
    /// How something is drawn, from `looks::names()`, like a player who says they're an elf.
    SetLook { id: String, look: String },
    /// A stat like gold or XP, or with no value, removes it.
    SetStat { id: String, stat: String, value: Option<i32> },
    Move { id: String, x: usize, y: usize },
    SetHp { id: String, hp: i32 },
    Remove { id: String },
    Give {
        id: String,
        item: String,
        #[serde(default)]
        description: Option<String>,
    },
    Take { id: String, item: String },
    SetQuest { quest: String },
    /// A fight's turn order, quickest first; empty when it's over.
    SetInitiative { order: Vec<String> },
    /// Replaces the DM's private notes (`GameState::notes`).
    SetNotes { notes: String },
    /// The weather outdoors: one of `WEATHERS`.
    SetWeather { weather: String },
    /// Shows the party the whole map, or a circle of it, as a map or a light would.
    Reveal {
        #[serde(default)]
        x: Option<usize>,
        #[serde(default)]
        y: Option<usize>,
        #[serde(default)]
        radius: Option<usize>,
    },
    /// Scenery: a look drawn on a square, with no name or story of its own.
    Place { look: String, x: usize, y: usize },
    /// Takes away the scenery on a square, or with no square, all of it.
    ClearProps {
        #[serde(default)]
        x: Option<usize>,
        #[serde(default)]
        y: Option<usize>,
    },
    /// A set piece from `sets::SETS`, like a camp or a market, centred on a square.
    Stamp { set: String, x: usize, y: usize },
    /// Describes something on the map (`id`), players' characters included, or an item
    /// someone carries (`item`).
    Describe {
        #[serde(default)]
        id: Option<String>,
        #[serde(default)]
        item: Option<String>,
        description: String,
    },
    /// The sheet's class, level, XP, armour class, ability scores, or maximum hp:
    /// any of them, the rest left as they are.
    SetSheet {
        id: String,
        #[serde(default)]
        class: Option<String>,
        #[serde(default)]
        level: Option<u32>,
        #[serde(default)]
        xp: Option<u32>,
        #[serde(default)]
        ac: Option<i32>,
        #[serde(default)]
        max_hp: Option<i32>,
        #[serde(default)]
        abilities: Option<AbilityChanges>,
    },
    AddCondition { id: String, condition: String },
    RemoveCondition { id: String, condition: String },
    /// A skill, spell or gift, or a new description of one already there.
    AddTalent {
        id: String,
        talent: String,
        #[serde(default)]
        description: Option<String>,
    },
    RemoveTalent { id: String, talent: String },
    /// Something carried, now in hand or worn.
    Equip { id: String, item: String },
    Unequip { id: String, item: String },
}

impl GameState {
    /// A blank field with the party standing in a row, for the opening round to
    /// replace with the real scene.
    pub fn new(players: &[(String, String, String)]) -> Self {
        let (width, height) = (16, 10);
        let entities = players
            .iter()
            .enumerate()
            .map(|(index, (user_id, name, entity_id))| Entity {
                id: entity_id.clone(),
                kind: Kind::Player,
                name: name.clone(),
                x: 2 + index * 2,
                y: height - 2,
                hp: Some(PLAYER_HP),
                max_hp: Some(PLAYER_HP),
                items: Vec::new(),
                player: Some(user_id.clone()),
                look: None,
                stats: BTreeMap::new(),
                description: None,
                sheet: Some(Sheet::default()),
            })
            .collect();
        let mut state = Self {
            width,
            height,
            rows: vec![".".repeat(width); height],
            entities,
            quest: String::new(),
            item_descriptions: BTreeMap::new(),
            explored: Vec::new(),
            visible: Vec::new(),
            weather: None,
            props: Vec::new(),
            area: String::new(),
            initiative: Vec::new(),
            notes: String::new(),
        };
        state.forget_map();
        state.look();
        state
    }

    /// Adds a player who joined after the game began, on open ground as close to the
    /// party as there is. Returns false if their character is already on the map.
    pub fn add_player(&mut self, user_id: &str, name: &str, entity_id: &str) -> bool {
        if self.entity(entity_id).is_some() {
            return false;
        }
        let party: Vec<(usize, usize)> = self.entities.iter().filter(|entity| entity.kind == Kind::Player).map(|entity| (entity.x, entity.y)).collect();
        let (x, y) = self.open_square_near(party.first().copied().unwrap_or((self.width / 2, self.height / 2)));
        self.entities.push(Entity {
            id: entity_id.to_string(),
            kind: Kind::Player,
            name: name.to_string(),
            x,
            y,
            hp: Some(PLAYER_HP),
            max_hp: Some(PLAYER_HP),
            items: Vec::new(),
            player: Some(user_id.to_string()),
            look: None,
            stats: BTreeMap::new(),
            description: None,
            sheet: Some(Sheet::default()),
        });
        self.look();
        true
    }

    /// The nearest square to `(x, y)` that can be stood on and has nobody on it, or
    /// `(x, y)` itself on a map with none.
    fn open_square_near(&self, (x, y): (usize, usize)) -> (usize, usize) {
        let open = |sx: usize, sy: usize| {
            !impassable(self.tile(sx, sy)) && !self.entities.iter().any(|entity| (entity.x, entity.y) == (sx, sy))
        };
        let mut squares: Vec<(usize, usize)> = (0..self.height).flat_map(|sy| (0..self.width).map(move |sx| (sx, sy))).collect();
        squares.sort_by_key(|&(sx, sy)| (sx.abs_diff(x).max(sy.abs_diff(y)), sx.abs_diff(x) + sy.abs_diff(y)));
        squares.into_iter().find(|&(sx, sy)| open(sx, sy)).unwrap_or((x.min(self.width - 1), y.min(self.height - 1)))
    }

    pub fn tile(&self, x: usize, y: usize) -> char {
        self.rows.get(y).and_then(|row| row.chars().nth(x)).unwrap_or(' ')
    }

    pub fn entity(&self, id: &str) -> Option<&Entity> {
        self.entities.iter().find(|entity| entity.id == id)
    }

    /// Applies every change, or none of them if any is invalid, saying which and why.
    pub fn apply(&mut self, changes: &[Change]) -> Result<(), String> {
        let mut next = self.clone();
        for (index, change) in changes.iter().enumerate() {
            next.apply_one(change).map_err(|error| format!("Change {} was refused, so none were made: {error}", index + 1))?;
        }
        next.check_positions()?;
        next.prune_item_descriptions();
        // Whoever is gone from the map is gone from the turn order.
        let here: std::collections::HashSet<String> = next.entities.iter().map(|entity| entity.id.clone()).collect();
        next.initiative.retain(|id| here.contains(id));
        next.prune_equipped();
        next.look();
        *self = next;
        Ok(())
    }

    fn apply_one(&mut self, change: &Change) -> Result<(), String> {
        match change {
            Change::SetMap { rows, name } => {
                let name = name.as_deref().map(str::trim).unwrap_or_default();
                if name.chars().count() > MAX_AREA_CHARS {
                    return Err(format!("an area's name is at most {MAX_AREA_CHARS} characters"));
                }
                let height = rows.len();
                let width = rows.first().map_or(0, |row| row.chars().count());
                if !(MIN_SIZE..=MAX_HEIGHT).contains(&height) || !(MIN_SIZE..=MAX_WIDTH).contains(&width) {
                    return Err(format!(
                        "the map is {width}x{height}, and must be {MIN_SIZE} to {MAX_WIDTH} wide and {MIN_SIZE} to {MAX_HEIGHT} tall"
                    ));
                }
                if let Some(row) = rows.iter().position(|row| row.chars().count() != width) {
                    return Err(format!("row {row} isn't {width} characters long like the first"));
                }
                (self.width, self.height, self.rows) = (width, height, rows.clone());
                self.area = name.to_string();
                self.props.clear();
                self.forget_map();
            }
            Change::SetTile { x, y, tile } => {
                let mut chars = tile.chars();
                let (Some(tile), None) = (chars.next(), chars.next()) else {
                    return Err("a tile is exactly one character".to_string());
                };
                self.in_bounds(*x, *y)?;
                let row: Vec<char> = self.rows[*y].chars().enumerate().map(|(column, old)| if column == *x { tile } else { old }).collect();
                self.rows[*y] = row.into_iter().collect();
            }
            Change::Add { id, kind, name, x, y, hp, max_hp, look, description } => {
                if *kind == Kind::Player {
                    return Err("players are only the party's own characters, which already exist".to_string());
                }
                if self.entity(id).is_some() {
                    return Err(format!("{id} already exists"));
                }
                if self.entities.len() >= MAX_ENTITIES {
                    return Err(format!("there can be at most {MAX_ENTITIES} things on the map"));
                }
                check_name(id)?;
                check_name(name)?;
                let hp = hp.map(check_hp).transpose()?;
                let max_hp = max_hp.or(hp).map(check_hp).transpose()?;
                if let Some(look) = look {
                    check_look(look)?;
                }
                let description = description.as_deref().map(check_description).transpose()?;
                self.in_bounds(*x, *y)?;
                self.entities.push(Entity {
                    id: id.clone(),
                    kind: kind.clone(),
                    name: name.clone(),
                    x: *x,
                    y: *y,
                    hp,
                    max_hp,
                    items: Vec::new(),
                    player: None,
                    look: look.clone(),
                    stats: BTreeMap::new(),
                    description,
                    sheet: None,
                });
            }
            Change::SetStat { id, stat, value } => {
                let stat = stat.trim();
                if stat.is_empty() || stat.chars().count() > MAX_STAT_NAME_CHARS {
                    return Err(format!("stat names are 1 to {MAX_STAT_NAME_CHARS} characters"));
                }
                if stat.eq_ignore_ascii_case("hp") || stat.eq_ignore_ascii_case("max_hp") {
                    return Err("hp has its own op, set_hp".to_string());
                }
                if crate::sheet::is_sheet_stat(stat) {
                    return Err(format!("{stat} goes on the character's sheet, with set_sheet"));
                }
                let entity = self.entity_mut(id)?;
                match value {
                    Some(value) if STAT_RANGE.contains(value) => {
                        if !entity.stats.contains_key(stat) && entity.stats.len() >= MAX_STATS {
                            return Err(format!("{id} can have at most {MAX_STATS} stats"));
                        }
                        entity.stats.insert(stat.to_string(), *value);
                    }
                    Some(_) => return Err(format!("stats run from {} to {}", STAT_RANGE.start(), STAT_RANGE.end())),
                    None => {
                        entity.stats.remove(stat);
                    }
                }
            }
            Change::Place { look, x, y } => {
                check_look(look)?;
                self.in_bounds(*x, *y)?;
                if self.props.len() >= MAX_PROPS {
                    return Err(format!("there can be at most {MAX_PROPS} props on the map; clear some first"));
                }
                self.props.push(Prop { look: look.clone(), x: *x, y: *y });
            }
            Change::ClearProps { x, y } => match (x, y) {
                (None, None) => self.props.clear(),
                (Some(x), Some(y)) => self.props.retain(|prop| (prop.x, prop.y) != (*x, *y)),
                _ => return Err("clear_props takes both x and y, or neither to clear them all".to_string()),
            },
            Change::Stamp { set, x, y } => {
                let Some(found) = crate::sets::find(set) else {
                    let names: Vec<&str> = crate::sets::SETS.iter().map(|set| set.name).collect();
                    return Err(format!("there's no set called {set}; there are {}", names.join(", ")));
                };
                self.in_bounds(*x, *y)?;
                // Pieces that would land off the map, or in a wall or the water, are left out.
                for (dx, dy, look) in found.props {
                    let (Some(px), Some(py)) = (x.checked_add_signed(*dx as isize), y.checked_add_signed(*dy as isize)) else { continue };
                    if px >= self.width || py >= self.height || impassable(self.tile(px, py)) {
                        continue;
                    }
                    if self.props.len() >= MAX_PROPS {
                        return Err(format!("there's no room for the {set}: at most {MAX_PROPS} props on the map; clear some first"));
                    }
                    self.props.push(Prop { look: look.to_string(), x: px, y: py });
                }
            }
            Change::SetLook { id, look } => {
                check_look(look)?;
                self.entity_mut(id)?.look = Some(look.clone());
            }
            Change::Move { id, x, y } => {
                self.in_bounds(*x, *y)?;
                let entity = self.entity_mut(id)?;
                (entity.x, entity.y) = (*x, *y);
            }
            Change::SetHp { id, hp } => {
                let entity = self.entity_mut(id)?;
                let hp = (*hp).clamp(0, entity.max_hp.unwrap_or(MAX_HP));
                entity.hp = Some(hp);
            }
            Change::Remove { id } => {
                if self.entity_mut(id)?.kind == Kind::Player {
                    return Err("a player's character can't be removed; set its hp to 0 if it falls".to_string());
                }
                self.entities.retain(|entity| entity.id != *id);
            }
            Change::Give { id, item, description } => {
                check_name(item)?;
                let description = description.as_deref().map(check_description).transpose()?;
                let entity = self.entity_mut(id)?;
                if entity.items.len() >= MAX_ITEMS {
                    return Err(format!("{id} can carry at most {MAX_ITEMS} things"));
                }
                entity.items.push(item.clone());
                if let Some(description) = description {
                    self.item_descriptions.insert(item.trim().to_lowercase(), description);
                }
            }
            Change::Take { id, item } => {
                let entity = self.entity_mut(id)?;
                let Some(position) = entity.items.iter().position(|held| held.eq_ignore_ascii_case(item)) else {
                    return Err(format!("{id} isn't carrying {item}"));
                };
                entity.items.remove(position);
            }
            Change::SetInitiative { order } => {
                if order.len() > MAX_INITIATIVE {
                    return Err(format!("the turn order is at most {MAX_INITIATIVE} long"));
                }
                for (index, id) in order.iter().enumerate() {
                    if self.entity(id).is_none() {
                        return Err(format!("there's nothing called {id} for the turn order"));
                    }
                    if order[..index].contains(id) {
                        return Err(format!("{id} is in the turn order twice"));
                    }
                }
                self.initiative = order.clone();
            }
            Change::SetQuest { quest } => {
                if quest.chars().count() > MAX_QUEST_CHARS {
                    return Err(format!("the quest is at most {MAX_QUEST_CHARS} characters"));
                }
                self.quest = quest.clone();
            }
            Change::SetNotes { notes } => {
                if notes.chars().count() > MAX_NOTES_CHARS {
                    return Err(format!("the notes are at most {MAX_NOTES_CHARS} characters; keep what still matters"));
                }
                self.notes = notes.trim().to_string();
            }
            Change::SetWeather { weather } => {
                let weather = weather.trim().to_lowercase();
                if !WEATHERS.contains(&weather.as_str()) {
                    return Err(format!("weather is one of {}", WEATHERS.join(", ")));
                }
                self.weather = (weather != "clear").then_some(weather);
            }
            Change::Describe { id, item, description } => {
                let description = check_description(description)?;
                match (id, item) {
                    (Some(id), None) => self.entity_mut(id)?.description = Some(description),
                    (None, Some(item)) => {
                        let key = item.trim().to_lowercase();
                        if !self.entities.iter().any(|entity| entity.items.iter().any(|held| held.trim().to_lowercase() == key)) {
                            return Err(format!("nobody is carrying {item}; describe items on the map by their id"));
                        }
                        self.item_descriptions.insert(key, description);
                    }
                    _ => return Err("describe takes an id (something on the map) or an item (something carried), not both".to_string()),
                }
            }
            Change::Reveal { x, y, radius } => match (x, y, radius) {
                (None, None, None) => self.reveal(None),
                (Some(x), Some(y), radius) => {
                    self.in_bounds(*x, *y)?;
                    self.reveal(Some((*x, *y, radius.unwrap_or(crate::fog::SIGHT as usize))));
                }
                _ => return Err("reveal takes x and y (and a radius), or nothing for the whole map".to_string()),
            },
            Change::SetSheet { id, class, level, xp, ac, max_hp, abilities } => {
                let changes = SheetChanges { class: class.clone(), level: *level, xp: *xp, ac: *ac, abilities: abilities.clone() };
                if changes.is_empty() && max_hp.is_none() {
                    return Err("set_sheet needs something to change: class, level, xp, ac, max_hp, or abilities".to_string());
                }
                let max_hp = max_hp.map(check_hp).transpose()?;
                if max_hp == Some(0) {
                    return Err("max_hp is at least 1".to_string());
                }
                let entity = self.entity_mut(id)?;
                entity.sheet.get_or_insert_with(Sheet::default).change(&changes)?;
                if let Some(max) = max_hp {
                    entity.max_hp = Some(max);
                    entity.hp = Some(entity.hp.map_or(max, |hp| hp.min(max)));
                }
                // Counts kept as stats before there was a sheet move onto it.
                entity.stats.retain(|stat, _| !crate::sheet::is_sheet_stat(stat));
            }
            Change::AddCondition { id, condition } => self.sheet_mut(id)?.add_condition(condition)?,
            Change::RemoveCondition { id, condition } => self.sheet_mut(id)?.remove_condition(condition)?,
            Change::AddTalent { id, talent, description } => {
                let description = description.as_deref().map(check_description).transpose()?;
                self.sheet_mut(id)?.add_talent(talent, description)?;
            }
            Change::RemoveTalent { id, talent } => self.sheet_mut(id)?.remove_talent(talent)?,
            Change::Equip { id, item } => {
                let entity = self.entity_mut(id)?;
                let Some(held) = entity.items.iter().find(|held| held.eq_ignore_ascii_case(item.trim())).cloned() else {
                    return Err(format!("{id} isn't carrying {item}; give it first"));
                };
                entity.sheet.get_or_insert_with(Sheet::default).equip(&held);
            }
            Change::Unequip { id, item } => self.sheet_mut(id)?.unequip(item)?,
        }
        Ok(())
    }

    /// The description of a carried item, if it has one.
    pub fn item_description(&self, item: &str) -> Option<&str> {
        self.item_descriptions.get(&item.trim().to_lowercase()).map(String::as_str)
    }

    /// Forgets that items were equipped once they're no longer carried.
    fn prune_equipped(&mut self) {
        for entity in &mut self.entities {
            if let Some(sheet) = &mut entity.sheet {
                sheet.keep_equipped(&entity.items);
            }
        }
    }

    /// Forgets the descriptions of items nobody carries any more.
    fn prune_item_descriptions(&mut self) {
        let held: std::collections::BTreeSet<String> = self.entities.iter().flat_map(|entity| entity.items.iter().map(|item| item.trim().to_lowercase())).collect();
        self.item_descriptions.retain(|item, _| held.contains(item));
    }

    fn in_bounds(&self, x: usize, y: usize) -> Result<(), String> {
        if x < self.width && y < self.height {
            Ok(())
        } else {
            Err(format!("({x}, {y}) is off the {}x{} map, whose squares run from (0, 0)", self.width, self.height))
        }
    }

    fn entity_mut(&mut self, id: &str) -> Result<&mut Entity, String> {
        self.entities.iter_mut().find(|entity| entity.id == id).ok_or_else(|| format!("nothing on the map is called {id}"))
    }

    /// Its sheet, given a blank one if it has none.
    fn sheet_mut(&mut self, id: &str) -> Result<&mut Sheet, String> {
        Ok(self.entity_mut(id)?.sheet.get_or_insert_with(Sheet::default))
    }

    /// After a new map, everything must still be on it.
    fn check_positions(&self) -> Result<(), String> {
        match self.entities.iter().find(|entity| entity.x >= self.width || entity.y >= self.height) {
            Some(entity) => Err(format!("{} is at ({}, {}), off the new map; move it in the same update", entity.id, entity.x, entity.y)),
            None => Ok(()),
        }
    }
}

fn check_name(name: &str) -> Result<(), String> {
    if name.trim().is_empty() || name.chars().count() > MAX_NAME_CHARS {
        Err(format!("names and items are 1 to {MAX_NAME_CHARS} characters"))
    } else {
        Ok(())
    }
}

/// A description: trimmed, on one line, and short enough to read at a glance.
fn check_description(description: &str) -> Result<String, String> {
    let description = description.split_whitespace().collect::<Vec<_>>().join(" ");
    if description.is_empty() || description.chars().count() > MAX_DESCRIPTION_CHARS {
        return Err(format!("a description is 1 to {MAX_DESCRIPTION_CHARS} characters: a sentence or two"));
    }
    Ok(description)
}

fn check_look(look: &str) -> Result<(), String> {
    if crate::looks::is_look(look) {
        Ok(())
    } else {
        Err(format!("there's no look called {look}; leave it out to draw a lettered token"))
    }
}

fn check_hp(hp: i32) -> Result<i32, String> {
    if (0..=MAX_HP).contains(&hp) { Ok(hp) } else { Err(format!("hp is 0 to {MAX_HP}")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> GameState {
        GameState::new(&[("u1".to_string(), "Alice".to_string(), "alice".to_string())])
    }

    fn changes(json: &str) -> Vec<Change> {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn starts_with_the_party_on_a_blank_field() {
        let state = state();
        assert_eq!((state.width, state.height, state.rows.len()), (16, 10, 10));
        let alice = state.entity("alice").unwrap();
        assert_eq!((alice.kind.clone(), alice.hp, alice.player.as_deref()), (Kind::Player, Some(PLAYER_HP), Some("u1")));
    }

    #[test]
    fn dresses_the_map_with_props_and_set_pieces() {
        let mut state = state();
        state.apply(&changes(r#"[{"op": "place", "look": "barrel", "x": 3, "y": 3}, {"op": "place", "look": "barrel", "x": 3, "y": 3}, {"op": "stamp", "set": "camp", "x": 8, "y": 5}]"#)).unwrap();
        let camp = crate::sets::find("camp").unwrap().props.len();
        assert_eq!(state.props.len(), 2 + camp);
        assert!(state.props.iter().any(|prop| (prop.look.as_str(), prop.x, prop.y) == ("campfire", 8, 5)));
        state.apply(&changes(r#"[{"op": "clear_props", "x": 3, "y": 3}]"#)).unwrap();
        assert_eq!(state.props.len(), camp, "both barrels on the square");

        // A set piece leaves out what would land off the map or in a wall.
        state.apply(&changes(r#####"[{"op": "set_map", "rows": ["####", "#__#", "#__#", "####"]}, {"op": "move", "id": "alice", "x": 1, "y": 1}, {"op": "stamp", "set": "storeroom", "x": 1, "y": 1}]"#####)).unwrap();
        assert!(state.props.iter().all(|prop| state.tile(prop.x, prop.y) == '_'), "{:?}", state.props);
        assert!(!state.props.is_empty());
        state.apply(&changes(r#"[{"op": "clear_props"}]"#)).unwrap();
        assert!(state.props.is_empty());

        for refused in [r#"[{"op": "place", "look": "spaceship-of-theseus", "x": 1, "y": 1}]"#, r#"[{"op": "place", "look": "barrel", "x": 9, "y": 1}]"#, r#"[{"op": "stamp", "set": "volcano", "x": 1, "y": 1}]"#, r#"[{"op": "clear_props", "x": 1}]"#] {
            assert!(state.apply(&changes(refused)).is_err(), "{refused}");
        }
        let many: Vec<String> = (0..=MAX_PROPS).map(|_| r#"{"op": "place", "look": "crate", "x": 1, "y": 2}"#.to_string()).collect();
        assert!(state.apply(&changes(&format!("[{}]", many.join(",")))).is_err(), "at most {MAX_PROPS}");

        // A new map clears them, and the party sees only those on ground it knows.
        state.apply(&changes(r#"[{"op": "place", "look": "crate", "x": 2, "y": 2}]"#)).unwrap();
        let wide = vec![".".repeat(MAX_WIDTH); MAX_HEIGHT];
        state.apply(&[Change::SetMap { rows: wide, name: None }, Change::Move { id: "alice".into(), x: 0, y: 0 }, Change::Place { look: "crate".into(), x: MAX_WIDTH - 1, y: MAX_HEIGHT - 1 }, Change::Place { look: "crate".into(), x: 1, y: 1 }]).unwrap();
        assert_eq!(state.props.len(), 2, "the old map's props are gone");
        let view = state.party_view();
        assert_eq!(view.props, [Prop { look: "crate".into(), x: 1, y: 1 }], "the far corner is out of sight");
        state.apply(&changes(r#"[{"op": "reveal"}]"#)).unwrap();
        assert!(state.explored_square(MAX_WIDTH - 1, MAX_HEIGHT - 1), "the widest map's last column");
    }

    #[test]
    fn a_fight_has_a_turn_order_that_forgets_the_gone() {
        let mut state = state();
        state.apply(&changes(r#"[{"op": "add", "id": "wolf", "kind": "monster", "name": "Wolf", "x": 3, "y": 3, "hp": 5}, {"op": "set_initiative", "order": ["wolf", "alice"]}]"#)).unwrap();
        assert_eq!(state.initiative, ["wolf", "alice"]);
        assert!(state.in_fight());
        assert!(state.apply(&changes(r#"[{"op": "set_initiative", "order": ["alice", "alice"]}]"#)).is_err(), "twice");
        assert!(state.apply(&changes(r#"[{"op": "set_initiative", "order": ["ghost"]}]"#)).is_err(), "nobody");
        state.apply(&changes(r#"[{"op": "remove", "id": "wolf"}]"#)).unwrap();
        assert_eq!(state.initiative, ["alice"], "the wolf is gone from it");
        state.apply(&changes(r#"[{"op": "set_initiative", "order": []}]"#)).unwrap();
        assert!(state.initiative.is_empty());
    }

    #[test]
    fn a_new_map_has_the_name_it_was_given() {
        let mut state = state();
        let rows = r#""rows": ["....", "....", "....", "...."]"#;
        state.apply(&changes(&format!(r#"[{{"op": "set_map", {rows}, "name": "  The Drowned Crypt "}}, {{"op": "move", "id": "alice", "x": 1, "y": 1}}]"#))).unwrap();
        assert_eq!(state.area, "The Drowned Crypt");
        assert_eq!(state.party_view().area, "The Drowned Crypt", "the party sees it");
        state.apply(&changes(&format!(r#"[{{"op": "set_map", {rows}}}]"#))).unwrap();
        assert!(state.area.is_empty(), "a map with no name has none");
        let long = "a".repeat(MAX_AREA_CHARS + 1);
        assert!(state.apply(&changes(&format!(r#"[{{"op": "set_map", {rows}, "name": "{long}"}}]"#))).is_err());
    }

    #[test]
    fn a_late_player_joins_beside_the_party() {
        let mut state = state();
        state.apply(&changes("[{\"op\": \"set_map\", \"rows\": [\"####\", \"#__#\", \"#__#\", \"####\"]}, {\"op\": \"move\", \"id\": \"alice\", \"x\": 1, \"y\": 1}]")).unwrap();
        assert!(state.add_player("u2", "Bob", "bob"));
        let bob = state.entity("bob").unwrap();
        assert_eq!((bob.x, bob.y, bob.hp, bob.player.as_deref()), (2, 1, Some(PLAYER_HP), Some("u2")));
        assert!(!state.add_player("u2", "Bob", "bob"), "only once");
        assert!(state.add_player("u3", "Cy", "cy"));
        assert_eq!((state.entity("cy").unwrap().x, state.entity("cy").unwrap().y), (1, 2));
    }

    #[test]
    fn describes_what_the_party_can_see() {
        let mut state = state();
        state
            .apply(&changes(
                r#"[
                {"op": "add", "id": "wolf-1", "kind": "monster", "name": "Wolf", "x": 4, "y": 1, "hp": 5, "description": "A grey wolf,  ribs showing,\n eyes on the torch."},
                {"op": "add", "id": "altar", "kind": "feature", "name": "Altar", "x": 2, "y": 2},
                {"op": "give", "id": "alice", "item": "Rusty Key", "description": "Cold iron, its teeth worn smooth."},
                {"op": "describe", "id": "alice", "description": "A wiry ranger in a moss-green cloak."},
                {"op": "describe", "id": "altar", "description": "Black stone, warm to the touch."}
            ]"#,
            ))
            .unwrap();
        assert_eq!(state.entity("wolf-1").unwrap().description.as_deref(), Some("A grey wolf, ribs showing, eyes on the torch."), "tidied onto one line");
        assert_eq!(state.entity("alice").unwrap().description.as_deref(), Some("A wiry ranger in a moss-green cloak."));
        assert_eq!(state.entity("altar").unwrap().description.as_deref(), Some("Black stone, warm to the touch."));
        assert_eq!(state.item_description("rusty key"), Some("Cold iron, its teeth worn smooth."), "found by name, whatever the case");
        state.apply(&changes(r#"[{"op": "describe", "item": "rusty KEY", "description": "Bent now."}]"#)).unwrap();
        assert_eq!(state.item_description("Rusty Key"), Some("Bent now."));

        for refused in [
            r#"[{"op": "describe", "item": "sword", "description": "Sharp."}]"#,
            r#"[{"op": "describe", "id": "ghost", "description": "Boo."}]"#,
            r#"[{"op": "describe", "id": "alice", "item": "Rusty Key", "description": "Both."}]"#,
            r#"[{"op": "describe", "id": "alice", "description": "   "}]"#,
        ] {
            assert!(state.clone().apply(&changes(refused)).is_err(), "{refused}");
        }
        let long = format!(r#"[{{"op": "describe", "id": "alice", "description": "{}"}}]"#, "word ".repeat(60));
        assert!(state.clone().apply(&changes(&long)).is_err(), "too long");

        // Once nobody carries it, its description goes too.
        state.apply(&changes(r#"[{"op": "take", "id": "alice", "item": "rusty key"}]"#)).unwrap();
        assert_eq!(state.item_description("Rusty Key"), None);
        assert!(state.item_descriptions.is_empty());
    }

    #[test]
    fn keeps_a_character_sheet() {
        let mut state = state();
        assert_eq!(state.entity("alice").unwrap().sheet, Some(Sheet::default()), "every player starts with one");
        state.apply(&changes(r#"[{"op": "set_stat", "id": "alice", "stat": "Gold", "value": 5}]"#)).unwrap();
        state.entities[0].stats.insert("XP".to_string(), 40);
        state
            .apply(&changes(
                r#"[
                {"op": "set_sheet", "id": "alice", "class": "  Elf   ranger ", "ac": 14, "xp": 40, "abilities": {"dex": 16, "wis": 13}},
                {"op": "give", "id": "alice", "item": "Short Bow"},
                {"op": "give", "id": "alice", "item": "Torch"},
                {"op": "equip", "id": "alice", "item": "short bow"},
                {"op": "add_talent", "id": "alice", "talent": "Hunter's Mark", "description": "Marks a quarry; your arrows find it."},
                {"op": "add_condition", "id": "alice", "condition": "Poisoned"},
                {"op": "add_condition", "id": "alice", "condition": "poisoned"}
            ]"#,
            ))
            .unwrap();
        let alice = state.entity("alice").unwrap();
        let sheet = alice.sheet.as_ref().unwrap();
        assert_eq!((sheet.class.as_deref(), sheet.level, sheet.xp, sheet.ac), (Some("Elf ranger"), 1, 40, Some(14)));
        let abilities = sheet.abilities.unwrap();
        assert_eq!((abilities.str, abilities.dex, abilities.wis), (10, 16, 13), "scores not given are ordinary");
        assert_eq!(sheet.equipped, ["Short Bow"], "by its name as carried");
        assert_eq!(sheet.conditions, ["poisoned"], "once");
        assert_eq!(sheet.talents[0].description.as_deref(), Some("Marks a quarry; your arrows find it."));
        assert_eq!(alice.stats.keys().collect::<Vec<_>>(), ["Gold"], "the old XP stat moved onto the sheet");

        // Levelling up raises the maximum, and a lower one brings hp down with it.
        state.apply(&changes(r#"[{"op": "set_sheet", "id": "alice", "level": 2, "max_hp": 20}, {"op": "set_hp", "id": "alice", "hp": 18}]"#)).unwrap();
        assert_eq!((state.entity("alice").unwrap().hp, state.entity("alice").unwrap().max_hp), (Some(18), Some(20)));
        state.apply(&changes(r#"[{"op": "set_sheet", "id": "alice", "max_hp": 15}]"#)).unwrap();
        assert_eq!(state.entity("alice").unwrap().hp, Some(15));

        // Dropping what's equipped unequips it.
        state
            .apply(&changes(r#"[{"op": "take", "id": "alice", "item": "Short Bow"}, {"op": "remove_condition", "id": "alice", "condition": "POISONED"}, {"op": "remove_talent", "id": "alice", "talent": "hunter's mark"}]"#))
            .unwrap();
        let sheet = state.entity("alice").unwrap().sheet.clone().unwrap();
        assert!(sheet.equipped.is_empty() && sheet.conditions.is_empty() && sheet.talents.is_empty(), "{sheet:?}");

        // Monsters get one when they need one.
        state.apply(&changes(r#"[{"op": "add", "id": "wolf", "kind": "monster", "name": "Wolf", "x": 1, "y": 1, "hp": 5}, {"op": "add_condition", "id": "wolf", "condition": "frightened"}]"#)).unwrap();
        assert_eq!(state.entity("wolf").unwrap().sheet.as_ref().unwrap().conditions, ["frightened"]);

        let original = state.clone();
        for (json, error) in [
            (r#"[{"op": "set_sheet", "id": "alice"}]"#, "needs something to change"),
            (r#"[{"op": "set_sheet", "id": "alice", "level": 21}]"#, "levels run from 1 to 20"),
            (r#"[{"op": "set_sheet", "id": "alice", "ac": 99}]"#, "ac runs from"),
            (r#"[{"op": "set_sheet", "id": "alice", "max_hp": 0}]"#, "at least 1"),
            (r#"[{"op": "set_sheet", "id": "alice", "abilities": {"str": 40}}]"#, "ability scores run from"),
            (r#"[{"op": "set_sheet", "id": "alice", "class": " "}]"#, "a class is"),
            (r#"[{"op": "set_stat", "id": "alice", "stat": "Level", "value": 3}]"#, "with set_sheet"),
            (r#"[{"op": "equip", "id": "alice", "item": "Sword"}]"#, "isn't carrying Sword"),
            (r#"[{"op": "unequip", "id": "alice", "item": "Torch"}]"#, "isn't equipped"),
            (r#"[{"op": "remove_condition", "id": "alice", "condition": "prone"}]"#, "no condition"),
            (r#"[{"op": "remove_talent", "id": "alice", "talent": "Flight"}]"#, "no talent"),
            (r#"[{"op": "add_condition", "id": "ghost", "condition": "prone"}]"#, "nothing on the map is called ghost"),
        ] {
            let mut state = original.clone();
            let refused = state.apply(&changes(json)).unwrap_err();
            assert!(refused.contains(error), "{json}: {refused}");
            assert_eq!(state, original, "{json}");
        }
        let mut full = original.clone();
        let many: Vec<String> = (0..7).map(|n| format!(r#"{{"op": "add_condition", "id": "alice", "condition": "c{n}"}}"#)).collect();
        assert!(full.apply(&changes(&format!("[{}]", many.join(",")))).unwrap_err().contains("at most 6 conditions"));
    }

    #[test]
    fn sets_and_clears_the_weather() {
        let mut state = state();
        state.apply(&changes(r#"[{"op": "set_weather", "weather": "Rain"}]"#)).unwrap();
        assert_eq!(state.weather.as_deref(), Some("rain"));
        assert!(state.apply(&changes(r#"[{"op": "set_weather", "weather": "hail"}]"#)).unwrap_err().contains("weather is one of"));
        state.apply(&changes(r#"[{"op": "set_weather", "weather": "clear"}]"#)).unwrap();
        assert_eq!(state.weather, None);
        assert!(!serde_json::to_string(&state).unwrap().contains("weather"), "clear skies aren't saved");
    }

    #[test]
    fn reads_a_world_saved_before_descriptions() {
        let old = r#"{"width": 4, "height": 4, "rows": ["....", "....", "....", "...."], "quest": "",
            "entities": [{"id": "alice", "kind": "player", "name": "Alice", "x": 0, "y": 0, "items": ["torch"]}]}"#;
        let state: GameState = serde_json::from_str(old).unwrap();
        assert_eq!(state.entity("alice").unwrap().description, None);
        assert_eq!(state.entity("alice").unwrap().sheet, None, "the DM fills one in");
        assert_eq!(state.item_description("torch"), None);
        // And nothing new is written for worlds without descriptions.
        let written = serde_json::to_string(&state).unwrap();
        assert!(!written.contains("description") && !written.contains("sheet"), "{written}");
    }

    #[test]
    fn applies_a_scene() {
        let mut state = state();
        state
            .apply(&changes(
                r#"[
                {"op": "set_map", "rows": ["TTTT..", "T....c", "......", "~~...."]},
                {"op": "move", "id": "alice", "x": 1, "y": 2},
                {"op": "add", "id": "wolf-1", "kind": "monster", "name": "Wolf", "x": 4, "y": 1, "hp": 5, "look": "wolf"},
                {"op": "set_look", "id": "alice", "look": "ranger"},
                {"op": "set_tile", "x": 0, "y": 3, "tile": "."},
                {"op": "give", "id": "alice", "item": "torch"},
                {"op": "set_quest", "quest": "Find the glow"}
            ]"#,
            ))
            .unwrap();
        assert_eq!((state.width, state.height), (6, 4));
        assert_eq!(state.tile(5, 1), 'c');
        assert_eq!(state.tile(0, 3), '.');
        assert_eq!(state.entity("wolf-1").unwrap().max_hp, Some(5));
        assert_eq!(state.entity("wolf-1").unwrap().look.as_deref(), Some("wolf"));
        assert_eq!(state.entity("alice").unwrap().look.as_deref(), Some("ranger"));

        state.apply(&changes(r#"[{"op": "set_stat", "id": "alice", "stat": "Gold", "value": 12}, {"op": "set_stat", "id": "alice", "stat": "Renown", "value": 40}]"#)).unwrap();
        state.apply(&changes(r#"[{"op": "set_stat", "id": "alice", "stat": "Renown", "value": null}]"#)).unwrap();
        assert_eq!(state.entity("alice").unwrap().stats.iter().collect::<Vec<_>>(), [(&"Gold".to_string(), &12)]);
        assert_eq!(state.entity("alice").unwrap().items, ["torch"]);

        state.apply(&changes(r#"[{"op": "set_hp", "id": "wolf-1", "hp": 99}, {"op": "take", "id": "alice", "item": "Torch"}]"#)).unwrap();
        assert_eq!(state.entity("wolf-1").unwrap().hp, Some(5), "hp stays within its maximum");
        assert!(state.entity("alice").unwrap().items.is_empty());
        state.apply(&changes(r#"[{"op": "remove", "id": "wolf-1"}]"#)).unwrap();
        assert!(state.entity("wolf-1").is_none());
    }

    #[test]
    fn refuses_bad_changes_and_keeps_the_state() {
        let original = state();
        for (json, error) in [
            (r#"[{"op": "move", "id": "alice", "x": 40, "y": 0}]"#, "off the 16x10 map"),
            (r#"[{"op": "move", "id": "bob", "x": 1, "y": 1}]"#, "nothing on the map is called bob"),
            (r#"[{"op": "set_map", "rows": ["....", "..."]}]"#, "must be 4 to 50 wide"),
            (r#"[{"op": "set_map", "rows": ["....", "...", "....", "...."]}]"#, "row 1 isn't 4 characters"),
            (r#"[{"op": "set_map", "rows": ["....", "....", "....", "...."]}]"#, "alice is at (2, 8), off the new map"),
            (r#"[{"op": "remove", "id": "alice"}]"#, "can't be removed"),
            (r#"[{"op": "add", "id": "p2", "kind": "player", "name": "Sneaky", "x": 1, "y": 1}]"#, "players are only"),
            (r#"[{"op": "add", "id": "alice", "kind": "npc", "name": "Twin", "x": 1, "y": 1}]"#, "alice already exists"),
            (r#"[{"op": "set_tile", "x": 1, "y": 1, "tile": "TT"}]"#, "exactly one character"),
            (r#"[{"op": "take", "id": "alice", "item": "sword"}]"#, "isn't carrying sword"),
            (r#"[{"op": "set_look", "id": "alice", "look": "hovercraft"}]"#, "no look called hovercraft"),
            (r#"[{"op": "set_stat", "id": "alice", "stat": "hp", "value": 99}]"#, "its own op, set_hp"),
            (r#"[{"op": "set_stat", "id": "alice", "stat": "gold", "value": 1000000}]"#, "stats run from"),
            (r#"[{"op": "set_stat", "id": "alice", "stat": "", "value": 1}]"#, "stat names are"),
            (r#"[{"op": "add", "id": "w", "kind": "monster", "name": "Wolf", "x": 1, "y": 1, "look": "wolfish"}]"#, "no look called wolfish"),
        ] {
            let mut state = original.clone();
            // A good change first, to show nothing is kept when a later one fails.
            let mut batch = changes(r#"[{"op": "set_quest", "quest": "changed"}]"#);
            batch.extend(changes(json));
            let refused = state.apply(&batch).unwrap_err();
            assert!(refused.contains(error), "{json}: {refused}");
            assert_eq!(state, original, "{json}");
        }
    }
}
