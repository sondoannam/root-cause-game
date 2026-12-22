//! The server's daily board (feature p5-leaderboard): one file a day under
//! the data folder, every entry played again from its replay before it is
//! ranked, and a name per SSH key.
//!
//! Layout under the data folder:
//! - `daily/<day>.jsonl`: that UTC day's counted runs, one JSON line each.
//! - `players/<id>/name.txt`: the name the player with that key picked.

use std::collections::{BTreeMap, HashMap};
use std::io;
use std::path::{Path, PathBuf};

use root_cause_ui::{DayBoard, Entry, Refused, RunRecord};

/// Days of boards a player can look back through, today included.
pub const DAYS_SHOWN: u64 = 7;

/// Every day's board and every player's name, shared by all connections.
#[derive(Debug)]
pub struct Leaderboard {
    dir: PathBuf,
    /// Boards read so far, by day.
    days: BTreeMap<u64, DayBoard>,
    /// Names taken, lower case, and whose they are.
    names: HashMap<String, String>,
    /// Bumped on every change, so connections know to refresh.
    version: u64,
    /// The seed a day's daily is played from.
    daily_seed: fn(u64) -> u64,
}

impl Leaderboard {
    /// The board kept in `dir`, with the names already picked there.
    pub fn open(dir: PathBuf) -> Self {
        let mut names = HashMap::new();
        if let Ok(players) = std::fs::read_dir(dir.join("players")) {
            for player in players.flatten() {
                let Ok(text) = std::fs::read_to_string(player.path().join("name.txt")) else {
                    continue;
                };
                if let (Ok(name), Some(id)) = (
                    root_cause_ui::check_name(&text),
                    player.file_name().to_str(),
                ) {
                    names.insert(name.to_lowercase(), id.to_string());
                }
            }
        }
        Self {
            dir,
            days: BTreeMap::new(),
            names,
            version: 0,
            daily_seed: root_cause_ui::daily_seed,
        }
    }

    /// Changes so far: a connection refreshes its copy when this moves.
    pub const fn version(&self) -> u64 {
        self.version
    }

    /// The name `player` picked, if they have one.
    pub fn name_of(&self, player: &str) -> Option<String> {
        let path = self.dir.join("players").join(player).join("name.txt");
        let name = root_cause_ui::check_name(&std::fs::read_to_string(path).ok()?).ok()?;
        (self.names.get(&name.to_lowercase()).map(String::as_str) == Some(player)).then_some(name)
    }

    /// Gives `name` to `player`, if it reads and nobody else has it (in any
    /// case); the answer is the name kept, or why not, for the player.
    pub fn claim_name(&mut self, player: &str, name: &str) -> Result<String, String> {
        let name = root_cause_ui::check_name(name).map_err(|why| format!("{why}."))?;
        if let Some(had) = self.name_of(player) {
            return Ok(had);
        }
        let key = name.to_lowercase();
        if self.names.get(&key).is_some_and(|owner| owner != player) {
            return Err(format!("{name} is taken; pick another."));
        }
        let path = self.dir.join("players").join(player).join("name.txt");
        if let Err(e) = crate::server::save(&path, &name) {
            eprintln!("{}: {e}", path.display());
            return Err("The server could not keep your name; try again later.".into());
        }
        self.names.insert(key, player.to_string());
        self.version += 1;
        Ok(name)
    }

    fn path(&self, day: u64) -> PathBuf {
        self.dir.join("daily").join(format!("{day}.jsonl"))
    }

    /// `day`'s board, read from its file the first time.
    fn day(&mut self, day: u64) -> &mut DayBoard {
        let path = self.path(day);
        let seed = (self.daily_seed)(day);
        self.days
            .entry(day)
            .or_insert_with(|| read_day(&path, day, seed))
    }

    /// Puts `player`'s run of `day`'s daily on the board, once it plays
    /// again from its replay to what it says; the answer is its rank from 0
    /// and how many runs the day has.
    pub fn submit(
        &mut self,
        day: u64,
        player: &str,
        run: RunRecord,
    ) -> Result<(usize, usize), Refused> {
        let name = self.name_of(player).ok_or(Refused::Unnamed)?;
        let entry = Entry::verified((self.daily_seed)(day), player.into(), name, run)?;
        let path = self.path(day);
        let board = self.day(day);
        let rank = board.add(entry)?;
        let (text, len) = (board.to_text(), board.len());
        if let Err(e) = crate::server::save(&path, &text) {
            eprintln!("{}: {e}", path.display());
        }
        self.version += 1;
        Ok((rank, len))
    }

    /// The boards to show on `today`: today's, then each earlier day of
    /// the last [`DAYS_SHOWN`] that has runs.
    pub fn shown(&mut self, today: u64) -> Vec<DayBoard> {
        let mut out = vec![self.day(today).clone()];
        for day in (today.saturating_sub(DAYS_SHOWN - 1)..today).rev() {
            let board = self.day(day);
            if !board.is_empty() {
                out.push(board.clone());
            }
        }
        out
    }
}

/// `day`'s board from `path`; none if there is no file yet.
fn read_day(path: &Path, day: u64, seed: u64) -> DayBoard {
    match std::fs::read_to_string(path) {
        Ok(text) => {
            let (board, skipped) = DayBoard::parse(day, seed, &text);
            if skipped > 0 {
                eprintln!(
                    "{}: {skipped} entries did not check out and are left off",
                    path.display()
                );
            }
            board
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => DayBoard::new(day),
        Err(e) => {
            eprintln!("{}: {e}", path.display());
            DayBoard::new(day)
        }
    }
}

#[cfg(test)]
impl Leaderboard {
    /// The same board with each day's daily played from `seed`.
    pub(crate) fn with_seeds(mut self, seed: fn(u64) -> u64) -> Self {
        self.daily_seed = seed;
        self
    }
}

#[cfg(test)]
mod tests {
    use root_cause_core::Replay;

    use super::*;

    const SRE: &str = include_str!("../../sim/golden/0000-0003-sre.rcr");

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rc-board-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    /// The golden SRE run as a counted daily, the golden seed standing in
    /// for every day's.
    fn sre_run(date: u64) -> RunRecord {
        let game = Replay::parse(SRE).unwrap().play_out().unwrap();
        let mut run = RunRecord::of(&game, date).unwrap();
        run.daily = true;
        run
    }

    #[test]
    fn names_are_one_a_key_and_one_a_name() {
        let dir = dir("names");
        let mut board = Leaderboard::open(dir.clone());
        assert_eq!(board.claim_name("a", "ana"), Ok("ana".into()));
        assert!(board.claim_name("b", "ANA").unwrap_err().contains("taken"));
        assert!(board.claim_name("b", "a-b").is_err());
        assert_eq!(board.claim_name("b", "bob"), Ok("bob".into()));
        assert_eq!(board.claim_name("a", "other"), Ok("ana".into()), "kept");
        // A restart reads them back.
        let mut again = Leaderboard::open(dir.clone());
        assert_eq!(again.name_of("b").as_deref(), Some("bob"));
        assert!(again.claim_name("c", "Bob").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn runs_are_checked_ranked_and_kept() {
        let dir = dir("runs");
        let mut board = Leaderboard::open(dir.clone()).with_seeds(|_| 3);
        assert_eq!(
            board.submit(9, "a", sre_run(9 * 86_400)),
            Err(Refused::Unnamed)
        );
        board.claim_name("a", "ana").unwrap();
        board.claim_name("b", "bob").unwrap();
        let v = board.version();
        assert_eq!(board.submit(9, "a", sre_run(9 * 86_400 + 50)), Ok((0, 1)));
        assert!(board.version() > v);
        assert_eq!(board.submit(9, "b", sre_run(9 * 86_400 + 10)), Ok((0, 2)));
        assert_eq!(
            board.submit(9, "a", sre_run(9 * 86_400 + 60)),
            Err(Refused::Already)
        );
        let mut forged = sre_run(9 * 86_400 + 70);
        forged.score = 1_000_000;
        board.claim_name("c", "cyd").unwrap();
        assert_eq!(board.submit(9, "c", forged), Err(Refused::Mismatch));
        // Today first, then the earlier days with runs.
        let shown = board.shown(11);
        assert_eq!(shown.iter().map(|b| b.day).collect::<Vec<_>>(), [11, 9]);
        // A restart reads the day back, checked again.
        let mut again = Leaderboard::open(dir.clone()).with_seeds(|_| 3);
        let names: Vec<String> = again.shown(9)[0]
            .ranked()
            .iter()
            .map(|e| e.name.clone())
            .collect();
        assert_eq!(names, ["bob", "ana"]);
        // Under another day's seed, the same file checks out to nothing.
        let mut other = Leaderboard::open(dir.clone()).with_seeds(|_| 4);
        assert!(other.shown(9)[0].is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
