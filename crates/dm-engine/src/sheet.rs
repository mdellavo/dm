//! A character's sheet: who they are and what they can do, beside the health, items
//! and stats every entity has. The DM keeps it, through `Change`s like everything
//! else; players see it, and act on what's on it.

use serde::{Deserialize, Serialize};

pub const MAX_LEVEL: u32 = 20;
const MAX_XP: u32 = 999_999;
const AC_RANGE: std::ops::RangeInclusive<i32> = 0..=30;
const SCORE_RANGE: std::ops::RangeInclusive<i32> = 1..=30;
const MAX_CLASS_CHARS: usize = 40;
const MAX_CONDITIONS: usize = 6;
const MAX_CONDITION_CHARS: usize = 24;
const MAX_TALENTS: usize = 12;
const MAX_TALENT_CHARS: usize = 40;

/// The XP each level starts at, from level 1. Shared with the prompt and the web
/// app, which shows how far a character is from the next.
pub const LEVEL_XP: [u32; MAX_LEVEL as usize] = [
    0, 300, 900, 2_700, 6_500, 14_000, 23_000, 34_000, 48_000, 64_000, 85_000, 100_000, 120_000,
    140_000, 165_000, 195_000, 225_000, 265_000, 305_000, 355_000,
];

/// Stat names the sheet has a place for, so `set_stat` sends them to `set_sheet`.
const SHEET_STATS: &[&str] = &[
    "level",
    "lvl",
    "xp",
    "exp",
    "experience",
    "ac",
    "armor",
    "armour",
    "armor class",
    "armour class",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sheet {
    /// What they are, like "Elf ranger" or "Disgraced knight".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    #[serde(default = "first_level")]
    pub level: u32,
    #[serde(default)]
    pub xp: u32,
    /// Armour class: what an attack must roll to hit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ac: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub abilities: Option<Abilities>,
    /// What's affecting them for now, like "poisoned" or "hidden".
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conditions: Vec<String>,
    /// What they can do: skills, spells, gifts.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub talents: Vec<Talent>,
    /// Carried items in hand or worn, by name as carried.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub equipped: Vec<String>,
}

fn first_level() -> u32 {
    1
}

impl Default for Sheet {
    fn default() -> Self {
        Self {
            class: None,
            level: 1,
            xp: 0,
            ac: None,
            abilities: None,
            conditions: Vec::new(),
            talents: Vec::new(),
            equipped: Vec::new(),
        }
    }
}

/// The six ability scores, 1 to 30, where 10 is ordinary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Abilities {
    pub str: i32,
    pub dex: i32,
    pub con: i32,
    pub int: i32,
    pub wis: i32,
    pub cha: i32,
}

impl Default for Abilities {
    fn default() -> Self {
        Self {
            str: 10,
            dex: 10,
            con: 10,
            int: 10,
            wis: 10,
            cha: 10,
        }
    }
}

/// Ability scores to change, any of them.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AbilityChanges {
    pub str: Option<i32>,
    pub dex: Option<i32>,
    pub con: Option<i32>,
    pub int: Option<i32>,
    pub wis: Option<i32>,
    pub cha: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Talent {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// What `set_sheet` changes; anything left out stays as it was.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct SheetChanges {
    pub class: Option<String>,
    pub level: Option<u32>,
    pub xp: Option<u32>,
    pub ac: Option<i32>,
    pub abilities: Option<AbilityChanges>,
}

impl SheetChanges {
    pub fn is_empty(&self) -> bool {
        self.class.is_none()
            && self.level.is_none()
            && self.xp.is_none()
            && self.ac.is_none()
            && self.abilities.is_none()
    }
}

impl Sheet {
    /// Makes the changes, checking each.
    pub fn change(&mut self, changes: &SheetChanges) -> Result<(), String> {
        if let Some(class) = &changes.class {
            let class = one_line(class);
            if class.is_empty() || class.chars().count() > MAX_CLASS_CHARS {
                return Err(format!(
                    "a class is 1 to {MAX_CLASS_CHARS} characters, like \"Elf ranger\""
                ));
            }
            self.class = Some(class);
        }
        if let Some(level) = changes.level {
            if !(1..=MAX_LEVEL).contains(&level) {
                return Err(format!("levels run from 1 to {MAX_LEVEL}"));
            }
            self.level = level;
        }
        if let Some(xp) = changes.xp {
            if xp > MAX_XP {
                return Err(format!("xp is at most {MAX_XP}"));
            }
            self.xp = xp;
        }
        if let Some(ac) = changes.ac {
            if !AC_RANGE.contains(&ac) {
                return Err(format!(
                    "ac runs from {} to {}",
                    AC_RANGE.start(),
                    AC_RANGE.end()
                ));
            }
            self.ac = Some(ac);
        }
        if let Some(scores) = &changes.abilities {
            let mut abilities = self.abilities.unwrap_or_default();
            for (score, change) in [
                (&mut abilities.str, scores.str),
                (&mut abilities.dex, scores.dex),
                (&mut abilities.con, scores.con),
                (&mut abilities.int, scores.int),
                (&mut abilities.wis, scores.wis),
                (&mut abilities.cha, scores.cha),
            ] {
                if let Some(value) = change {
                    if !SCORE_RANGE.contains(&value) {
                        return Err(format!(
                            "ability scores run from {} to {}, where 10 is ordinary",
                            SCORE_RANGE.start(),
                            SCORE_RANGE.end()
                        ));
                    }
                    *score = value;
                }
            }
            self.abilities = Some(abilities);
        }
        Ok(())
    }

    /// Adds a condition, unless it's already there.
    pub fn add_condition(&mut self, condition: &str) -> Result<(), String> {
        let condition = one_line(condition).to_lowercase();
        if condition.is_empty() || condition.chars().count() > MAX_CONDITION_CHARS {
            return Err(format!(
                "a condition is 1 to {MAX_CONDITION_CHARS} characters, like \"poisoned\""
            ));
        }
        if self.conditions.contains(&condition) {
            return Ok(());
        }
        if self.conditions.len() >= MAX_CONDITIONS {
            return Err(format!(
                "at most {MAX_CONDITIONS} conditions at once; remove one that's over"
            ));
        }
        self.conditions.push(condition);
        Ok(())
    }

    pub fn remove_condition(&mut self, condition: &str) -> Result<(), String> {
        let condition = one_line(condition).to_lowercase();
        let before = self.conditions.len();
        self.conditions.retain(|held| *held != condition);
        if self.conditions.len() == before {
            Err(format!("there's no condition \"{condition}\" to remove"))
        } else {
            Ok(())
        }
    }

    /// Adds a talent, or describes one again.
    pub fn add_talent(&mut self, name: &str, description: Option<String>) -> Result<(), String> {
        let name = one_line(name);
        if name.is_empty() || name.chars().count() > MAX_TALENT_CHARS {
            return Err(format!(
                "a talent's name is 1 to {MAX_TALENT_CHARS} characters"
            ));
        }
        if let Some(talent) = self
            .talents
            .iter_mut()
            .find(|talent| talent.name.eq_ignore_ascii_case(&name))
        {
            if description.is_some() {
                talent.description = description;
            }
            return Ok(());
        }
        if self.talents.len() >= MAX_TALENTS {
            return Err(format!("at most {MAX_TALENTS} talents; remove one first"));
        }
        self.talents.push(Talent { name, description });
        Ok(())
    }

    pub fn remove_talent(&mut self, name: &str) -> Result<(), String> {
        let name = one_line(name);
        let before = self.talents.len();
        self.talents
            .retain(|talent| !talent.name.eq_ignore_ascii_case(&name));
        if self.talents.len() == before {
            Err(format!("there's no talent \"{name}\" to remove"))
        } else {
            Ok(())
        }
    }

    /// Readies a carried item, by its name as carried.
    pub fn equip(&mut self, item: &str) {
        if !self
            .equipped
            .iter()
            .any(|held| held.eq_ignore_ascii_case(item))
        {
            self.equipped.push(item.to_string());
        }
    }

    pub fn unequip(&mut self, item: &str) -> Result<(), String> {
        let before = self.equipped.len();
        self.equipped
            .retain(|held| !held.eq_ignore_ascii_case(item.trim()));
        if self.equipped.len() == before {
            Err(format!("{item} isn't equipped"))
        } else {
            Ok(())
        }
    }

    /// Forgets equipped items that are no longer carried.
    pub fn keep_equipped(&mut self, items: &[String]) {
        self.equipped
            .retain(|equipped| items.iter().any(|item| item.eq_ignore_ascii_case(equipped)));
    }
}

/// Whether a stat's name belongs on the sheet instead.
pub fn is_sheet_stat(stat: &str) -> bool {
    SHEET_STATS
        .iter()
        .any(|name| name.eq_ignore_ascii_case(stat.trim()))
}

/// The ability modifier for a score: 10 and 11 are +0, and each two more or less is one.
pub fn modifier(score: i32) -> i32 {
    (score - 10).div_euclid(2)
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modifiers_round_down() {
        assert_eq!(
            [1, 8, 9, 10, 11, 12, 18, 30].map(modifier),
            [-5, -1, -1, 0, 0, 1, 4, 10]
        );
    }

    #[test]
    fn levels_start_at_their_xp() {
        assert_eq!(LEVEL_XP[0], 0);
        assert!(LEVEL_XP.windows(2).all(|pair| pair[0] < pair[1]));
    }

    #[test]
    fn reads_a_sheet_with_little_in_it() {
        let sheet: Sheet = serde_json::from_str("{}").unwrap();
        assert_eq!(sheet, Sheet::default());
        assert_eq!(
            serde_json::to_string(&sheet).unwrap(),
            r#"{"level":1,"xp":0}"#
        );
    }
}
