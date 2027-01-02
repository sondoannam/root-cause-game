//! Browser front end. Build with `scripts/build-web.sh`, which compiles this
//! crate for `wasm32-unknown-unknown` and writes a static site to `dist/web`.

#[cfg(target_arch = "wasm32")]
mod browser {
    use std::cell::{Cell, RefCell};
    use std::io;
    use std::rc::Rc;

    use ratzilla::ratatui::Terminal;
    use ratzilla::ratatui::layout::Rect;
    use ratzilla::{DomBackend, WebRenderer};
    use root_cause_ui::{
        ColorMode, Command, GameView, Key, Keymap, Mode, Mouse, MouseKind, Options, Palette, Play,
    };
    use wasm_bindgen::JsCast;
    use wasm_bindgen::closure::Closure;
    use web_sys::{KeyboardEvent, MouseEvent};

    /// Where the keys file lives in the browser's local storage.
    const KEYS_ITEM: &str = "root-cause.keys";
    /// Where the options file lives in the browser's local storage.
    const OPTIONS_ITEM: &str = "root-cause.options";
    /// Where finished runs live in the browser's local storage.
    const HISTORY_ITEM: &str = "root-cause.history";
    /// Where opened codex pages live in the browser's local storage.
    const CODEX_ITEM: &str = "root-cause.codex";
    /// Finished runs' summaries, kept in the browser only.
    const TELEMETRY_ITEM: &str = "root-cause.telemetry";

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
            "Backspace" => Key::Backspace,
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

    /// A DOM mouse event, as the shared [`Mouse`] on a grid of `size` cells
    /// drawn in the element with id `grid` (Ratzilla's). Read on the window,
    /// like keys, because Ratzilla rebuilds the grid on resize.
    fn decode_mouse(event: &MouseEvent, size: (u16, u16)) -> Option<Mouse> {
        let kind = match event.type_().as_str() {
            "mousemove" => MouseKind::Moved,
            "mousedown" if event.button() == 0 => MouseKind::Clicked,
            _ => return None,
        };
        // The page knows which cell the pointer is over; ask it first.
        if let Some((col, row)) = cell_under(event)
            && col < size.0
            && row < size.1
        {
            return Some(Mouse { col, row, kind });
        }
        let grid = web_sys::window()?.document()?.get_element_by_id("grid")?;
        let rect = grid.get_bounding_client_rect();
        let (cols, rows) = (f64::from(size.0), f64::from(size.1));
        if rect.width() <= 0.0 || rect.height() <= 0.0 {
            return None;
        }
        let x = (f64::from(event.client_x()) - rect.left()) / rect.width() * cols;
        let y = (f64::from(event.client_y()) - rect.top()) / rect.height() * rows;
        if !(0.0..cols).contains(&x) || !(0.0..rows).contains(&y) {
            return None;
        }
        Some(Mouse {
            col: x as u16,
            row: y as u16,
            kind,
        })
    }

    /// The cell under the pointer, read from the page: the row is the
    /// grid's line the pointer is over, the column the cell in it. Exact
    /// whatever the font does, where scaling the pointer by the grid's size
    /// can be a row out. None off the grid's cells.
    fn cell_under(event: &MouseEvent) -> Option<(u16, u16)> {
        let document = web_sys::window()?.document()?;
        let (x, y) = (f64::from(event.client_x()), f64::from(event.client_y()));
        #[allow(clippy::cast_possible_truncation)]
        let hit = document.element_from_point(x as f32, y as f32)?;
        let line = hit.closest("#grid > pre").ok()??;
        let cell = hit.closest("#grid > pre > span").ok()??;
        // A place among its siblings: how many come before it.
        let place = |mut e: web_sys::Element| {
            let mut i: u16 = 0;
            while let Some(before) = e.previous_element_sibling() {
                i = i.saturating_add(1);
                e = before;
            }
            i
        };
        Some((place(cell), place(line)))
    }

    fn js_error(context: &str) -> impl Fn(wasm_bindgen::JsValue) -> io::Error + '_ {
        move |e| io::Error::other(format!("{context}: {e:?}"))
    }

    /// A seed with a code for a new run, from the clock; the core itself
    /// never reads one.
    fn fresh_seed() -> u64 {
        root_cause_core::seed::from_entropy(web_sys::js_sys::Date::now().to_bits())
    }

    pub fn run() -> io::Result<()> {
        // A fresh seed per page load.
        let seed = fresh_seed();
        let play = Rc::new(RefCell::new(Play::titled(seed).without_quit()));
        // Keys changed on the help screen are kept in the browser's storage.
        let storage = web_sys::window().and_then(|w| w.local_storage().ok().flatten());
        // Saved settings that do not read are left as they are: saving over
        // them would lose whatever in them was still good.
        let mut keys_kept = true;
        let mut options_kept = true;
        if let Some(text) = storage
            .as_ref()
            .and_then(|s| s.get_item(KEYS_ITEM).ok().flatten())
        {
            let mut play = play.borrow_mut();
            match Keymap::parse(&text) {
                Ok(keymap) => play.set_keymap(keymap),
                Err(why) => {
                    keys_kept = false;
                    play.note(format!("Saved keys: {why}; using the default keys."));
                }
            }
        }
        if let Some(text) = storage
            .as_ref()
            .and_then(|s| s.get_item(OPTIONS_ITEM).ok().flatten())
        {
            let mut play = play.borrow_mut();
            match Options::parse(&text) {
                Ok(options) => play.set_options(options),
                Err(why) => {
                    options_kept = false;
                    play.note(format!("Saved options: {why}; using the default options."));
                }
            }
        }

        // Finished runs, with their replays, are kept in storage too; a
        // saved history that does not read is left as it is.
        let mut history_kept = true;
        if let Some(text) = storage
            .as_ref()
            .and_then(|s| s.get_item(HISTORY_ITEM).ok().flatten())
        {
            let mut play = play.borrow_mut();
            let (history, skipped) = root_cause_ui::History::parse(&text);
            play.set_history(history);
            if skipped > 0 {
                history_kept = false;
                play.note(format!(
                    "Saved runs: {skipped} did not read; the rest are shown and none are saved."
                ));
            }
        }
        if let Some(text) = storage
            .as_ref()
            .and_then(|s| s.get_item(CODEX_ITEM).ok().flatten())
        {
            play.borrow_mut()
                .set_codex(root_cause_ui::Codex::parse(&text));
        }
        let history_storage = storage.clone();
        // Summaries are kept only where the browser can store them.
        play.borrow_mut().set_keeps_summaries(storage.is_some());

        // Keys are read on the whole window rather than through Ratzilla's
        // grid handler: Ratzilla 0.3.1 rebuilds the grid element after a
        // window resize and the handler attached to the old one is lost, and
        // a grid handler also needs focus before any key works.
        let on_key = Closure::<dyn FnMut(KeyboardEvent)>::new({
            let play = Rc::clone(&play);
            move |event: KeyboardEvent| {
                let mut play = play.borrow_mut();
                // At the end of a run a held key's repeats do nothing: the
                // browser marks them, so they cannot skip the ending twice
                // or start a new run.
                if event.repeat() && play.game().is_over() {
                    event.prevent_default();
                    return;
                }
                // Any key press skips effects, even one that means nothing.
                play.effects_mut().skip();
                let Some(key) = decode(&event) else { return };
                // A browser tab has nothing to quit to: q is ignored, and Esc
                // only closes menus.
                // A replay being watched takes q and Esc to leave it.
                let quits = play.mode() == Mode::Play
                    && play.playback().is_none()
                    && matches!(play.keymap().command(key), Some(Command::Quit));
                if quits {
                    return;
                }
                event.prevent_default();
                // The date as of this key, so a Daily picked just after
                // midnight is the new day's.
                play.set_now((web_sys::js_sys::Date::now() / 1000.0) as u64);
                play.set_clock_ms(now_ms());
                play.key(key, fresh_seed);
                if let Some(text) = play.take_keymap_change() {
                    let saved = keys_kept
                        && storage
                            .as_ref()
                            .is_some_and(|s| s.set_item(KEYS_ITEM, &text).is_ok());
                    if !saved {
                        play.note("Keys are not saved; they last until you leave.".into());
                    }
                }
                if let Some(text) = play.take_options_change() {
                    let saved = options_kept
                        && storage
                            .as_ref()
                            .is_some_and(|s| s.set_item(OPTIONS_ITEM, &text).is_ok());
                    if !saved {
                        play.note("Options are not saved; they last until you leave.".into());
                    }
                }
            }
        });
        let window = web_sys::window().ok_or_else(|| io::Error::other("no window"))?;
        window
            .add_event_listener_with_callback("keydown", on_key.as_ref().unchecked_ref())
            .map_err(js_error("keydown listener"))?;
        // The listener lives as long as the page.
        on_key.forget();

        // The grid size at the last draw, to turn pixels into cells.
        let size = Rc::new(Cell::new((0_u16, 0_u16)));
        let on_mouse = Closure::<dyn FnMut(MouseEvent)>::new({
            let (play, size) = (Rc::clone(&play), Rc::clone(&size));
            move |event: MouseEvent| {
                let (cols, rows) = size.get();
                let Some(mouse) = decode_mouse(&event, (cols, rows)) else {
                    return;
                };
                let mut play = play.borrow_mut();
                play.set_now((web_sys::js_sys::Date::now() / 1000.0) as u64);
                play.mouse(mouse, Rect::new(0, 0, cols, rows));
            }
        });
        for kind in ["mousemove", "mousedown"] {
            window
                .add_event_listener_with_callback(kind, on_mouse.as_ref().unchecked_ref())
                .map_err(js_error("mouse listener"))?;
        }
        on_mouse.forget();

        let terminal = Terminal::new(DomBackend::new()?)?;
        let palette = Palette::new(ColorMode::TrueColor);
        // Ratzilla calls this on every animation frame the browser offers;
        // effects advance in whole frames of 30 per second (decision 0007),
        // and frames where nothing changed write nothing to the page.
        terminal.draw_web(move |f| {
            let mut play = play.borrow_mut();
            let date = (web_sys::js_sys::Date::now() / 1000.0) as u64;
            play.set_now(date);
            play.tick(now_ms());
            play.take_finished_run(date);
            if let Some(text) = play.take_history_change() {
                let saved = history_kept
                    && history_storage
                        .as_ref()
                        .is_some_and(|s| s.set_item(HISTORY_ITEM, &text).is_ok());
                if !saved {
                    play.note("Runs are not saved; they last until you leave.".into());
                }
            }
            if let Some(text) = play.take_codex_change() {
                let saved = history_storage
                    .as_ref()
                    .is_some_and(|s| s.set_item(CODEX_ITEM, &text).is_ok());
                if !saved {
                    play.note("Codex pages are not saved; they last until you leave.".into());
                }
            }
            if let Some(summary) = play.take_run_summary()
                && let Some(s) = history_storage.as_ref()
            {
                let old = s
                    .get_item(TELEMETRY_ITEM)
                    .ok()
                    .flatten()
                    .unwrap_or_default();
                let _ = s.set_item(
                    TELEMETRY_ITEM,
                    &root_cause_ui::append_summary(&old, &summary),
                );
            }
            size.set((f.area().width, f.area().height));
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
