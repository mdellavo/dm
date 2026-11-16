//! The library of ways to begin a game: Markdown files with `key: value` lines of
//! frontmatter (and lists, as `key:` followed by `  - item` lines), whose body is
//! the premise, and after a `## For the DM` heading, what only the DM knows.
//!
//! ```text
//! ---
//! title: The Lighthouse
//! blurb: The keeper has gone silent, and the lamp is dark.
//! genre: horror
//! tone: eerie
//! tileset: kaykit-kenney
//! party: 2-4
//! length: short
//! difficulty: normal
//! content: teen
//! weather: storm
//! time: night
//! classes: lighthouse keeper, sailor, doctor
//! cast:
//!   - Ada Vell, the keeper, a woman: gaunt, kind, and hiding something
//! suggestions:
//!   - Climb to the lamp room
//! ---
//! A lighthouse keeper has gone silent on a storm-wracked island...
//!
//! ## For the DM
//! The truth: ...
//! ```
//!
//! Only the premise and the library's own fields reach players. The rest goes into
//! the DM's guide (`guide`), sent with every round.

use std::path::Path;

use anyhow::{Context, Result, bail};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Prompt {
    /// The file's name without `.md`.
    pub id: String,
    pub title: String,
    pub blurb: String,
    /// The kind of story, like "fantasy", "sci-fi" or "present day", for picking
    /// from the library by.
    pub genre: Option<String>,
    pub tone: String,
    /// The tileset its map is drawn with (`FANTASY_TILESET` and so on).
    pub tileset: Option<String>,
    /// How many players it suits, like "2-4".
    pub party: Option<String>,
    pub premise: String,
    /// How long the story runs: one of `LENGTHS`.
    pub length: Option<String>,
    /// How hard it is: one of `DIFFICULTIES`.
    pub difficulty: Option<String>,
    /// How dark it may get: one of `CONTENTS`.
    pub content: Option<String>,
    /// The level characters start at, if not 1.
    pub level: Option<u8>,
    /// Who wrote it, for the library card.
    pub credit: Option<String>,
    /// Shown first in the library.
    pub featured: bool,
    /// Marked new in the library.
    pub new: bool,
    /// The opening's weather (one of `dm_engine::state::WEATHERS`) and time of day.
    #[serde(skip)]
    pub weather: Option<String>,
    #[serde(skip)]
    pub time: Option<String>,
    /// A set piece (`dm_engine::sets`) to stamp in the opening.
    #[serde(skip)]
    pub setpiece: Option<String>,
    /// Classes that suit the story, for the opening's character sheets.
    #[serde(skip)]
    pub classes: Vec<String>,
    /// The story's people: name, what they are, and their manner.
    #[serde(skip)]
    pub cast: Vec<String>,
    /// Shortcuts to offer players in the opening.
    #[serde(skip)]
    pub suggestions: Vec<String>,
    /// What only the DM knows: the truth, the clues, the twist, the ending.
    #[serde(skip)]
    pub secrets: String,
}

/// How long a story runs, and what that means in rounds.
pub const LENGTHS: &[(&str, &str, &str)] = &[
    ("short", "about 6 to 10 rounds", "under an hour"),
    ("medium", "about 10 to 16 rounds", "an hour or two"),
    ("long", "about 16 to 25 rounds", "an evening or more"),
];
/// How hard a story is, and what the DM is told of it.
pub const DIFFICULTIES: &[(&str, &str)] = &[
    ("easy", "forgiving: foes hit lightly and give up or fall quickly, healing is easy to find, and a fallen character is soon back on their feet"),
    ("normal", "fair: follow the rules as they are, and let the dice decide"),
    ("deadly", "unforgiving: foes hit hard and fight smart, resources are scarce, and a character can die for good"),
];
/// How dark a story may get, and what the DM is told of it.
pub const CONTENTS: &[(&str, &str)] = &[
    ("family", "fit for children: peril, mystery and fights, but no gore, cruelty, or horror that lingers; foes are defeated, scared off, or captured more than killed"),
    ("teen", "scary and violent at times, never graphic"),
    ("mature", "dark themes and grisly detail where the story calls for them, never for their own sake"),
];
/// The times of day a story can open at.
pub const TIMES: &[&str] = &["dawn", "day", "dusk", "night"];

/// What the DM is told of a library prompt that the players aren't: how long and
/// hard it is, how it opens, who's in it, and its secrets. Sent with every round.
pub fn guide(prompt: &Prompt) -> String {
    let mut lines = Vec::new();
    if let Some(genre) = &prompt.genre {
        lines.push(format!("Genre: {genre}."));
    }
    if let Some((length, rounds, _)) = prompt.length.as_deref().and_then(|length| LENGTHS.iter().find(|(name, ..)| *name == length)) {
        lines.push(format!("Length: {length}, {rounds}. Pace the story to reach its ending in about that time, and end it with game_over when it's reached."));
    }
    if let Some((difficulty, about)) = prompt.difficulty.as_deref().and_then(|difficulty| DIFFICULTIES.iter().find(|(name, _)| *name == difficulty)) {
        lines.push(format!("Difficulty: {difficulty}, {about}."));
    }
    if let Some((content, about)) = prompt.content.as_deref().and_then(|content| CONTENTS.iter().find(|(name, _)| *name == content)) {
        lines.push(format!("Content: {content}, {about}."));
    }
    let mut opening = Vec::new();
    if let Some(time) = &prompt.time {
        opening.push(format!("it's {time}"));
    }
    if let Some(weather) = &prompt.weather {
        opening.push(format!("set the weather to {weather}"));
    }
    if let Some(setpiece) = &prompt.setpiece {
        opening.push(format!("stamp the {setpiece} set piece somewhere fitting"));
    }
    if let Some(level) = prompt.level.filter(|level| *level > 1) {
        opening.push(format!("characters start at level {level}, with the max_hp and talents to match"));
    }
    if !prompt.classes.is_empty() {
        opening.push(format!("give characters classes that fit, like {}", prompt.classes.join(", ")));
    }
    if !prompt.suggestions.is_empty() {
        opening.push(format!("offer these as its suggestions: {}", prompt.suggestions.join("; ")));
    }
    if !opening.is_empty() {
        lines.push(format!("In the opening: {}.", opening.join("; ")));
    }
    if !prompt.cast.is_empty() {
        lines.push(format!("The cast, to keep their names, looks and manners the same:\n{}", prompt.cast.iter().map(|person| format!("- {person}")).collect::<Vec<_>>().join("\n")));
    }
    if !prompt.secrets.is_empty() {
        lines.push(prompt.secrets.clone());
    }
    lines.join("\n")
}

/// The library's genres, in the order it's listed in.
pub const GENRES: &[&str] = &["fantasy", "horror", "sci-fi", "present day", "history", "other worlds"];

/// The tones the web app has music for, with words in a premise that suggest each.
/// Checked in order, so the darker tones win a premise with words from several.
const TONE_WORDS: &[(&str, &[&str])] = &[
    ("horror", &["horror", "haunted", "ghost", "blood", "corpse", "undead", "zombie", "vampire", "nightmare", "curse", "cursed", "demon"]),
    ("eerie", &["eerie", "fog", "mist", "silent", "whisper", "lighthouse", "strange", "vanished", "missing", "shadow"]),
    ("dungeon crawl", &["dungeon", "tomb", "crypt", "temple", "ruins", "cave", "cavern", "labyrinth", "mine", "vault", "catacomb"]),
    ("survival", &["shipwreck", "wreck", "stranded", "island", "storm", "wilderness", "frozen", "desert", "survive", "lost at sea"]),
    ("intrigue", &["baron", "court", "noble", "feast", "poison", "spy", "heist", "assassin", "king", "queen", "throne", "politics"]),
    ("mystery", &["mystery", "murder", "detective", "clue", "glow", "secret", "riddle", "disappear", "light in the"]),
    ("comedy", &["tax", "chicken", "goat", "silly", "bureaucra", "paperwork", "pie", "wizard's laundry", "comedy", "ridiculous"]),
    ("whimsical", &["fair", "festival", "market", "fairy", "fae", "goblin", "dream", "candy", "wish", "enchanted"]),
];

/// A game's tone: its prompt's, or one guessed from the premise's words, or
/// "adventure" when nothing fits. The web app picks its music by it.
pub fn tone_for(prompts: &[Prompt], prompt_id: Option<&str>, premise: &str) -> String {
    if let Some(prompt) = prompt_id.and_then(|id| prompts.iter().find(|prompt| prompt.id == id))
        && !prompt.tone.is_empty()
    {
        return prompt.tone.clone();
    }
    let premise = premise.to_lowercase();
    TONE_WORDS
        .iter()
        .find(|(_, words)| words.iter().any(|word| premise.contains(word)))
        .map_or("adventure", |(tone, _)| tone)
        .to_string()
}

/// The tilesets games are drawn with, by era. The web app draws each in 3D, from
/// its kit of models.
pub const FANTASY_TILESET: &str = "kaykit-kenney";
pub const SCIFI_TILESET: &str = "kenney-scifi";
pub const PRESENT_TILESET: &str = "present-day";

/// Words in a premise that put it in the future or the present day; anything else
/// is drawn as fantasy. The future is checked first, so "aliens in Chicago" is sci-fi.
const ERA_WORDS: &[(&str, &[&str])] = &[
    (SCIFI_TILESET, &["spaceship", "starship", "space station", "alien", "planet", "galaxy", "orbit", "colony", "android", "cyborg", "laser", "cyber", "robot", "asteroid", "warp", "mars"]),
    (PRESENT_TILESET, &["city", "police", "detective", "car ", "cars", "phone", "motel", "hotel", "office", "school", "suburb", "highway", "apartment", "fbi", "agent", "mall", "hospital", "airport", "subway", "taxi", "diner", "gas station", "nightclub", "today", "modern"]),
];

/// The tileset a game is drawn with: its prompt's, or one guessed from the
/// premise's words.
pub fn tileset_for(prompts: &[Prompt], prompt_id: Option<&str>, premise: &str) -> String {
    if let Some(tileset) = prompt_id.and_then(|id| prompts.iter().find(|prompt| prompt.id == id)).and_then(|prompt| prompt.tileset.clone()) {
        return tileset;
    }
    let premise = premise.to_lowercase();
    ERA_WORDS
        .iter()
        .find(|(_, words)| words.iter().any(|word| premise.contains(word)))
        .map_or(FANTASY_TILESET, |(tileset, _)| tileset)
        .to_string()
}

/// Every prompt in `dir`, by title. A missing directory is an empty library.
pub fn load(dir: &Path) -> Result<Vec<Prompt>> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Ok(Vec::new()) };
    let mut files = Vec::new();
    for entry in entries {
        let path = entry?.path();
        if path.extension().and_then(|extension| extension.to_str()) != Some("md") {
            continue;
        }
        let id = path.file_stem().and_then(|stem| stem.to_str()).context("a prompt file name isn't text")?.to_string();
        let text = std::fs::read_to_string(&path).with_context(|| format!("couldn't read {}", path.display()))?;
        files.push((id, text));
    }
    from_files(files)
}

/// Prompts from (ID, file text) pairs: featured ones first, then by genre (in
/// `GENRES` order, others last) and title.
pub fn from_files(files: Vec<(String, String)>) -> Result<Vec<Prompt>> {
    let mut prompts = files.iter().map(|(id, text)| parse(id, text).with_context(|| format!("the prompt {id}.md is broken"))).collect::<Result<Vec<_>>>()?;
    let rank = |prompt: &Prompt| prompt.genre.as_deref().and_then(|genre| GENRES.iter().position(|known| *known == genre)).unwrap_or(GENRES.len());
    prompts.sort_by(|a, b| b.featured.cmp(&a.featured).then_with(|| rank(a).cmp(&rank(b))).then_with(|| a.title.cmp(&b.title)));
    Ok(prompts)
}

fn parse(id: &str, text: &str) -> Result<Prompt> {
    if !is_id(id) {
        bail!("its name should be lowercase letters, digits, and dashes");
    }
    let rest = text.strip_prefix("---\n").context("it doesn't start with --- frontmatter")?;
    let (front, body) = rest.split_once("\n---\n").context("its frontmatter doesn't end with ---")?;
    let lines: Vec<&str> = front.lines().collect();
    // Top-level keys start at the line's start; a list's items are indented.
    let at = |key: &str| lines.iter().position(|line| !line.starts_with(char::is_whitespace) && line.split_once(':').is_some_and(|(name, _)| name.trim() == key));
    let field = |key: &str| at(key).and_then(|i| lines[i].split_once(':')).map(|(_, value)| value.trim().to_string()).filter(|value| !value.is_empty());
    let list = |key: &str| -> Vec<String> {
        let Some(start) = at(key) else { return Vec::new() };
        lines[start + 1..]
            .iter()
            .take_while(|line| line.starts_with(char::is_whitespace) || line.trim().is_empty())
            .filter_map(|line| line.trim().strip_prefix("- ").map(|item| item.trim().to_string()))
            .filter(|item| !item.is_empty())
            .collect()
    };
    let flag = |key: &str| matches!(field(key).as_deref(), Some("true" | "yes"));
    let one_of = |key: &str, allowed: &[&str]| -> Result<Option<String>> {
        match field(key) {
            Some(value) if !allowed.contains(&value.as_str()) => bail!("its {key} is {value:?}, not one of {}", allowed.join(", ")),
            value => Ok(value),
        }
    };
    let (premise, secrets) = match body.split_once("\n## For the DM") {
        Some((premise, secrets)) => (premise.trim().to_string(), secrets.trim().to_string()),
        None => (body.trim().to_string(), String::new()),
    };
    if premise.is_empty() || premise.chars().count() > 1_000 {
        bail!("its premise should be 1 to 1,000 characters");
    }
    if secrets.chars().count() > 3_000 {
        bail!("its section for the DM should be at most 3,000 characters");
    }
    let names = |table: &[(&'static str, &'static str)]| table.iter().map(|(name, _)| *name).collect::<Vec<_>>();
    let level = match field("level") {
        Some(value) => Some(value.parse::<u8>().ok().filter(|level| (1..=10).contains(level)).context("its level should be 1 to 10")?),
        None => None,
    };
    let weathers: Vec<&str> = dm_engine::state::WEATHERS.to_vec();
    let sets: Vec<&str> = dm_engine::sets::SETS.iter().map(|set| set.name).collect();
    let suggestions = list("suggestions");
    if suggestions.len() > 4 {
        bail!("it has more than 4 suggestions");
    }
    Ok(Prompt {
        id: id.to_string(),
        title: field("title").context("it has no title")?,
        blurb: field("blurb").context("it has no blurb")?,
        genre: field("genre"),
        tone: field("tone").unwrap_or_default(),
        tileset: field("tileset"),
        party: field("party"),
        premise,
        length: one_of("length", &LENGTHS.iter().map(|(name, ..)| *name).collect::<Vec<_>>())?,
        difficulty: one_of("difficulty", &names(DIFFICULTIES))?,
        content: one_of("content", &names(CONTENTS))?,
        level,
        credit: field("credit"),
        featured: flag("featured"),
        new: flag("new"),
        weather: one_of("weather", &weathers)?,
        time: one_of("time", TIMES)?,
        setpiece: one_of("setpiece", &sets)?,
        classes: field("classes").map(|classes| classes.split(',').map(|class| class.trim().to_string()).filter(|class| !class.is_empty()).collect()).unwrap_or_default(),
        cast: list("cast"),
        suggestions,
        secrets,
    })
}

/// Whether a name is fit for a prompt or tileset ID, which end up in paths.
pub fn is_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 40 && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_frontmatter_and_premise() {
        let prompt = parse("mill", "---\ntitle: The Mill\nblurb: Something grinds at night.\ntone: eerie\n---\n\nThe old mill turns by itself.\n").unwrap();
        assert_eq!(tone_for(std::slice::from_ref(&prompt), Some("mill"), "anything at all"), "eerie", "the prompt's own tone");
        assert_eq!((prompt.title.as_str(), prompt.tone.as_str(), prompt.tileset, prompt.premise.as_str()), ("The Mill", "eerie", None, "The old mill turns by itself."));
    }

    #[test]
    fn reads_lists_and_the_dms_section_and_keeps_secrets_from_players() {
        let text = "---\ntitle: The Light\nblurb: Dark lamp.\ntone: eerie\nlength: short\ndifficulty: deadly\ncontent: teen\nlevel: 3\nweather: storm\ntime: night\nsetpiece: camp\nclasses: keeper, sailor\ncast:\n  - Ada Vell, the keeper, a woman: gaunt and kind\n  - Tom, a boy\nsuggestions:\n  - Climb the stairs\nfeatured: true\n---\nThe lamp is dark.\n\n## For the DM\nThe keeper is the ghost.\n";
        let prompt = parse("light", text).unwrap();
        assert_eq!(prompt.premise, "The lamp is dark.");
        assert_eq!(prompt.secrets, "The keeper is the ghost.");
        assert_eq!(prompt.cast, ["Ada Vell, the keeper, a woman: gaunt and kind", "Tom, a boy"]);
        assert_eq!(prompt.classes, ["keeper", "sailor"]);
        assert_eq!((prompt.level, prompt.featured, prompt.new), (Some(3), true, false));
        let guide = guide(&prompt);
        for part in ["Length: short, about 6 to 10 rounds", "Difficulty: deadly", "Content: teen", "it's night", "weather to storm", "the camp set piece", "level 3", "keeper, sailor", "- Tom, a boy", "Climb the stairs", "The keeper is the ghost."] {
            assert!(guide.contains(part), "{part:?} in {guide}");
        }
        let sent = serde_json::to_string(&prompt).unwrap();
        for secret in ["ghost", "Ada Vell", "Climb the stairs", "storm"] {
            assert!(!sent.contains(secret), "{secret} reaches players: {sent}");
        }
        assert!(sent.contains("\"length\":\"short\""), "{sent}");
        for (field, bad) in [("length", "epic"), ("difficulty", "hard"), ("content", "adult"), ("weather", "hail"), ("time", "noon"), ("setpiece", "castle"), ("level", "12")] {
            assert!(parse("light", &format!("---\ntitle: t\nblurb: b\n{field}: {bad}\n---\npremise")).is_err(), "{field}: {bad}");
        }
    }

    #[test]
    fn guesses_a_tone_from_a_premise() {
        for (premise, tone) in [
            ("A haunted crypt beneath the chapel", "horror"),
            ("You wake on a deserted island after a shipwreck", "survival"),
            ("The baron's feast, and someone has poisoned the wine", "intrigue"),
            ("Goblins run a night market", "whimsical"),
            ("A dragon's tax collectors arrive in town", "comedy"),
            ("You meet in a tavern", "adventure"),
        ] {
            assert_eq!(tone_for(&[], None, premise), tone, "{premise}");
        }
        assert!(parse("mill", "no frontmatter").is_err());
        assert!(parse("mill", "---\nblurb: b\n---\npremise").is_err(), "needs a title");
        assert!(parse("Mill!", "---\ntitle: t\nblurb: b\n---\npremise").is_err());
    }

    #[test]
    fn guesses_a_tileset_from_a_premise() {
        for (premise, tileset) in [
            ("A haunted crypt beneath the chapel", FANTASY_TILESET),
            ("The last colony ship wakes too early", SCIFI_TILESET),
            ("Aliens land in the city", SCIFI_TILESET),
            ("A detective in a rainy city", PRESENT_TILESET),
            ("You meet in a tavern", FANTASY_TILESET),
        ] {
            assert_eq!(tileset_for(&[], None, premise), tileset, "{premise}");
        }
    }

    /// The library in the repository is all good, and points at tilesets that exist.
    #[test]
    fn the_library_loads() {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
        let prompts = load(&Path::new(root).join("prompts")).unwrap();
        assert!(prompts.len() >= 6, "{} prompts", prompts.len());
        let tones: Vec<&str> = TONE_WORDS.iter().map(|(tone, _)| *tone).chain(["adventure"]).collect();
        for prompt in &prompts {
            let genre = prompt.genre.as_deref().unwrap_or_default();
            assert!(GENRES.contains(&genre), "{} has the genre {genre:?}, which the library doesn't list", prompt.id);
            assert!(tones.contains(&prompt.tone.as_str()), "{} has the tone {:?}, which has no music", prompt.id, prompt.tone);
            assert!(prompt.length.is_some() && prompt.difficulty.is_some() && prompt.content.is_some(), "{} needs a length, difficulty and content", prompt.id);
            assert!(prompt.secrets.contains("Victory") && prompt.secrets.contains("Defeat"), "{} needs a section for the DM saying how it can end", prompt.id);
            if let Some(tileset) = &prompt.tileset {
                let manifest = Path::new(root).join("web/public/tilesets").join(tileset).join("manifest.json");
                assert!(manifest.exists(), "{} wants a tileset called {tileset}, which there isn't", prompt.id);
            }
        }
    }
}
