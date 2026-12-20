//! Browser front end. Build with `scripts/build-web.sh`, which compiles this
//! crate for `wasm32-unknown-unknown` and writes a static site to `dist/web`.

#[cfg(target_arch = "wasm32")]
mod browser {
    use std::cell::RefCell;
    use std::io;
    use std::rc::Rc;

    use ratzilla::ratatui::Terminal;
    use ratzilla::{DomBackend, WebRenderer};
    use root_cause_ui::{ColorMode, Command, GameView, Key, Mode, Palette, Play, command_for};
    use wasm_bindgen::JsCast;
    use wasm_bindgen::closure::Closure;
    use web_sys::KeyboardEvent;

    /// A DOM `keydown`, as the shared [`Key`].
    fn decode(event: &KeyboardEvent) -> Option<Key> {
        if event.ctrl_key() || event.meta_key() || event.alt_key() {
            return None;
        }
        let key = event.key();
        Some(match key.as_str() {
            "ArrowUp" => Key::Up,
            "ArrowDown" => Key::Down,
            "ArrowLeft" => Key::Left,
            "ArrowRight" => Key::Right,
            "Escape" => Key::Esc,
            "Enter" => Key::Enter,
            _ => {
                let mut chars = key.chars();
                match (chars.next(), chars.next()) {
                    (Some(c), None) => Key::Char(c),
                    _ => return None,
                }
            }
        })
    }

    /// Milliseconds since the page loaded, for effects: a clock that never
    /// goes back, unlike the date.
    fn now_ms() -> u64 {
        web_sys::window()
            .and_then(|w| w.performance())
            .map_or(0.0, |p| p.now())
            .max(0.0) as u64
    }

    fn js_error(context: &str) -> impl Fn(wasm_bindgen::JsValue) -> io::Error + '_ {
        move |e| io::Error::other(format!("{context}: {e:?}"))
    }

    pub fn run() -> io::Result<()> {
        // A fresh seed per page load; the core itself never reads a clock.
        let seed = web_sys::js_sys::Date::now().to_bits();
        let play = Rc::new(RefCell::new(Play::new(seed)));

        // Keys are read on the whole window rather than through Ratzilla's
        // grid handler: Ratzilla 0.3.1 rebuilds the grid element after a
        // window resize and the handler attached to the old one is lost, and
        // a grid handler also needs focus before any key works.
        let on_key = Closure::<dyn FnMut(KeyboardEvent)>::new({
            let play = Rc::clone(&play);
            move |event: KeyboardEvent| {
                let mut play = play.borrow_mut();
                // Any key press skips effects, even one that means nothing.
                play.effects_mut().skip();
                let Some(key) = decode(&event) else { return };
                // A browser tab has nothing to quit to: q is ignored, and Esc
                // only closes menus.
                let quits =
                    play.mode() == Mode::Play && matches!(command_for(key), Some(Command::Quit));
                if quits {
                    return;
                }
                event.prevent_default();
                play.key(key, || web_sys::js_sys::Date::now().to_bits());
            }
        });
        let window = web_sys::window().ok_or_else(|| io::Error::other("no window"))?;
        window
            .add_event_listener_with_callback("keydown", on_key.as_ref().unchecked_ref())
            .map_err(js_error("keydown listener"))?;
        // The listener lives as long as the page.
        on_key.forget();

        let terminal = Terminal::new(DomBackend::new()?)?;
        let palette = Palette::new(ColorMode::TrueColor);
        // Ratzilla calls this on every animation frame the browser offers;
        // effects advance in whole frames of 30 per second (decision 0007),
        // and frames where nothing changed write nothing to the page.
        terminal.draw_web(move |f| {
            let mut play = play.borrow_mut();
            play.tick(now_ms());
            let view = GameView::of(&play, palette).without_quit_hint();
            f.render_widget(view, f.area());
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
