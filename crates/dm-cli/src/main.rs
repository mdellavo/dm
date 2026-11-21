//! Plays a game in the terminal, so the engine and the DM can be tried without the
//! web app. Every player types at the same keyboard, as `Name: what they do`.
//!
//! ```text
//! dm new "you found a cave in the woods" --players Alice,Bob
//! dm resume saves/cave-in-the-woods-x7k2.json
//! ```
//!
//! The game is saved after every action and round, and the full game log (each
//! prompt, request, response, and tool call) is appended next to it as JSON lines.

mod display;
mod eval;

use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use dm_claude::round::{Dm, Outcome};
use dm_claude::throttle::Throttle;
use dm_claude::usage::{UsageSnapshot, UsageTracker};
use dm_claude::{Client, Config, DEFAULT_MODEL};
use dm_engine::game::{self, Action, Game, Player, Round};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, BufReader};

/// As in the Matrix bot: a game ends after this many rounds.
const MAX_ROUNDS: u32 = 150;
const MAX_PARTY: usize = 6;

const USAGE: &str = "\
Usage:
  dm new <premise> --players Alice,Bob [options]
  dm resume <save.json> [options]
  dm eval --cost-limit <usd> [--rounds N] [options]

Options:
  --save <path>        where to save a new game (default: saves/<name>.json)
  --model <model>      Claude model (default: claude-opus-5-5, or $DM_MODEL)
  --effort <effort>    low, medium, high, xhigh or max (default: the model's, or $DM_EFFORT)
  --cost-limit <usd>   stop playing once this game's estimated spend reaches it
  --rounds <n>         eval: rounds after each opening (default 2, at most 3)

`dm eval` plays three short scripted games with the real DM (it costs money,
about $0.30 a game at the default) and reports what the round checks find.

Needs DM_ANTHROPIC_API_KEY (or ANTHROPIC_API_KEY). DM_ANTHROPIC_BASE_URL (or
ANTHROPIC_BASE_URL) points it at another server.";

const HELP: &str = "\
Type `Name: what they do` for a player's action (just the action when there's one player).
The round plays once everyone has acted, or with /go.
  /go      play the round now      /map     show the map
  /party   show the party          /state   the world as JSON
  /cost    spend so far            /quit    save and leave";

/// Everything about a game, as saved between runs.
#[derive(Debug, Serialize, Deserialize)]
struct Session {
    game: Game,
    players: Vec<Player>,
    rounds: Vec<Round>,
    /// Actions waiting for the next round.
    pending: Vec<Action>,
    over: bool,
    #[serde(default)]
    usage: UsageSnapshot,
}

struct Options {
    command: Command,
    model: String,
    effort: Option<String>,
    cost_limit: Option<f64>,
}

enum Command {
    New { premise: String, players: Vec<String>, save: Option<PathBuf> },
    Resume { save: PathBuf },
    Eval { rounds: usize },
}

fn parse_args(args: &[String]) -> Result<Options> {
    let mut positional = Vec::new();
    let (mut players, mut save, mut cost_limit, mut rounds) = (None, None, None, 2);
    let mut model = std::env::var("DM_MODEL").unwrap_or_else(|_| DEFAULT_MODEL.to_string());
    let mut effort = dm_claude::effort(std::env::var("DM_EFFORT").ok().as_deref()).context("DM_EFFORT")?;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let mut value = |name: &str| args.next().with_context(|| format!("{name} needs a value"));
        match arg.as_str() {
            "--players" => players = Some(value("--players")?.split(',').map(|name| name.trim().to_string()).filter(|name| !name.is_empty()).collect::<Vec<_>>()),
            "--save" => save = Some(PathBuf::from(value("--save")?)),
            "--model" => model = value("--model")?.clone(),
            "--effort" => effort = dm_claude::effort(Some(value("--effort")?)).context("--effort")?,
            "--rounds" => rounds = value("--rounds")?.parse().context("--rounds is a whole number")?,
            "--cost-limit" => cost_limit = Some(value("--cost-limit")?.parse().context("--cost-limit is a number of dollars")?),
            "-h" | "--help" => bail!("{USAGE}"),
            flag if flag.starts_with("--") => bail!("unknown option {flag}\n\n{USAGE}"),
            _ => positional.push(arg.clone()),
        }
    }
    let command = match positional.split_first() {
        Some((command, rest)) if command == "new" => {
            let premise = rest.join(" ").trim().to_string();
            let players = players.unwrap_or_default();
            if premise.is_empty() || players.is_empty() {
                bail!("a new game needs a premise and --players\n\n{USAGE}");
            }
            if players.len() > MAX_PARTY {
                bail!("a party is at most {MAX_PARTY} players");
            }
            Command::New { premise, players, save }
        }
        Some((command, [save])) if command == "resume" => Command::Resume { save: PathBuf::from(save) },
        Some((command, [])) if command == "eval" => {
            if cost_limit.is_none() {
                bail!("dm eval plays real rounds, so it needs a --cost-limit, like --cost-limit 1\n\n{USAGE}");
            }
            Command::Eval { rounds }
        }
        _ => bail!("{USAGE}"),
    };
    Ok(Options { command, model, effort, cost_limit })
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "warn".into()))
        .with_writer(std::io::stderr)
        .init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(err) = run(&args).await {
        eprintln!("{err:#}");
        std::process::exit(1);
    }
}

async fn run(args: &[String]) -> Result<()> {
    let options = parse_args(args)?;
    if let Command::Eval { rounds } = options.command {
        let anthropic = client()?;
        let usage = UsageTracker::new(options.cost_limit);
        let rate_limit = Throttle::new(Duration::from_secs(60));
        let dm = Dm { anthropic: &anthropic, usage: &usage, rate_limit: &rate_limit, model: &options.model, effort: options.effort.as_deref() };
        return eval::run(&dm, rounds).await;
    }
    let (mut session, save) = match options.command {
        Command::New { premise, players, save } => {
            let party: Vec<(String, String)> = players.iter().enumerate().map(|(index, name)| (format!("player-{}", index + 1), name.clone())).collect();
            let players = game::players(&party);
            let game = Game::new(game::name_for(&premise), premise, &players);
            let save = save.unwrap_or_else(|| PathBuf::from("saves").join(format!("{}.json", game.name)));
            let session = Session { game, players, rounds: Vec::new(), pending: Vec::new(), over: false, usage: UsageSnapshot::default() };
            (session, save)
        }
        Command::Eval { .. } => unreachable!("played above"),
        Command::Resume { save } => {
            let text = fs::read_to_string(&save).with_context(|| format!("couldn't read {}", save.display()))?;
            (serde_json::from_str(&text).with_context(|| format!("{} isn't a saved game", save.display()))?, save)
        }
    };

    let anthropic = client()?;
    let usage = UsageTracker::resume(session.usage.clone(), options.cost_limit);
    let rate_limit = Throttle::new(Duration::from_secs(60));
    let dm = Dm { anthropic: &anthropic, usage: &usage, rate_limit: &rate_limit, model: &options.model, effort: options.effort.as_deref() };
    let log = Log::new(&save);

    println!("{}", display::title(&session.game, &session.players));
    if session.game.round == 0 && !session.over {
        log.write(0, "start", None, json!({"premise": session.game.premise, "party": session.players, "model": options.model}));
        play(&dm, &mut session, &log, &save).await?;
    } else {
        println!("{}", display::world(&session.game.state, &session.players));
    }
    if !session.over {
        println!("{}", display::muted(HELP));
    }

    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    while !session.over {
        print!("> ");
        std::io::stdout().flush()?;
        let Some(line) = lines.next_line().await? else { break };
        let line = line.trim();
        match line {
            "" => {}
            "/quit" | "/exit" => break,
            "/help" => println!("{HELP}"),
            "/map" => println!("{}", display::map(&session.game.state, &session.players)),
            "/party" => println!("{}", display::party(&session.game.state, &session.players)),
            "/state" => println!("{}", serde_json::to_string_pretty(&session.game.state)?),
            "/cost" => println!("{}", display::cost(&usage.snapshot())),
            "/go" => {
                if session.pending.is_empty() {
                    println!("Nobody has acted yet this round.");
                } else {
                    play(&dm, &mut session, &log, &save).await?;
                }
            }
            command if command.starts_with('/') => println!("There's no {command}. {}", display::muted("/help lists what there is.")),
            text => {
                let Some((player, action)) = who_acts(&session.players, text) else {
                    println!("Who's acting? Start with a name, like `{}: look around`.", session.players[0].name);
                    continue;
                };
                let action = Action::new(player.user_id.clone(), action, now_ms());
                log.write(session.game.round, "action", Some(&action.user_id), json!({"text": action.text}));
                session.pending.push(action);
                session.usage = usage.snapshot();
                save_session(&session, &save)?;
                let waiting: Vec<&str> = session
                    .players
                    .iter()
                    .filter(|player| !session.pending.iter().any(|action| action.user_id == player.user_id))
                    .map(|player| player.name.as_str())
                    .collect();
                if waiting.is_empty() {
                    play(&dm, &mut session, &log, &save).await?;
                } else {
                    println!("{}", display::muted(&format!("Waiting for {}. /go plays the round now.", waiting.join(", "))));
                }
            }
        }
    }
    session.usage = usage.snapshot();
    save_session(&session, &save)?;
    println!("{}", display::muted(&format!("Saved to {}. {}", save.display(), display::cost(&session.usage))));
    Ok(())
}

/// Which player a line is from, and their action: `Name: action`, or the whole line
/// when there's only one player.
fn who_acts<'a>(players: &'a [Player], text: &'a str) -> Option<(&'a Player, &'a str)> {
    if let Some((name, action)) = text.split_once(':') {
        let name = name.trim();
        let found = players.iter().find(|player| player.name.eq_ignore_ascii_case(name) || player.entity_id.eq_ignore_ascii_case(name));
        if let Some(player) = found
            && !action.trim().is_empty()
        {
            return Some((player, action.trim()));
        }
    }
    match players {
        [only] => Some((only, text)),
        _ => None,
    }
}

/// Plays the next round with the waiting actions, keeping them if it fails.
async fn play(dm: &Dm<'_>, session: &mut Session, log: &Log, save: &Path) -> Result<()> {
    let round = session.game.round;
    if round >= MAX_ROUNDS {
        session.over = true;
        log.write(round, "end", None, json!({"reason": "round limit", "rounds": round}));
        println!("The end. That's {MAX_ROUNDS} rounds, as long as a game can go.");
        return save_session(session, save);
    }
    if dm.usage.over_cost_limit() {
        log.write(round, "paused", None, json!({"reason": "cost limit"}));
        println!("This game has reached its cost limit. Resume with a higher --cost-limit to keep playing.");
        return Ok(());
    }
    if let Some(wait) = dm.rate_limit.remaining() {
        println!("Rate limited by the Claude API. Try /go again in {}s.", wait.as_secs() + 1);
        return Ok(());
    }

    let actions = std::mem::take(&mut session.pending);
    println!("{}", display::muted("The DM is thinking…"));
    let played = dm.play(&session.game, &session.players, &session.rounds, &actions).await;
    for (kind, data) in played.log_entries(dm.model, dm.effort) {
        log.write(round, kind, None, data);
    }
    let Outcome { ending, state, rolls } = match played.outcome {
        Ok(outcome) => outcome,
        Err(err) => {
            log.write(round, "round_failed", None, json!({"error": format!("{err:#}"), "actions": actions}));
            session.pending = actions;
            session.usage = dm.usage.snapshot();
            save_session(session, save)?;
            println!("The round failed ({err:#}). Your actions are kept: /go to try again.");
            return Ok(());
        }
    };
    log.write(round, "round", None, json!({"narration": ending.narration, "summary": ending.summary, "game_over": ending.game_over, "rolls": rolls, "actions": actions}));
    log.write(round, "state", None, serde_json::to_value(&state)?);

    session.rounds.push(Round { round, actions, narration: ending.narration.clone(), summary: ending.summary.clone() });
    session.game.round += 1;
    session.game.state = state;
    session.over = ending.game_over;
    if ending.game_over {
        log.write(round, "end", None, json!({"reason": "story ended", "rounds": session.game.round}));
    }
    session.usage = dm.usage.snapshot();
    save_session(session, save)?;

    println!("{}", display::round(session.game.round, &ending, &rolls, &session.game.state.quest));
    println!("{}", display::world(&session.game.state, &session.players));
    println!("{}", display::muted(&display::cost(&session.usage)));
    if ending.game_over {
        println!("The end. Thanks for playing!");
    }
    Ok(())
}

/// A Claude client from the environment's key and base URL.
fn client() -> Result<Client> {
    let key = dm_claude::api_key().context("set DM_ANTHROPIC_API_KEY to play")?;
    let mut config = Config::new(key)?;
    if let Some(base_url) = dm_claude::base_url() {
        config = config.with_base_url(base_url.parse().context("the base URL isn't a URL")?);
    }
    Ok(Client::new(config))
}

fn save_session(session: &Session, save: &Path) -> Result<()> {
    if let Some(dir) = save.parent().filter(|dir| !dir.as_os_str().is_empty()) {
        fs::create_dir_all(dir)?;
    }
    // Written beside it then renamed, so a crash never leaves half a save.
    let partial = save.with_extension("json.partial");
    fs::write(&partial, serde_json::to_string_pretty(session)?)?;
    fs::rename(&partial, save).with_context(|| format!("couldn't save to {}", save.display()))
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_millis() as i64)
}

/// The game log, as JSON lines beside the save.
struct Log {
    path: PathBuf,
}

impl Log {
    fn new(save: &Path) -> Self {
        Self { path: save.with_extension("log.jsonl") }
    }

    fn write(&self, round: u32, kind: &str, user_id: Option<&str>, data: Value) {
        let at = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_secs());
        let line = json!({"at": at, "round": round, "kind": kind, "user_id": user_id, "data": data});
        let written = (|| {
            if let Some(dir) = self.path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
                fs::create_dir_all(dir)?;
            }
            writeln!(OpenOptions::new().create(true).append(true).open(&self.path)?, "{line}")
        })();
        if let Err(err) = written {
            tracing::warn!(?err, path = %self.path.display(), "couldn't write the game log");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn party(names: &[&str]) -> Vec<Player> {
        game::players(&names.iter().enumerate().map(|(index, name)| (format!("p{index}"), name.to_string())).collect::<Vec<_>>())
    }

    #[test]
    fn finds_who_is_acting() {
        let players = party(&["Alice", "Bob"]);
        assert_eq!(who_acts(&players, "alice: look around").map(|(player, action)| (player.name.as_str(), action)), Some(("Alice", "look around")));
        assert_eq!(who_acts(&players, "BOB:  hide ").map(|(player, action)| (player.name.as_str(), action)), Some(("Bob", "hide")));
        assert!(who_acts(&players, "look around").is_none());
        assert!(who_acts(&players, "Carol: look around").is_none());
        assert!(who_acts(&players, "Alice:").is_none());

        // With one player, every line is theirs, even with a colon in it.
        let solo = party(&["Alice"]);
        assert_eq!(who_acts(&solo, "say: hello").map(|(_, action)| action), Some("say: hello"));
        assert_eq!(who_acts(&solo, "Alice: wave").map(|(_, action)| action), Some("wave"));
    }

    #[test]
    fn reads_the_command_line() {
        let args = |line: &str| line.split(' ').map(String::from).collect::<Vec<_>>();
        let options = parse_args(&args("new you found a cave --players Alice,Bob --cost-limit 0.5")).unwrap();
        assert_eq!(options.cost_limit, Some(0.5));
        let Command::New { premise, players, save } = options.command else { panic!("not a new game") };
        assert_eq!((premise.as_str(), players, save), ("you found a cave", vec!["Alice".to_string(), "Bob".to_string()], None));

        assert!(matches!(parse_args(&args("resume saves/x.json")).unwrap().command, Command::Resume { .. }));
        assert!(parse_args(&args("new a cave")).is_err(), "needs players");
        assert!(parse_args(&args("new --players A")).is_err(), "needs a premise");
        assert!(parse_args(&args("new cave --players A,B,C,D,E,F,G")).is_err(), "too many");
        assert!(parse_args(&args("resume")).is_err());
    }

    #[test]
    fn eval_needs_a_cost_limit() {
        let args = |line: &str| line.split_whitespace().map(str::to_string).collect::<Vec<_>>();
        assert!(parse_args(&args("eval")).is_err(), "it costs money");
        let options = parse_args(&args("eval --cost-limit 1 --rounds 1")).unwrap();
        assert!(matches!(options.command, Command::Eval { rounds: 1 }));
    }

    #[test]
    fn saves_and_resumes() {
        let dir = std::env::temp_dir().join(format!("dm-cli-test-{}", std::process::id()));
        let save = dir.join("game.json");
        let players = party(&["Alice"]);
        let session = Session {
            game: Game::new("cave-xxxx".to_string(), "a cave".to_string(), &players),
            players,
            rounds: Vec::new(),
            pending: vec![Action::new("p0", "wave", 1)],
            over: false,
            usage: UsageSnapshot::default(),
        };
        save_session(&session, &save).unwrap();
        let resumed: Session = serde_json::from_str(&fs::read_to_string(&save).unwrap()).unwrap();
        assert_eq!((resumed.game, resumed.pending), (session.game, session.pending));
        fs::remove_dir_all(dir).unwrap();
    }
}
