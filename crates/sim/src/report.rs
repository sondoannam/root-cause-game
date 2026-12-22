//! One report for bot runs and players' runs (feature p6-balance): win rate,
//! deaths by depth, turns per win and top killers, so the two compare side
//! by side. Players' runs come from history (`history.jsonl`) and summary
//! (`telemetry.jsonl`) files.

use std::collections::BTreeMap;
use std::fmt::Write;

use serde::Deserialize;

/// How a run ended.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RunEnd {
    /// Won.
    Won,
    /// Died to the bug or hazard named.
    Died(String),
    /// Stopped at the bot's turn limit, still going.
    TimedOut,
}

/// One run, as the report counts it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Run {
    /// The severity level, as `SEV4` to `SEV1`.
    pub severity: String,
    /// The role's name, if one was picked.
    pub role: Option<String>,
    /// How it ended.
    pub end: RunEnd,
    /// The depth reached.
    pub depth: u32,
    /// Turns taken.
    pub turns: u32,
    /// The seed's code, where known: only to tell one run from another.
    pub seed: Option<String>,
}

/// The fields a history line and a summary line share, read leniently: a
/// history line also has its replay and date, a summary its versions.
#[derive(Deserialize)]
struct Line {
    seed: Option<String>,
    role: Option<String>,
    severity: String,
    depth: u32,
    turns: u32,
    killer: Option<String>,
    /// History lines say `won`.
    won: Option<bool>,
    /// Summary lines say `outcome`, `won` or `died`.
    outcome: Option<String>,
}

/// The runs in one file of history or summary lines, and how many lines
/// did not read as either.
pub fn read(text: &str) -> (Vec<Run>, usize) {
    let mut skipped = 0;
    let mut runs = Vec::new();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let run = serde_json::from_str::<Line>(line).ok().and_then(|l| {
            let won = match (l.won, l.outcome.as_deref()) {
                (Some(won), _) => won,
                (None, Some("won")) => true,
                (None, Some("died")) => false,
                _ => return None,
            };
            let end = match (won, l.killer) {
                (true, _) => RunEnd::Won,
                (false, Some(killer)) => RunEnd::Died(killer),
                (false, None) => return None,
            };
            Some(Run {
                severity: l.severity,
                role: l.role,
                end,
                depth: l.depth,
                turns: l.turns,
                seed: l.seed,
            })
        });
        match run {
            Some(run) => runs.push(run),
            None => skipped += 1,
        }
    }
    (runs, skipped)
}

/// The runs of several files, each run counted once: a run found in both a
/// history and a summary file is the same run, while a file's own repeated
/// lines are runs of their own.
pub fn merge(files: Vec<Vec<Run>>) -> Vec<Run> {
    let mut most: BTreeMap<Run, usize> = BTreeMap::new();
    for runs in files {
        let mut here: BTreeMap<Run, usize> = BTreeMap::new();
        for run in runs {
            *here.entry(run).or_default() += 1;
        }
        for (run, n) in here {
            let slot = most.entry(run).or_default();
            *slot = (*slot).max(n);
        }
    }
    most.into_iter()
        .flat_map(|(run, n)| std::iter::repeat_n(run, n))
        .collect()
}

/// The report on `runs`, headed by `title`.
pub fn render(title: &str, runs: &[Run]) -> String {
    let count = |f: &dyn Fn(&Run) -> bool| runs.iter().filter(|r| f(r)).count();
    let n = runs.len();
    let won = count(&|r| r.end == RunEnd::Won);
    let died = count(&|r| matches!(r.end, RunEnd::Died(_)));
    let timed_out = count(&|r| r.end == RunEnd::TimedOut);
    let per = n.max(1) as u64;
    let total_depth: u64 = runs.iter().map(|r| u64::from(r.depth)).sum();
    let total_turns: u64 = runs.iter().map(|r| u64::from(r.turns)).sum();
    let rate = won as u64 * 1000 / per;
    let mut out = format!(
        "{title}: {n} {}: {won} won ({}.{}%), {died} died, {timed_out} timed out; mean depth {}.{}, mean turns {}\n",
        if n == 1 { "run" } else { "runs" },
        rate / 10,
        rate % 10,
        total_depth / per,
        (total_depth * 10 / per) % 10,
        total_turns / per,
    );
    let mut by_depth = [0usize; root_cause_core::MAX_DEPTH as usize];
    for r in runs.iter().filter(|r| matches!(r.end, RunEnd::Died(_))) {
        if let Some(slot) = by_depth.get_mut(r.depth.saturating_sub(1) as usize) {
            *slot += 1;
        }
    }
    let line: Vec<String> = by_depth
        .iter()
        .enumerate()
        .map(|(i, d)| format!("{}:{d}", i + 1))
        .collect();
    let _ = writeln!(out, "  deaths by depth: {}", line.join(" "));
    let mut win_turns: Vec<u32> = runs
        .iter()
        .filter(|r| r.end == RunEnd::Won)
        .map(|r| r.turns)
        .collect();
    win_turns.sort_unstable();
    if let Some(&median) = win_turns.get(win_turns.len() / 2) {
        let _ = writeln!(out, "  turns per win: median {median}");
    }
    let mut killers: BTreeMap<&str, usize> = BTreeMap::new();
    for r in runs {
        if let RunEnd::Died(killer) = &r.end {
            *killers.entry(killer).or_default() += 1;
        }
    }
    let mut killers: Vec<(&str, usize)> = killers.into_iter().collect();
    killers.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    for (killer, deaths) in killers {
        let _ = writeln!(out, "  killed by {killer}: {deaths}");
    }
    out
}

/// The report on players' `runs`: one block per severity level and role,
/// hardest level last, the way the bot reports each role.
pub fn render_players(runs: &[Run]) -> String {
    let mut groups: BTreeMap<(std::cmp::Reverse<&str>, Option<&str>), Vec<Run>> = BTreeMap::new();
    for r in runs {
        groups
            .entry((std::cmp::Reverse(r.severity.as_str()), r.role.as_deref()))
            .or_default()
            .push(r.clone());
    }
    let mut out = String::new();
    for ((std::cmp::Reverse(severity), role), runs) in &groups {
        let title = format!(
            "Root Cause players ({severity}{})",
            role.map_or_else(String::new, |r| format!(", {r}"))
        );
        out.push_str(&render(&title, runs));
    }
    if groups.is_empty() {
        out.push_str("Root Cause players: no finished runs in these files\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two players' runs by hand: a history file and a summaries file that
    /// share one run.
    const HISTORY: &str = r#"{"date":1,"seed":"0000-0001","role":"SRE","severity":"SEV4","won":true,"depth":8,"killer":null,"turns":900,"score":5000,"replay":"x"}
{"date":2,"seed":"0000-0002","role":"SRE","severity":"SEV4","won":false,"depth":3,"killer":"Heisenbug","turns":200,"score":300,"replay":"x"}
not a run
"#;
    const SUMMARIES: &str = r#"{"rules":11,"version":"0.0.0","seed":"0000-0002","role":"SRE","severity":"SEV4","outcome":"died","depth":3,"killer":"Heisenbug","turns":200,"score":300}
{"rules":11,"version":"0.0.0","seed":"0000-0003","role":"SRE","severity":"SEV4","outcome":"died","depth":3,"killer":"Race Condition","turns":150,"score":200}
{"rules":11,"version":"0.0.0","seed":"0000-0004","role":"Backend","severity":"SEV3","outcome":"died","depth":1,"killer":"Heisenbug","turns":40,"score":10}
"#;

    /// Feature p6-balance: a report from fixture files matches the numbers
    /// counted by hand.
    #[test]
    fn a_report_from_files_matches_hand_counts() {
        let (history, skipped) = read(HISTORY);
        assert_eq!((history.len(), skipped), (2, 1));
        let (summaries, skipped) = read(SUMMARIES);
        assert_eq!((summaries.len(), skipped), (3, 0));
        let runs = merge(vec![history, summaries]);
        assert_eq!(runs.len(), 4, "seed 0000-0002 is in both files, once");
        insta::assert_snapshot!(render_players(&runs), @r"
        Root Cause players (SEV4, SRE): 3 runs: 1 won (33.3%), 2 died, 0 timed out; mean depth 4.6, mean turns 416
          deaths by depth: 1:0 2:0 3:2 4:0 5:0 6:0 7:0 8:0
          turns per win: median 900
          killed by Heisenbug: 1
          killed by Race Condition: 1
        Root Cause players (SEV3, Backend): 1 run: 0 won (0.0%), 1 died, 0 timed out; mean depth 1.0, mean turns 40
          deaths by depth: 1:1 2:0 3:0 4:0 5:0 6:0 7:0 8:0
          killed by Heisenbug: 1
        ");
    }

    /// A file's own repeated lines are separate runs.
    #[test]
    fn repeats_within_a_file_count() {
        let line = SUMMARIES.lines().next().unwrap();
        let (runs, _) = read(&format!("{line}\n{line}\n"));
        assert_eq!(merge(vec![runs]).len(), 2);
        assert_eq!(read("").0.len(), 0);
        assert!(render_players(&[]).contains("no finished runs"));
    }

    /// Feature p6-balance: players' runs and the bot's share one format,
    /// down to the title.
    #[test]
    fn players_and_the_bot_share_one_format() {
        let (runs, _) = read(SUMMARIES);
        let sre: Vec<Run> = runs.into_iter().filter(|r| r.severity == "SEV4").collect();
        let players = render_players(&sre);
        let bot = render("Root Cause sim (rules v11, SEV4, SRE), from seed 0", &sre);
        let body = |text: &str| text.split_once(": ").map(|(_, b)| b.to_string());
        assert_eq!(body(&players), body(&bot));
    }
}
