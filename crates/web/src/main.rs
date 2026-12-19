//! Browser front end. Build with `scripts/build-web.sh`, which compiles this
//! crate for `wasm32-unknown-unknown` and writes a static site to `dist/web`.

#[cfg(target_arch = "wasm32")]
mod browser {
    use std::cell::RefCell;
    use std::io;
    use std::rc::Rc;

    use ratzilla::event::{KeyCode, KeyEvent};
    use ratzilla::ratatui::Terminal;
    use ratzilla::{DomBackend, WebRenderer};
    use root_cause_core::Game;
    use root_cause_ui::{ColorMode, Command, GameView, Key, Palette, command_for};

    /// The browser's key event, as the shared [`Key`].
    fn decode(key: &KeyEvent) -> Option<Key> {
        if key.ctrl {
            return None;
        }
        Some(match key.code {
            KeyCode::Char(c) => Key::Char(c),
            KeyCode::Up => Key::Up,
            KeyCode::Down => Key::Down,
            KeyCode::Left => Key::Left,
            KeyCode::Right => Key::Right,
            KeyCode::Esc => Key::Esc,
            _ => return None,
        })
    }

    pub fn run() -> io::Result<()> {
        let game = Rc::new(RefCell::new(
            Game::sandbox(42).map_err(|e| io::Error::other(format!("{e:?}")))?,
        ));
        let mut terminal = Terminal::new(DomBackend::new()?)?;
        terminal
            .on_key_event({
                let game = Rc::clone(&game);
                move |key| {
                    // A browser tab has nothing to quit to; q is ignored.
                    if let Some(Command::Act(action)) = decode(&key).and_then(command_for) {
                        game.borrow_mut().apply(action);
                    }
                }
            })
            .map_err(|e| io::Error::other(format!("{e:?}")))?;
        let palette = Palette::new(ColorMode::TrueColor);
        terminal.draw_web(move |f| {
            f.render_widget(GameView::new(&game.borrow(), palette), f.area());
        });
        Ok(())
    }
}

#[cfg(target_arch = "wasm32")]
fn main() -> std::io::Result<()> {
    browser::run()
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    eprintln!(
        "root-cause-web runs in a browser (rules v{}). Build it with scripts/build-web.sh.",
        root_cause_core::RULES_VERSION
    );
    std::process::exit(2);
}
