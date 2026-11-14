//! The library of ways to begin a game: Markdown files with a few `key: value`
//! lines of frontmatter, whose body is the premise.
//!
//! ```text
//! ---
//! title: The Lighthouse
//! blurb: The keeper has gone silent, and the lamp is dark.
//! genre: horror
//! tone: eerie
//! tileset: kaykit-kenney
//! party: 2-4
//! ---
//! A lighthouse keeper has gone silent on a storm-wracked island...
//! ```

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

/// Prompts from (ID, file text) pairs, by genre (in `GENRES` order, others last) and
/// then title.
pub fn from_files(files: Vec<(String, String)>) -> Result<Vec<Prompt>> {
    let mut prompts = files.iter().map(|(id, text)| parse(id, text).with_context(|| format!("the prompt {id}.md is broken"))).collect::<Result<Vec<_>>>()?;
    let rank = |prompt: &Prompt| prompt.genre.as_deref().and_then(|genre| GENRES.iter().position(|known| *known == genre)).unwrap_or(GENRES.len());
    prompts.sort_by(|a, b| rank(a).cmp(&rank(b)).then_with(|| a.title.cmp(&b.title)));
    Ok(prompts)
}

fn parse(id: &str, text: &str) -> Result<Prompt> {
    if !is_id(id) {
        bail!("its name should be lowercase letters, digits, and dashes");
    }
    let rest = text.strip_prefix("---\n").context("it doesn't start with --- frontmatter")?;
    let (front, body) = rest.split_once("\n---\n").context("its frontmatter doesn't end with ---")?;
    let field = |key: &str| {
        front.lines().find_map(|line| line.split_once(':').filter(|(name, _)| name.trim() == key).map(|(_, value)| value.trim().to_string())).filter(|value| !value.is_empty())
    };
    let premise = body.trim().to_string();
    if premise.is_empty() || premise.chars().count() > 1_000 {
        bail!("its premise should be 1 to 1,000 characters");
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
            if let Some(tileset) = &prompt.tileset {
                let manifest = Path::new(root).join("web/public/tilesets").join(tileset).join("manifest.json");
                assert!(manifest.exists(), "{} wants a tileset called {tileset}, which there isn't", prompt.id);
            }
        }
    }
}
