//! `dm eval`: plays a few short scripted games with the real DM and reports what
//! the round checks (`dm_engine::checks`) find in each round, with what it cost and
//! how much of the input came from the cache. It costs real money, so it needs a
//! `--cost-limit`, and stops once that's spent.

use anyhow::{Result, bail};
use dm_claude::round::{Dm, Outcome};
use dm_engine::checks::check_round;
use dm_engine::game::{self, Action, Game, Round};

/// Each a premise and the actions its one player takes after the opening.
const SCENARIOS: &[(&str, &[&str])] = &[
    ("A goblin raid on a mountain village at dusk", &["I draw my sword and charge the nearest goblin", "I search the fallen goblins", "I follow their tracks into the hills"]),
    ("A derelict starship drifts into the station's docking ring", &["I board with my rifle raised", "I check the ship's computer", "I open the cargo hold"]),
    ("A murder at a country house during a storm", &["I examine the body", "I question the butler", "I search the study"]),
];

/// What one round came to.
struct Report {
    scenario: usize,
    issues: Vec<String>,
    failed: bool,
}

/// Plays each scenario's opening and up to `rounds` rounds after it, printing a
/// line for each round and a summary. Err if any round failed or had issues, so
/// it can gate a change.
pub async fn run(dm: &Dm<'_>, rounds: usize) -> Result<()> {
    let mut reports = Vec::new();
    'scenarios: for (index, (premise, actions)) in SCENARIOS.iter().enumerate() {
        let players = game::players(&[("player-1".to_string(), "Ash".to_string())]);
        let mut game = Game::new(game::name_for(premise), premise.to_string(), &players);
        let mut history: Vec<Round> = Vec::new();
        println!("\n{premise}");
        for step in 0..=rounds.min(actions.len()) {
            if dm.usage.over_cost_limit() {
                println!("  stopped: the cost limit is reached");
                break 'scenarios;
            }
            let action: Vec<Action> = if step == 0 { Vec::new() } else { vec![Action::new("player-1".to_string(), actions[step - 1], 0)] };
            let before = dm.usage.snapshot().overall.estimated_cost_usd;
            let played = dm.play(&game, &players, &history, &action).await;
            let cost_usd = dm.usage.snapshot().overall.estimated_cost_usd - before;
            let round = game.round;
            match played.outcome {
                Ok(Outcome { ending, state, .. }) => {
                    let issues = check_round(&game.state, &state, &ending, round == 0);
                    println!("  round {round}: ${cost_usd:.3}{}", if issues.is_empty() { ", fine".to_string() } else { format!("\n    - {}", issues.join("\n    - ")) });
                    history.push(Round { round, actions: action, narration: ending.narration, summary: ending.summary });
                    game.round += 1;
                    game.state = state;
                    reports.push(Report { scenario: index, issues, failed: false });
                    if ending.game_over {
                        break;
                    }
                }
                Err(err) => {
                    println!("  round {round}: failed: {err:#}");
                    reports.push(Report { scenario: index, issues: Vec::new(), failed: true });
                    break;
                }
            }
        }
    }
    let totals = dm.usage.snapshot().overall;
    let input = (totals.input_tokens + totals.cache_read_tokens + totals.cache_write_tokens).max(1) as f64;
    let troubled = reports.iter().filter(|report| report.failed || !report.issues.is_empty()).count();
    println!(
        "\n{} rounds over {} games, ${:.3} (${:.3} a round); {:.0}% of input read from the cache. {} with issues or failed.",
        reports.len(),
        reports.iter().map(|report| report.scenario).collect::<std::collections::HashSet<_>>().len(),
        totals.estimated_cost_usd,
        totals.estimated_cost_usd / reports.len().max(1) as f64,
        100.0 * totals.cache_read_tokens as f64 / input,
        troubled,
    );
    if troubled > 0 {
        bail!("{troubled} rounds had issues or failed");
    }
    Ok(())
}
