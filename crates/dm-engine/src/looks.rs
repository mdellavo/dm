//! What things can look like, by name. Claude picks a look from `NAMES`, and each
//! tileset says how to draw it, so the game never depends on a sprite sheet.

/// Every look, grouped as monsters, people, items, then places.
pub const NAMES: &[&str] = &[
    // Monsters and beasts.
    "bat", "bear", "beetle", "boar", "bog-monster", "cultist", "cyclops", "demon", "dragon", "floating-eye", "ghost",
    "giant-bee", "goblin", "golem", "imp", "minotaur", "mushroom", "ogre", "orc", "rat", "scorpion", "skeleton", "slime",
    "snake", "spider", "treant", "troll", "vampire", "werewolf", "wolf", "wraith", "yeti", "zombie",
    // People, for players and other characters.
    "dwarf", "knight", "monk", "old-woman", "peasant", "ranger", "villager", "wizard", "woman",
    // Items.
    "axe", "bomb", "bottle", "bow", "bucket", "chest", "coin", "dagger", "hammer", "key", "mana-potion", "mimic", "potion",
    "shield", "spear", "sword", "wand",
    // Places and furniture.
    "altar", "anvil", "bookshelf", "crystal", "grave", "gravestone", "sign", "table", "well",
];

/// What players look like until the story says otherwise, in the order they joined.
pub const PLAYER_LOOKS: [&str; 6] = ["knight", "wizard", "ranger", "dwarf", "monk", "villager"];

/// Words in an item's name, and the look that pictures it.
const ITEM_WORDS: &[(&str, &str)] = &[
    ("axe", "axe"),
    ("bomb", "bomb"),
    ("bottle", "bottle"),
    ("vial", "bottle"),
    ("flask", "bottle"),
    ("bow", "bow"),
    ("bucket", "bucket"),
    ("chest", "chest"),
    ("coin", "coin"),
    ("coins", "coin"),
    ("gold", "coin"),
    ("dagger", "dagger"),
    ("knife", "dagger"),
    ("hammer", "hammer"),
    ("key", "key"),
    ("mana", "mana-potion"),
    ("potion", "potion"),
    ("elixir", "potion"),
    ("shield", "shield"),
    ("spear", "spear"),
    ("sword", "sword"),
    ("blade", "sword"),
    ("wand", "wand"),
    ("staff", "wand"),
];

pub fn is_look(name: &str) -> bool {
    NAMES.contains(&name)
}

/// The look for an inventory item, from a word in its name, like `sword` for "rusty
/// sword". The last such word wins, since English puts the noun last.
pub fn item_look(item: &str) -> Option<&'static str> {
    let lower = item.to_lowercase();
    lower
        .split(|c: char| !c.is_alphanumeric())
        .rev()
        .find_map(|word| ITEM_WORDS.iter().find(|(word_for, _)| *word_for == word).map(|(_, look)| *look))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_look_is_named_once_and_items_point_at_real_looks() {
        let mut names = NAMES.to_vec();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), NAMES.len());
        assert!(PLAYER_LOOKS.iter().all(|look| is_look(look)));
        assert!(ITEM_WORDS.iter().all(|(_, look)| is_look(look)));
    }

    #[test]
    fn pictures_items_by_their_last_known_word() {
        assert_eq!(item_look("Rusty Sword"), Some("sword"));
        assert_eq!(item_look("a bag of gold coins"), Some("coin"));
        assert_eq!(item_look("sword-breaker shield"), Some("shield"));
        assert_eq!(item_look("old map"), None);
    }
}
