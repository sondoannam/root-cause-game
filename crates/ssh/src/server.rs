//! One game per SSH connection.
//!
//! Every connection gets its own [`Connection`] handler, so there is no shared
//! game state and no locking. The game is turn-based: the screen is redrawn
//! only after input or a resize, and the bytes Ratatui produces are queued on
//! the session in order, so the last frame always precedes the close.

use std::io::{self, Write};
use std::sync::{Arc, Mutex};

use ratatui::crossterm::cursor::{Hide, Show};
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::{EnterAlternateScreen, LeaveAlternateScreen};
use ratatui::layout::{Rect, Size};
use ratatui::{Terminal, TerminalOptions, Viewport};
use root_cause_ui::{ColorMode, Flow, GameView, Palette, Play, command_for};
use russh::server::{Auth, Handler, Msg, Server, Session};
use russh::{Channel, ChannelId, Pty};

use crate::backend::RemoteBackend;
use crate::input::Decoder;

/// Accepts connections and gives each one a fresh game.
#[derive(Clone, Debug)]
pub struct GameServer {
    seed: Option<u64>,
}

impl GameServer {
    /// Every connection plays a run with `seed`, or a fresh random seed each
    /// when `None`.
    pub const fn new(seed: Option<u64>) -> Self {
        Self { seed }
    }
}

impl Server for GameServer {
    type Handler = Connection;

    fn new_client(&mut self, _peer: Option<std::net::SocketAddr>) -> Connection {
        Connection::new(self.seed.unwrap_or_else(rand::random))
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

/// The state of one connection.
pub struct Connection {
    play: Play,
    palette: Palette,
    outbox: Outbox,
    input: Decoder,
    terminal: Option<SshTerminal>,
    channel: Option<ChannelId>,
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
        Self {
            play: Play::new(seed),
            palette: Palette::new(ColorMode::Ansi256),
            outbox: Outbox::default(),
            input: Decoder::default(),
            terminal: None,
            channel: None,
        }
    }

    /// Sends whatever Ratatui has written so far.
    fn flush(&self, channel: ChannelId, session: &mut Session) -> Result<(), russh::Error> {
        let bytes = self.outbox.take();
        if !bytes.is_empty() {
            session.data(channel, bytes)?;
        }
        Ok(())
    }

    fn draw(&mut self, channel: ChannelId, session: &mut Session) -> Result<(), russh::Error> {
        if let Some(terminal) = &mut self.terminal {
            let (play, palette) = (&self.play, self.palette);
            terminal.draw(|f| {
                let view = GameView::new(play.game(), palette).with_log(play.log());
                f.render_widget(view, f.area());
            })?;
        }
        self.flush(channel, session)
    }

    fn resize(&mut self, cols: u32, rows: u32) -> Result<(), russh::Error> {
        let (cols, rows) = (
            clamp_dimension(cols, MAX_COLS),
            clamp_dimension(rows, MAX_ROWS),
        );
        if let Some(terminal) = &mut self.terminal {
            terminal.backend_mut().set_size(Size::new(cols, rows));
            terminal.resize(Rect::new(0, 0, cols, rows))?;
        }
        Ok(())
    }

    fn quit(&mut self, channel: ChannelId, session: &mut Session) -> Result<(), russh::Error> {
        if let Some(terminal) = &mut self.terminal {
            execute!(
                terminal.backend_mut().writer_mut(),
                Show,
                LeaveAlternateScreen
            )?;
        }
        self.flush(channel, session)?;
        session.exit_status_request(channel, 0)?;
        session.eof(channel)?;
        session.close(channel)?;
        self.terminal = None;
        Ok(())
    }
}

impl Handler for Connection {
    type Error = russh::Error;

    // A public game server: anyone may connect, no account needed.
    async fn auth_none(&mut self, _user: &str) -> Result<Auth, Self::Error> {
        Ok(Auth::Accept)
    }

    async fn auth_publickey(
        &mut self,
        _user: &str,
        _key: russh::server::VerifiedPublicKey<'_>,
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
        self.terminal = Some(Terminal::with_options(
            RemoteBackend::new(self.outbox.clone(), Size::default()),
            options,
        )?);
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
        self.palette = Palette::new(ColorMode::detect(None, Some(term)));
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
            self.palette = Palette::new(ColorMode::detect(Some(value), None));
        }
        session.channel_success(channel)?;
        Ok(())
    }

    async fn shell_request(
        &mut self,
        channel: ChannelId,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        if let Some(terminal) = &mut self.terminal {
            execute!(
                terminal.backend_mut().writer_mut(),
                EnterAlternateScreen,
                Hide
            )?;
        }
        session.channel_success(channel)?;
        self.draw(channel, session)
    }

    async fn window_change_request(
        &mut self,
        channel: ChannelId,
        cols: u32,
        rows: u32,
        _pix_width: u32,
        _pix_height: u32,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        self.resize(cols, rows)?;
        self.draw(channel, session)
    }

    async fn data(
        &mut self,
        channel: ChannelId,
        data: &[u8],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        for key in self.input.feed(data) {
            let Some(command) = command_for(key) else {
                continue;
            };
            if self.play.handle(command, rand::random) == Flow::Quit {
                return self.quit(channel, session);
            }
        }
        self.draw(channel, session)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_sizes_are_bounded() {
        assert_eq!(clamp_dimension(80, MAX_COLS), 80);
        assert_eq!(clamp_dimension(65_535, MAX_COLS), MAX_COLS);
        assert_eq!(clamp_dimension(u32::MAX, MAX_ROWS), MAX_ROWS);
    }
}
