//! A Ratatui backend for a remote terminal.
//!
//! `CrosstermBackend` encodes frames as ANSI, which is what an SSH client
//! needs, but its size and cursor queries read the *server's* own terminal.
//! Over SSH that is wrong at best, and it fails outright when the server has
//! no terminal (CI saw `EAGAIN`). This wrapper answers those queries from what
//! the client told us and passes everything else through.

use std::io::{self, Write};

use ratatui::backend::{Backend, ClearType, CrosstermBackend, WindowSize};
use ratatui::buffer::Cell;
use ratatui::layout::{Position, Size};

/// ANSI output for a terminal on the other end of a channel.
#[derive(Debug)]
pub struct RemoteBackend<W: Write> {
    inner: CrosstermBackend<W>,
    size: Size,
    cursor: Position,
}

impl<W: Write> RemoteBackend<W> {
    /// A backend writing to `writer`, for a client of `size` cells.
    pub fn new(writer: W, size: Size) -> Self {
        Self {
            inner: CrosstermBackend::new(writer),
            size,
            cursor: Position::ORIGIN,
        }
    }

    /// Records the client's new size (from a pty or window-change request).
    pub fn set_size(&mut self, size: Size) {
        self.size = size;
    }

    /// The writer, for sequences outside a frame (alternate screen, cursor).
    pub fn writer_mut(&mut self) -> &mut CrosstermBackend<W> {
        &mut self.inner
    }
}

impl<W: Write> Backend for RemoteBackend<W> {
    type Error = io::Error;

    fn draw<'a, I>(&mut self, content: I) -> io::Result<()>
    where
        I: Iterator<Item = (u16, u16, &'a Cell)>,
    {
        self.inner.draw(content)
    }

    fn hide_cursor(&mut self) -> io::Result<()> {
        self.inner.hide_cursor()
    }

    fn show_cursor(&mut self) -> io::Result<()> {
        self.inner.show_cursor()
    }

    fn get_cursor_position(&mut self) -> io::Result<Position> {
        Ok(self.cursor)
    }

    fn set_cursor_position<P: Into<Position>>(&mut self, position: P) -> io::Result<()> {
        let position = position.into();
        self.cursor = position;
        self.inner.set_cursor_position(position)
    }

    fn clear(&mut self) -> io::Result<()> {
        self.inner.clear()
    }

    fn clear_region(&mut self, clear_type: ClearType) -> io::Result<()> {
        self.inner.clear_region(clear_type)
    }

    fn size(&self) -> io::Result<Size> {
        Ok(self.size)
    }

    fn window_size(&mut self) -> io::Result<WindowSize> {
        // Pixel size is unknown over SSH unless the client sends it; zero is
        // what crossterm reports when it cannot tell.
        Ok(WindowSize {
            columns_rows: self.size,
            pixels: Size::default(),
        })
    }

    fn flush(&mut self) -> io::Result<()> {
        Backend::flush(&mut self.inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::layout::Rect;
    use ratatui::{Terminal, TerminalOptions, Viewport};

    #[test]
    fn resize_and_draw_never_query_the_local_terminal() {
        let mut out = Vec::new();
        let backend = RemoteBackend::new(&mut out, Size::new(10, 3));
        let options = TerminalOptions {
            viewport: Viewport::Fixed(Rect::new(0, 0, 10, 3)),
        };
        let mut terminal = Terminal::with_options(backend, options).unwrap();
        terminal.resize(Rect::new(0, 0, 12, 4)).unwrap();
        terminal.draw(|f| f.render_widget("hi", f.area())).unwrap();
        drop(terminal);
        assert!(String::from_utf8_lossy(&out).contains("hi"));
    }
}
