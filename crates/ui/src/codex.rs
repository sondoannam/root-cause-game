//! "Documentation": a page per bug and item, opened the first time the
//! player sees one (feature p5-codex). What is opened is kept between
//! sessions, one page id a line; nothing in it changes the game.

use std::collections::BTreeSet;

use root_cause_core::{Game, ItemKind, Kind, PackageKind};

/// A page of the codex.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    /// A bug.
    Bug(Kind),
    /// A tool, a piece of gear or a known package.
    Item(ItemKind),
}

/// The bugs with a page, in the order they turn up in a run.
pub const BUGS: [Kind; 27] = [
    Kind::InfiniteLoop,
    Kind::NullPointer,
    Kind::MemoryLeak,
    Kind::Heisenbug,
    Kind::OffByOne,
    Kind::FlakyTest,
    Kind::RaceCondition,
    Kind::Deadlock,
    Kind::ForkBomb,
    Kind::ZombieProcess,
    Kind::StackOverflow,
    Kind::Timeout,
    Kind::MergeConflict,
    Kind::PriorityInversion,
    Kind::Spinlock,
    Kind::BufferOverflow,
    Kind::KernelPanic,
    Kind::Daemon,
    Kind::CachePoisoning,
    Kind::GarbageCollector,
    Kind::ThunderingHerd,
    Kind::LoadBalancer,
    Kind::Regression,
    Kind::SpaghettiCode,
    Kind::BitRot,
    Kind::LegacyCode,
    Kind::RootCause,
];

impl Page {
    /// Every page: the bugs, then the items in their usual order.
    pub fn all() -> Vec<Page> {
        BUGS.into_iter()
            .map(Page::Bug)
            .chain(ItemKind::ALL.into_iter().map(Page::Item))
            .collect()
    }

    /// A name that stays the same between versions, for the saved file.
    pub fn id(self) -> String {
        match self {
            Page::Bug(kind) => format!("bug:{}", kind.name()),
            Page::Item(ItemKind::Package(p)) => format!("package:{}", p.name()),
            Page::Item(item) => format!("item:{}", item.name()),
        }
    }

    /// The page's title.
    pub fn title(self) -> String {
        match self {
            Page::Bug(kind) => kind.name().to_string(),
            Page::Item(ItemKind::Package(p)) => format!("{} (package)", p.name()),
            Page::Item(item) => item.name().to_string(),
        }
    }

    /// What it does, and how to deal with it.
    pub fn text(self) -> String {
        match self {
            Page::Bug(kind) => bug_text(kind).to_string(),
            Page::Item(ItemKind::Package(p)) => format!(
                "Installed, it works on you; thrown, on everyone within a tile of where it \
                 breaks. It {}. {}",
                p.description().trim_start_matches("malicious: "),
                if p.is_malicious() {
                    "Malicious: throw it at bugs rather than install it."
                } else {
                    "Each run gives packages new names; a rubber duck, a linter or \
                     installing one tells you which is which."
                }
            ),
            Page::Item(item) => format!("{}.", capitalize(item.description())),
        }
    }
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

/// What a bug does, and how to deal with it.
const fn bug_text(kind: Kind) -> &'static str {
    match kind {
        Kind::InfiniteLoop => {
            "Walks the edge of its room, one tile a turn, and hits whatever stands on its \
             next tile, bugs included. Step out of its path, or lead other bugs into it."
        }
        Kind::NullPointer => {
            "Charges for a few turns, then blinks next to you, or somewhere it can see. \
             The blink is shown a turn ahead: be somewhere else, or hit it as it lands."
        }
        Kind::MemoryLeak => {
            "Slow, but fills the tiles round it with leaked blocks that close corridors. \
             Killing the leak frees every block: go for it early."
        }
        Kind::Heisenbug => {
            "Moves only while you can't see it, and freezes the moment it comes into \
             view. Keep it in sight while you close in."
        }
        Kind::OffByOne => {
            "Always hits the tile two steps away in a line, never the one next to it. \
             Stand next to it, or diagonal, and corner it to land your blows."
        }
        Kind::FlakyTest => {
            "There half the time: while it isn't, it can't hit or be hit. Wait for it to \
             be solid, then strike."
        }
        Kind::RaceCondition => {
            "Twins that chase together. Kill one and the other runs twice as fast for \
             the rest of the depth: kill them together, or the weaker one last."
        }
        Kind::Deadlock => {
            "A pair that chases hard, but freezes while the two stand side by side. Lead \
             them into a corridor and they lock up behind each other."
        }
        Kind::ForkBomb => {
            "Sits still and copies itself every few turns; the tile it will fill is \
             marked a turn ahead. Weak: kill it before it spreads."
        }
        Kind::ZombieProcess => {
            "Gets back up a few turns after it dies, unless you reap it (r) from its \
             tile or next to it. Standing on it keeps it down too."
        }
        Kind::StackOverflow => {
            "Every blow it takes stacks a frame; the fourth overflows onto everything \
             next to it. Throw things at it, or step away before the last frame."
        }
        Kind::Timeout => {
            "Counts down while it chases, then hits everything within two tiles. The \
             turn before is shown: be out of reach when it reaches zero."
        }
        Kind::MergeConflict => {
            "Copies each of your steps the other way round. Use walls to stop it, or \
             walk it into fire."
        }
        Kind::PriorityInversion => {
            "Hits hard, but acts only on turns you hit something else. Fight it alone \
             and it never moves."
        }
        Kind::Spinlock => {
            "Next to it, a step after a step fails: it holds you for a turn. Waiting or \
             hitting something frees your next step."
        }
        Kind::BufferOverflow => {
            "Its blows carry on to whoever stands behind the target. Don't line up with \
             other bugs, or with it."
        }
        Kind::KernelPanic => {
            "Below half health it panics, and a turn later hits everything it can see. \
             Finish it in one go, or get out of its sight."
        }
        Kind::Daemon => {
            "Unseen until it is next to you, it walks to the last noise it heard. Move \
             quietly, or make noise somewhere else."
        }
        Kind::CachePoisoning => {
            "Turns items you know back into unknown packages, some of them malicious. \
             Pick up what you need before it gets there."
        }
        Kind::GarbageCollector => {
            "Eats items, leaked blocks and defunct zombies; next to you it backs away and \
             fights only when cornered. Guard your loot."
        }
        Kind::ThunderingHerd => {
            "Three weak ones that sleep side by side: wake one, by noise or a blow, and \
             all three wake. Sneak past, or be ready."
        }
        Kind::LoadBalancer => {
            "Damage it takes is shared with every bug within two tiles. Catch it alone."
        }
        Kind::Regression => {
            "When it dies, the last bug you killed on this depth comes back. Kill it \
             first."
        }
        Kind::SpaghettiCode => {
            "Tangles the floor it leaves; a tangle takes two turns to step onto, for \
             everyone but it. Don't chase it through its own mess."
        }
        Kind::BitRot => {
            "Walls next to where it walks rot into legacy floor. Its rot opens new ways \
             through, for you and for bugs."
        }
        Kind::LegacyCode => {
            "Nothing kills it: blows and fire do nothing. It is slow, so walk round it, \
             or remove it with a refactor."
        }
        Kind::RootCause => {
            "The last depth. It sends symptoms, then stands exposed for a while: hit it \
             then to fix it a step. Three fixes win the run."
        }
        Kind::Player | Kind::LeakedBlock => "",
    }
}

/// The pages a player has opened.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Codex {
    opened: BTreeSet<String>,
}

impl Codex {
    /// Reads codex text: one page id a line. Lines this version has no page
    /// for are kept, so a newer version's pages survive an older one.
    pub fn parse(text: &str) -> Self {
        Self {
            opened: text
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(String::from)
                .collect(),
        }
    }

    /// The codex as text, one page id a line.
    pub fn to_text(&self) -> String {
        self.opened.iter().map(|id| format!("{id}\n")).collect()
    }

    /// Whether `page` has been opened.
    pub fn is_open(&self, page: Page) -> bool {
        self.opened.contains(&page.id())
    }

    /// How many of the pages are open.
    pub fn open_count(&self) -> usize {
        Page::all().into_iter().filter(|p| self.is_open(*p)).count()
    }

    /// Opens every page `game` shows right now: bugs in sight, items in
    /// sight or carried, and packages whose kind is known. Whether any
    /// page was new.
    pub fn see(&mut self, game: &Game) -> bool {
        let mut new = false;
        let mut open = |page: Page| new |= self.opened.insert(page.id());
        for (id, entity) in game.entities() {
            if BUGS.contains(&entity.kind) && game.shows(id) {
                open(Page::Bug(entity.kind));
            }
        }
        let visible = game.visible();
        let items = game
            .items()
            .filter(|(at, _)| visible.is_visible(*at))
            .map(|(_, item)| item)
            .chain(game.inventory().iter().copied())
            .chain(game.tool())
            .chain(game.wear());
        for item in items {
            if !matches!(item, ItemKind::Package(_)) {
                open(Page::Item(item));
            }
        }
        for kind in PackageKind::ALL {
            if game.is_identified(kind) {
                open(Page::Item(ItemKind::Package(kind)));
            }
        }
        new
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_has_words_and_its_own_id() {
        let pages = Page::all();
        let ids: BTreeSet<String> = pages.iter().map(|p| p.id()).collect();
        assert_eq!(ids.len(), pages.len());
        assert_eq!(pages.len(), BUGS.len() + ItemKind::ALL.len());
        for page in pages {
            let text = page.text();
            assert!(text.len() > 10, "{page:?}");
            assert!(text.ends_with('.'), "{page:?}: {text}");
        }
    }

    #[test]
    fn text_round_trip_keeps_unknown_pages() {
        let mut codex = Codex::default();
        codex.opened.insert(Page::Bug(Kind::Heisenbug).id());
        codex.opened.insert("bug:From A Newer Version".into());
        let back = Codex::parse(&codex.to_text());
        assert_eq!(back, codex);
        assert!(back.is_open(Page::Bug(Kind::Heisenbug)));
        assert!(!back.is_open(Page::Bug(Kind::Daemon)));
        assert_eq!(back.open_count(), 1);
    }

    #[test]
    fn seeing_opens_pages() {
        let mut game = Game::new_run_as(4, root_cause_core::Role::Sre);
        let mut codex = Codex::default();
        assert!(codex.see(&game), "the kit is items");
        assert!(codex.is_open(Page::Item(ItemKind::FireExtinguisher)));
        assert!(codex.is_open(Page::Item(ItemKind::Runbook)));
        assert!(!codex.see(&game), "nothing new");
        assert!(!BUGS.iter().any(|k| codex.is_open(Page::Bug(*k))));
        // Bugs open as they come into sight: a recorded bot run, a step at
        // a time.
        let replay =
            root_cause_core::Replay::parse(include_str!("../../sim/golden/0000-0007-none.rcr"))
                .unwrap();
        game = replay.start().unwrap();
        for action in &replay.actions {
            game.apply(*action);
            codex.see(&game);
        }
        let bugs = BUGS
            .iter()
            .filter(|k| codex.is_open(Page::Bug(**k)))
            .count();
        assert!(bugs >= 5, "a run down to depth 8 meets many bugs: {bugs}");
        assert!(
            codex.is_open(Page::Bug(Kind::Spinlock)),
            "the one that killed it"
        );
    }
}
