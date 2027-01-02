//! One game per SSH connection.
//!
//! Every connection gets its own [`Connection`] handler, so no game state is
//! shared between players. The screen is redrawn after input or a resize,
//! and on a timer while an effect plays. Every frame's bytes go through one
//! queue to one writer task, in the order they were drawn, so the last frame
//! always precedes the close.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ratatui::crossterm::cursor::{Hide, Show};
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::{EnterAlternateScreen, LeaveAlternateScreen};
use ratatui::layout::{Position, Rect, Size};
use ratatui::{Terminal, TerminalOptions, Viewport};
use root_cause_ui::{ColorMode, Flow, FrameRate, GameView, Palette, Play, SSH_FRAME_BUDGET};
use russh::server::{Auth, Handler, Msg, Server, Session};
use russh::{Channel, ChannelId, Pty};
use russh::{MethodKind, MethodSet};
use tokio::sync::mpsc;

use crate::backend::RemoteBackend;
use crate::input::{Decoder, Input, MOUSE_OFF, MOUSE_ON};
use crate::leaderboard::Leaderboard;

/// A random seed with a code, for a new run.
fn fresh_seed() -> u64 {
    root_cause_core::seed::from_entropy(rand::random())
}

/// Accepts connections and gives each one a fresh game.
#[derive(Clone, Debug)]
pub struct GameServer {
    seed: Option<u64>,
    data: Option<PathBuf>,
    board: Option<Arc<Mutex<Leaderboard>>>,
}

impl GameServer {
    /// Every connection plays a run with `seed`, or a fresh random seed each
    /// when `None`.
    pub const fn new(seed: Option<u64>) -> Self {
        Self {
            seed,
            data: None,
            board: None,
        }
    }

    /// Keeps each player's runs in `dir`, by their SSH key: a player who
    /// connects with a key finds their history again next time. Without
    /// it, or without a key, runs last for the connection. The daily board
    /// is kept there too.
    #[must_use]
    pub fn with_data(mut self, dir: PathBuf) -> Self {
        self.board = Some(Arc::new(Mutex::new(Leaderboard::open(dir.clone()))));
        self.data = Some(dir);
        self
    }

    /// The daily board, where the server keeps one.
    pub fn board(&self) -> Option<Arc<Mutex<Leaderboard>>> {
        self.board.clone()
    }
}

/// The wall clock, in seconds since 1970.
fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// A name for the player with `key`, safe as a folder name: its SHA-256
/// fingerprint in URL-safe base 64.
pub fn player_id(key: &russh::keys::PublicKey) -> String {
    let fingerprint = key.fingerprint(russh::keys::HashAlg::Sha256).to_string();
    fingerprint
        .trim_start_matches("SHA256:")
        .chars()
        .map(|c| match c {
            '/' => '_',
            '+' => '-',
            c => c,
        })
        .collect()
}

/// Writes `text` to `path` through a file beside it, making its folder.
pub(crate) fn save(path: &Path, text: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut part = path.as_os_str().to_owned();
    part.push(".part");
    std::fs::write(&part, text)?;
    std::fs::rename(&part, path)
}

impl Server for GameServer {
    type Handler = Connection;

    fn new_client(&mut self, _peer: Option<std::net::SocketAddr>) -> Connection {
        let mut conn = Connection::new(self.seed.unwrap_or_else(fresh_seed));
        conn.data.clone_from(&self.data);
        if let Some(board) = &self.board {
            let mut s = lock(&conn.screen);
            s.board = Some(Arc::clone(board));
            // Until a key says who it is, a player's dailies count for nothing.
            s.play.set_seat(root_cause_ui::Seat::Guest);
        }
        conn
    }

    fn handle_session_error(&mut self, error: russh::Error) {
        eprintln!("ssh session ended with an error: {error}");
    }
}

/// Bytes Ratatui writes, held until the handler sends them on the channel.
#[derive(Clone, Debug, Default)]
struct Outbox(Arc<Mutex<Vec<u8>>>);

impl Outbox {
    fn take(&self) -> Vec<u8> {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

impl Write for Outbox {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

type SshTerminal = Terminal<RemoteBackend<Outbox>>;

/// Largest terminal a client may ask for. Anyone can connect without an
/// account, so the size a client sends must not decide how much memory the
/// shared server allocates (two Ratatui buffers of cols x rows cells).
const MAX_COLS: u16 = 400;
/// See [`MAX_COLS`].
const MAX_ROWS: u16 = 200;

fn clamp_dimension(requested: u32, max: u16) -> u16 {
    u16::try_from(requested).map_or(max, |v| v.min(max))
}

/// What the writer task sends on the channel, in the order it was queued.
#[derive(Debug)]
enum Out {
    /// Terminal bytes.
    Data(Vec<u8>),
    /// Exit status 0, end of file, close.
    Close,
}

/// The game and its screen. Shared between the handler, which draws after
/// input, and the animator, which draws effect frames on a timer; whoever
/// holds the lock draws and queues the bytes, so frames leave in the order
/// they were diffed.
struct Screen {
    play: Play,
    palette: Palette,
    outbox: Outbox,
    terminal: Option<SshTerminal>,
    /// The channel writer, once the shell has started.
    out: Option<mpsc::UnboundedSender<Out>>,
    /// Whether an animator task is running.
    animating: bool,
    /// Bytes queued for the writer and not sent yet.
    queued: Arc<AtomicUsize>,
    /// When the writer last caught up (nothing queued), in milliseconds
    /// from `start`.
    drained: Arc<AtomicU64>,
    /// Most bytes that may wait for a client: past this it is not reading,
    /// and the connection is closed rather than grow without end.
    backlog_limit: usize,
    /// The effect clock's zero.
    start: Instant,
    /// Where this player's runs are kept, once they connected with a key.
    history_file: Option<PathBuf>,
    /// The daily board, where the server keeps one.
    board: Option<Arc<Mutex<Leaderboard>>>,
    /// Who the player is, once they connected with a key.
    player: Option<String>,
    /// The board's version and the day the player's copy was made at.
    board_seen: Option<(u64, u64)>,
    /// The wall clock, in seconds since 1970: [`now_secs`] but in tests.
    clock: fn() -> u64,
}

impl Screen {
    fn now_ms(&self) -> u64 {
        u64::try_from(self.start.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    /// Draws the current frame and queues its bytes; returns how many.
    /// Does nothing before the shell starts.
    fn draw(&mut self) -> io::Result<usize> {
        if self.terminal.is_none() || self.out.is_none() {
            return Ok(0);
        }
        let now = u64::try_from(self.start.elapsed().as_millis()).unwrap_or(u64::MAX);
        let wall = (self.clock)();
        self.play.set_now(wall);
        self.play.tick(now);
        if let Some(replay) = self.play.take_finished_run(wall) {
            self.submit_daily(&replay.to_text());
        }
        self.answer_name();
        self.refresh_boards();
        if let Some(text) = self.play.take_history_change()
            && let Some(path) = &self.history_file
            && let Err(e) = save(path, &text)
        {
            eprintln!("{}: {e}", path.display());
        }
        if let Some(text) = self.play.take_codex_change()
            && let Some(path) = &self.history_file
        {
            let path = path.with_file_name("codex.txt");
            if let Err(e) = save(&path, &text) {
                eprintln!("{}: {e}", path.display());
            }
        }
        // A client that has had frames waiting this long can't keep up with
        // the close-up: show it the whole floor, which changes fewer cells
        // a move (once; `z` brings the close-up back).
        if self.queued.load(Ordering::Relaxed) > 0
            && now.saturating_sub(self.drained.load(Ordering::Relaxed)) > SLOW_LINK_MS
        {
            self.play.prefer_overview();
        }
        let (Some(terminal), Some(out)) = (&mut self.terminal, &self.out) else {
            return Ok(0);
        };
        let (play, palette) = (&self.play, self.palette);
        terminal.draw(|f| {
            let view = GameView::of(play, palette);
            f.render_widget(view, f.area());
        })?;
        let bytes = self.outbox.take();
        let len = bytes.len();
        if self.queued.load(Ordering::Relaxed) + len > self.backlog_limit {
            // The client has stopped reading. Dropping a frame would leave
            // its screen out of step with ours, so stop drawing for it and
            // let the writer send what is queued, then close.
            self.out = None;
            self.terminal = None;
            return Ok(len);
        }
        if !bytes.is_empty() {
            self.queued.fetch_add(len, Ordering::Relaxed);
            // The writer only stops when the connection is going away.
            let _ = out.send(Out::Data(bytes));
        }
        Ok(len)
    }
}

impl Screen {
    /// Puts the run just finished on the board, if it was the player's
    /// counted daily, and tells them where it stands.
    fn submit_daily(&mut self, replay: &str) {
        let (Some(board), Some(player)) = (&self.board, &self.player) else {
            return;
        };
        let Some(daily) = self.play.daily().filter(|d| !d.practice) else {
            return;
        };
        // The history's newest run, if it is the one that just ended.
        let Some(run) = self
            .play
            .history()
            .nth_newest(0)
            .filter(|r| r.replay == replay)
            .cloned()
        else {
            return;
        };
        let answer = lock_board(board).submit(daily.day, player, run);
        self.play.note(match answer {
            Ok((rank, of)) => format!(
                "Your daily is #{} of {of} on the board; b on the title shows it.",
                rank + 1
            ),
            Err(why) => format!("Your daily is not on the board: {why}."),
        });
    }

    /// Answers a name the player typed for the board.
    fn answer_name(&mut self) {
        let Some(name) = self.play.take_name_wanted() else {
            return;
        };
        let answer = match (&self.board, &self.player) {
            (Some(board), Some(player)) => lock_board(board).claim_name(player, &name),
            _ => Err("Connect with an SSH key to pick a name.".into()),
        };
        self.play.answer_name(answer);
    }

    /// Gives the player a fresh copy of the boards when they changed, or
    /// the day did.
    fn refresh_boards(&mut self) {
        let Some(board) = &self.board else { return };
        let today = (self.clock)() / root_cause_core::seed::DAY_SECS;
        let mut board = lock_board(board);
        let seen = (board.version(), today);
        if self.board_seen != Some(seen) {
            self.play.set_boards(board.shown(today));
            self.board_seen = Some(seen);
        }
    }
}

/// Locks the board, carrying on if a panic poisoned it.
fn lock_board(board: &Mutex<Leaderboard>) -> std::sync::MutexGuard<'_, Leaderboard> {
    board.lock().unwrap_or_else(|e| e.into_inner())
}

/// Locks `screen`, carrying on if a panic poisoned it.
fn lock(screen: &Mutex<Screen>) -> std::sync::MutexGuard<'_, Screen> {
    screen.lock().unwrap_or_else(|e| e.into_inner())
}

/// Redraws `screen` once per SSH frame while effects play, then stops.
/// An effect frame over `budget` bytes ([`SSH_FRAME_BUDGET`] outside tests)
/// cuts the effects short, and the next frame shows the map without them.
async fn animate(screen: Arc<Mutex<Screen>>, budget: usize) {
    loop {
        let interval = lock(&screen).play.effects().rate().interval_ms();
        tokio::time::sleep(Duration::from_millis(interval)).await;
        let mut s = lock(&screen);
        let now = s.now_ms();
        s.play.tick(now);
        if !s.play.is_animating() {
            // One last frame without the effect, then rest. Deciding under
            // the lock means a key press that starts a new effect after this
            // sees `animating` false and starts a new animator.
            let _ = s.draw();
            s.animating = false;
            return;
        }
        match s.draw() {
            Ok(bytes) if bytes > budget => s.play.effects_mut().cut_short(),
            Ok(_) => {}
            Err(_) => {
                s.animating = false;
                return;
            }
        }
    }
}

/// How long a client may have frames waiting, without the writer catching
/// up, before its link counts as slow (decision 0008).
const SLOW_LINK_MS: u64 = 2000;

/// Most bytes queued for one client (see `Screen::backlog_limit`): about
/// thirty full truecolor redraws of a large screen.
const BACKLOG_LIMIT: usize = 4 * 1024 * 1024;

/// The state of one connection.
pub struct Connection {
    screen: Arc<Mutex<Screen>>,
    input: Decoder,
    channel: Option<ChannelId>,
    shell: bool,
    /// Where players' runs are kept, if anywhere.
    data: Option<PathBuf>,
}

impl std::fmt::Debug for Connection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Connection")
            .field("channel", &self.channel)
            .finish_non_exhaustive()
    }
}

impl Connection {
    fn new(seed: u64) -> Self {
        let mut play = Play::titled(seed);
        play.set_now(now_secs());
        play.effects_mut().set_rate(FrameRate::SSH);
        Self {
            screen: Arc::new(Mutex::new(Screen {
                play,
                palette: Palette::new(ColorMode::Ansi256),
                outbox: Outbox::default(),
                terminal: None,
                out: None,
                animating: false,
                queued: Arc::default(),
                drained: Arc::default(),
                backlog_limit: BACKLOG_LIMIT,
                start: Instant::now(),
                history_file: None,
                board: None,
                player: None,
                board_seen: None,
                clock: now_secs,
            })),
            input: Decoder::default(),
            channel: None,
            shell: false,
            data: None,
        }
    }

    /// Loads the history of the player with `key` and keeps their runs
    /// from now on, when the server keeps any.
    fn identify(&self, key: &russh::keys::PublicKey) {
        let Some(dir) = &self.data else { return };
        let id = player_id(key);
        let path = dir.join("players").join(&id).join("history.jsonl");
        let mut s = lock(&self.screen);
        if let Some(board) = &s.board {
            let seat = match lock_board(board).name_of(&id) {
                Some(name) => root_cause_ui::Seat::Named(name),
                None => root_cause_ui::Seat::Unnamed,
            };
            s.play.set_seat(seat);
        }
        s.player = Some(id);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
            Err(e) => {
                eprintln!("{}: {e}", path.display());
                s.play
                    .note("Your past runs could not be read; runs are not kept this time.".into());
                return;
            }
        };
        let (history, skipped) = root_cause_ui::History::parse(&text);
        s.play.set_history(history);
        let codex = path.with_file_name("codex.txt");
        if let Ok(text) = std::fs::read_to_string(&codex) {
            s.play.set_codex(root_cause_ui::Codex::parse(&text));
        }
        if skipped > 0 {
            eprintln!("{}: {skipped} lines did not read", path.display());
            s.play.note(format!(
                "{skipped} of your past runs did not read; runs are not kept this time."
            ));
            return;
        }
        s.history_file = Some(path);
    }

    /// Draws now, and keeps drawing on a timer while effects play.
    fn draw(&self) -> Result<(), russh::Error> {
        let mut s = lock(&self.screen);
        s.draw()?;
        if s.play.is_animating() && !s.animating && s.out.is_some() {
            s.animating = true;
            tokio::spawn(animate(Arc::clone(&self.screen), SSH_FRAME_BUDGET));
        }
        Ok(())
    }

    fn resize(&self, cols: u32, rows: u32) -> Result<(), russh::Error> {
        let (cols, rows) = (
            clamp_dimension(cols, MAX_COLS),
            clamp_dimension(rows, MAX_ROWS),
        );
        if let Some(terminal) = &mut lock(&self.screen).terminal {
            terminal.backend_mut().set_size(Size::new(cols, rows));
            terminal.resize(Rect::new(0, 0, cols, rows))?;
        }
        Ok(())
    }

    /// Starts the task that sends everything queued for `channel`, in order.
    fn start_writer(&self, channel: ChannelId, session: &Session) {
        let handle = session.handle();
        let (tx, mut rx) = mpsc::unbounded_channel();
        let (queued, drained, start) = {
            let mut s = lock(&self.screen);
            s.out = Some(tx);
            (Arc::clone(&s.queued), Arc::clone(&s.drained), s.start)
        };
        tokio::spawn(async move {
            while let Some(out) = rx.recv().await {
                match out {
                    Out::Data(bytes) => {
                        let len = bytes.len();
                        if handle.data(channel, bytes).await.is_err() {
                            return;
                        }
                        if queued.fetch_sub(len, Ordering::Relaxed) == len {
                            let ms = u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
                            drained.store(ms, Ordering::Relaxed);
                        }
                    }
                    Out::Close => break,
                }
            }
            // Asked to close, or the screen gave up on a client that stopped
            // reading and dropped its end of the queue.
            let _ = handle.exit_status_request(channel, 0).await;
            let _ = handle.eof(channel).await;
            let _ = handle.close(channel).await;
        });
    }

    fn quit(&self) -> Result<(), russh::Error> {
        let mut s = lock(&self.screen);
        if let Some(mut terminal) = s.terminal.take() {
            let out = terminal.backend_mut().writer_mut();
            out.write_all(MOUSE_OFF)?;
            execute!(out, Show, LeaveAlternateScreen)?;
        }
        let bytes = s.outbox.take();
        if let Some(out) = s.out.take() {
            let _ = out.send(Out::Data(bytes));
            let _ = out.send(Out::Close);
        }
        Ok(())
    }
}

impl Handler for Connection {
    type Error = russh::Error;

    // A public game server: anyone may play, no account needed. "none" is
    // turned down only so that a client with a key offers it: the key is
    // how the server knows a player again. A client without one gets in by
    // keyboard-interactive with nothing to type.
    async fn auth_none(&mut self, _user: &str) -> Result<Auth, Self::Error> {
        Ok(Auth::Reject {
            proceed_with_methods: Some(MethodSet::from(
                &[MethodKind::PublicKey, MethodKind::KeyboardInteractive][..],
            )),
            partial_success: false,
        })
    }

    async fn auth_publickey(
        &mut self,
        _user: &str,
        key: russh::server::VerifiedPublicKey<'_>,
    ) -> Result<Auth, Self::Error> {
        self.identify(key.public_key);
        Ok(Auth::Accept)
    }

    async fn auth_keyboard_interactive<'a>(
        &'a mut self,
        _user: &str,
        _submethods: &str,
        _response: Option<russh::server::Response<'a>>,
    ) -> Result<Auth, Self::Error> {
        Ok(Auth::Accept)
    }

    async fn channel_open_session(
        &mut self,
        channel: Channel<Msg>,
        reply: russh::server::ChannelOpenHandle,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        if self.channel.is_some() {
            // One game per connection.
            return Ok(());
        }
        let options = TerminalOptions {
            viewport: Viewport::Fixed(Rect::default()),
        };
        {
            let mut screen = lock(&self.screen);
            let backend = RemoteBackend::new(screen.outbox.clone(), Size::default());
            screen.terminal = Some(Terminal::with_options(backend, options)?);
        }
        self.channel = Some(channel.id());
        reply.accept().await;
        Ok(())
    }

    async fn pty_request(
        &mut self,
        channel: ChannelId,
        term: &str,
        cols: u32,
        rows: u32,
        _pix_width: u32,
        _pix_height: u32,
        _modes: &[(Pty, u32)],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        lock(&self.screen).palette = Palette::new(ColorMode::detect(None, Some(term)));
        self.resize(cols, rows)?;
        session.channel_success(channel)?;
        Ok(())
    }

    async fn env_request(
        &mut self,
        channel: ChannelId,
        name: &str,
        value: &str,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        if name == "COLORTERM" {
            lock(&self.screen).palette = Palette::new(ColorMode::detect(Some(value), None));
        }
        session.channel_success(channel)?;
        Ok(())
    }

    async fn shell_request(
        &mut self,
        channel: ChannelId,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        // One shell per connection: a second writer could send frames out
        // of order with the first.
        if self.shell {
            session.channel_failure(channel)?;
            return Ok(());
        }
        self.shell = true;
        if let Some(terminal) = &mut lock(&self.screen).terminal {
            let out = terminal.backend_mut().writer_mut();
            execute!(out, EnterAlternateScreen, Hide)?;
            out.write_all(MOUSE_ON)?;
        }
        session.channel_success(channel)?;
        self.start_writer(channel, session);
        self.draw()
    }

    async fn window_change_request(
        &mut self,
        _channel: ChannelId,
        cols: u32,
        rows: u32,
        _pix_width: u32,
        _pix_height: u32,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        self.resize(cols, rows)?;
        self.draw()
    }

    async fn data(
        &mut self,
        _channel: ChannelId,
        data: &[u8],
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        for input in self.input.feed(data) {
            let mut s = lock(&self.screen);
            // The date may have changed since the last frame: a Daily
            // picked just after midnight is the new day's.
            let now = (s.clock)();
            s.play.set_now(now);
            let flow = match input {
                Input::Key(key) => {
                    // The clock lets the end of a run tell a fresh key from
                    // the repeats of a held one, which SSH cannot mark.
                    let ms = s.now_ms();
                    s.play.set_clock_ms(ms);
                    s.play.key(key, fresh_seed)
                }
                Input::Mouse(mouse) => {
                    let Some(area) = s.terminal.as_ref().and_then(|t| t.size().ok()) else {
                        continue;
                    };
                    s.play.mouse(mouse, Rect::from((Position::ORIGIN, area)))
                }
            };
            drop(s);
            if flow == Flow::Quit {
                return self.quit();
            }
        }
        self.draw()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use root_cause_ui::Effect;

    /// A connection whose shell has started at `cols` x `rows`, and what it
    /// sends.
    fn started(cols: u32, rows: u32) -> (Connection, mpsc::UnboundedReceiver<Out>) {
        let conn = Connection::new(42);
        {
            // Past the title, the role picker and the offer of staging, into
            // a run.
            let mut s = lock(&conn.screen);
            s.play.key(root_cause_ui::Key::Char('n'), || 0);
            s.play.key(root_cause_ui::Key::Char('1'), || 0);
            if matches!(s.play.mode(), root_cause_ui::Mode::OfferStaging { .. }) {
                s.play.key(root_cause_ui::Key::Char('s'), || 0);
            }
        }
        let rx = shell(&conn, cols, rows);
        (conn, rx)
    }

    /// Starts `conn`'s shell at `cols` x `rows`; returns what it sends.
    fn shell(conn: &Connection, cols: u32, rows: u32) -> mpsc::UnboundedReceiver<Out> {
        let (tx, rx) = mpsc::unbounded_channel();
        {
            let mut s = lock(&conn.screen);
            let backend = RemoteBackend::new(s.outbox.clone(), Size::default());
            let options = TerminalOptions {
                viewport: Viewport::Fixed(Rect::default()),
            };
            s.terminal = Some(Terminal::with_options(backend, options).unwrap());
            s.out = Some(tx);
            s.palette = Palette::new(ColorMode::TrueColor);
        }
        conn.resize(cols, rows).unwrap();
        rx
    }

    /// A day whose daily a Frontend who only waits loses within a few
    /// turns, and an hour into it.
    const BOARD_DAY: u64 = 20_427;
    fn board_clock() -> u64 {
        BOARD_DAY * root_cause_core::seed::DAY_SECS + 3_600
    }

    /// Types `text` into the session.
    fn type_in(s: &mut Screen, text: &str) {
        for c in text.chars() {
            s.play.key(root_cause_ui::Key::Char(c), || 0);
        }
    }

    /// Plays the day's daily as a Frontend who only waits, to the end, and
    /// hands the run over; returns what the log said last.
    fn wait_out_the_daily(s: &mut Screen) -> String {
        s.play.key(root_cause_ui::Key::Char('1'), || 0);
        assert_eq!(s.play.daily().map(|d| d.day), Some(BOARD_DAY));
        for _ in 0..3_000 {
            if s.play.game().is_over() {
                break;
            }
            s.play.key(root_cause_ui::Key::Char('.'), || 0);
        }
        assert!(s.play.game().is_over());
        s.draw().unwrap();
        s.play
            .log()
            .recent(1)
            .last()
            .map(|m| m.text.clone())
            .unwrap_or_default()
    }

    /// Feature p5-leaderboard: two players known by their keys, each
    /// picking a name; the first daily of each counts, a second try and a
    /// guest's do not.
    #[test]
    fn two_keys_on_the_daily_board() {
        let dir = std::env::temp_dir().join(format!("rc-ssh-board-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut server = GameServer::new(Some(42)).with_data(dir.clone());
        let keys: Vec<_> = (0..2)
            .map(|_| {
                russh::keys::PrivateKey::random(&mut rand::rng(), russh::keys::Algorithm::Ed25519)
                    .unwrap()
            })
            .collect();
        let connect = |server: &mut GameServer, key: Option<&russh::keys::PrivateKey>| {
            let conn = server.new_client(None);
            if let Some(key) = key {
                conn.identify(key.public_key());
            }
            lock(&conn.screen).clock = board_clock;
            let rx = shell(&conn, 80, 24);
            (conn, rx)
        };

        // The first player picks a name on their first daily.
        let (a, _rx) = connect(&mut server, Some(&keys[0]));
        {
            let mut s = lock(&a.screen);
            s.draw().unwrap();
            s.play.key(root_cause_ui::Key::Char('d'), || 0);
            assert_eq!(s.play.mode(), root_cause_ui::Mode::EnterName);
            type_in(&mut s, "ana");
            s.play.key(root_cause_ui::Key::Enter, || 0);
            s.draw().unwrap();
            assert_eq!(
                s.play.seat(),
                Some(&root_cause_ui::Seat::Named("ana".into()))
            );
            let said = wait_out_the_daily(&mut s);
            assert!(said.contains("#1 of 1"), "{said}");
        }
        // The second cannot take the same name in another case.
        let (b, _rx) = connect(&mut server, Some(&keys[1]));
        {
            let mut s = lock(&b.screen);
            s.draw().unwrap();
            s.play.key(root_cause_ui::Key::Char('d'), || 0);
            type_in(&mut s, "ANA");
            s.play.key(root_cause_ui::Key::Enter, || 0);
            s.draw().unwrap();
            assert!(s.play.name_note().unwrap().contains("taken"));
            for _ in 0..3 {
                s.play.key(root_cause_ui::Key::Backspace, || 0);
            }
            type_in(&mut s, "bob");
            s.play.key(root_cause_ui::Key::Enter, || 0);
            s.draw().unwrap();
            // The same death, finished at the same time: after the first.
            let said = wait_out_the_daily(&mut s);
            assert!(said.contains("#2 of 2"), "{said}");
        }
        // The first comes back: known by the key, and their second try is
        // practice.
        let (a2, _rx) = connect(&mut server, Some(&keys[0]));
        {
            let mut s = lock(&a2.screen);
            s.draw().unwrap();
            assert_eq!(
                s.play.seat(),
                Some(&root_cause_ui::Seat::Named("ana".into()))
            );
            s.play.key(root_cause_ui::Key::Char('d'), || 0);
            assert!(s.play.daily().unwrap().practice);
            let said = wait_out_the_daily(&mut s);
            assert!(!said.contains("board"), "{said}");
            // The board, as the player sees it, from the title.
            let names: Vec<&str> = s.play.boards()[0]
                .ranked()
                .iter()
                .map(|e| e.name.as_str())
                .collect();
            assert_eq!(names, ["ana", "bob"]);
        }
        // A guest is told their daily will not count, and it does not.
        let (guest, _rx) = connect(&mut server, None);
        {
            let mut s = lock(&guest.screen);
            s.draw().unwrap();
            s.play.key(root_cause_ui::Key::Char('d'), || 0);
            assert!(s.play.seed_note().unwrap().contains("SSH key"));
            wait_out_the_daily(&mut s);
        }
        let file = dir.join("daily").join(format!("{BOARD_DAY}.jsonl"));
        let text = std::fs::read_to_string(file).unwrap();
        assert_eq!(text.lines().count(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Feature p5-daily: Daily over SSH starts the same dungeon as
    /// everywhere else that day, from the server's clock.
    #[test]
    fn the_daily_over_ssh() {
        let conn = Connection::new(42);
        let mut s = lock(&conn.screen);
        s.play.key(root_cause_ui::Key::Char('d'), || 0);
        let day = now_secs() / root_cause_core::seed::DAY_SECS;
        assert_eq!(s.play.game().seed(), root_cause_core::seed::daily(day));
        assert!(s.play.daily().is_some());
    }

    /// Feature p5-history: a finished run goes to the player's history
    /// file as soon as the run ends.
    #[test]
    fn a_finished_run_is_kept_for_the_player() {
        let (conn, _rx) = started(80, 24);
        let path = std::env::temp_dir()
            .join(format!("rc-ssh-history-{}", std::process::id()))
            .join("history.jsonl");
        let _ = std::fs::remove_file(&path);
        lock(&conn.screen).history_file = Some(path.clone());
        {
            let mut s = lock(&conn.screen);
            for _ in 0..20_000 {
                if s.play.game().is_over() {
                    break;
                }
                s.play.key(root_cause_ui::Key::Char('.'), || 0);
            }
            assert!(s.play.game().is_over(), "waiting is fatal");
            // The next frame hands the run over.
            s.draw().unwrap();
        }
        let text = std::fs::read_to_string(&path).unwrap();
        let (history, skipped) = root_cause_ui::History::parse(&text);
        assert_eq!((history.len(), skipped), (1, 0));
        let _ = std::fs::remove_file(&path);
    }

    fn bytes(rx: &mut mpsc::UnboundedReceiver<Out>) -> usize {
        let mut total = 0;
        while let Ok(out) = rx.try_recv() {
            if let Out::Data(b) = out {
                total += b.len();
            }
        }
        total
    }

    fn flash_the_player(conn: &Connection) {
        let mut s = lock(&conn.screen);
        let at = s.play.game().player_pos();
        s.play
            .effects_mut()
            .push(Effect::HitFlash { at, player: true });
    }

    #[test]
    fn a_hit_flash_costs_a_few_bytes() {
        let (conn, mut rx) = started(200, 60);
        lock(&conn.screen).draw().unwrap();
        assert!(bytes(&mut rx) > 0, "the first frame");
        flash_the_player(&conn);
        lock(&conn.screen).draw().unwrap();
        let flash = bytes(&mut rx);
        // Close up the flash repaints one tile (4x2 cells), a few hundred
        // bytes in true color; far under a frame's 8 KB.
        assert!(flash > 0 && flash < 1024, "{flash} bytes");
    }

    #[tokio::test]
    async fn effects_are_drawn_on_a_timer_until_they_end() {
        let (conn, mut rx) = started(80, 24);
        conn.draw().unwrap();
        bytes(&mut rx);
        flash_the_player(&conn);
        conn.draw().unwrap();
        assert!(bytes(&mut rx) > 0, "the flash shows at once");
        assert!(lock(&conn.screen).animating);
        // Two frames at 20 fps, then one frame without the flash.
        tokio::time::sleep(Duration::from_millis(400)).await;
        let s = lock(&conn.screen);
        assert!(!s.animating, "the animator stopped");
        assert!(!s.play.effects().is_busy());
        drop(s);
        assert!(bytes(&mut rx) > 0, "the flash was taken off");
    }

    #[tokio::test]
    async fn an_effect_frame_over_budget_cuts_the_effects_short() {
        let (conn, mut rx) = started(80, 24);
        conn.draw().unwrap();
        {
            let mut s = lock(&conn.screen);
            let at = s.play.game().player_pos();
            let from = root_cause_core::Pos::new(at.x - 3, at.y);
            // A trail fades every frame, so each frame costs bytes.
            s.play.effects_mut().push(Effect::Trail { from, to: at });
            s.draw().unwrap();
            s.animating = true;
        }
        bytes(&mut rx);
        animate(Arc::clone(&conn.screen), 1).await;
        let s = lock(&conn.screen);
        assert_eq!(s.play.effects().times_cut(), 1);
        assert!(!s.play.effects().is_busy() && !s.animating);
    }

    #[test]
    fn a_slow_client_gets_the_whole_floor_once() {
        let (conn, mut rx) = started(100, 30);
        bytes(&mut rx);
        assert!(!lock(&conn.screen).play.overview());
        {
            let mut s = lock(&conn.screen);
            // Frames have waited since the start, over two seconds ago.
            s.start -= Duration::from_secs(5);
            s.queued.store(1, Ordering::Relaxed);
            s.draw().unwrap();
            assert!(s.play.overview(), "a slow link shows the whole floor");
            // The player takes the close-up back; it stays.
            s.play.key(root_cause_ui::Key::Char('z'), || 0);
            s.draw().unwrap();
            assert!(!s.play.overview(), "z brings the close-up back");
        }
    }

    #[test]
    fn a_client_that_stops_reading_is_closed_not_buffered_forever() {
        let (conn, mut rx) = started(80, 24);
        lock(&conn.screen).backlog_limit = 4_000;
        lock(&conn.screen).draw().unwrap();
        assert!(bytes(&mut rx) < 4_000, "the first frame fits");
        // Nothing was sent, so the next full repaint would pass the limit.
        conn.resize(100, 30).unwrap();
        lock(&conn.screen).draw().unwrap();
        let s = lock(&conn.screen);
        assert!(s.out.is_none() && s.terminal.is_none(), "it gave up");
        drop(s);
        assert!(rx.try_recv().is_err(), "the oversized frame was not queued");
        assert!(rx.is_closed(), "the writer sees the end and closes");
    }

    #[test]
    fn nothing_is_drawn_before_the_shell_starts() {
        let conn = Connection::new(1);
        assert_eq!(lock(&conn.screen).draw().unwrap(), 0);
    }

    #[test]
    fn client_sizes_are_bounded() {
        assert_eq!(clamp_dimension(80, MAX_COLS), 80);
        assert_eq!(clamp_dimension(65_535, MAX_COLS), MAX_COLS);
        assert_eq!(clamp_dimension(u32::MAX, MAX_ROWS), MAX_ROWS);
    }
}
