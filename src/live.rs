//! Adada bir an görünenler: değişen ses, gelen bildirim, küçük haberler.
//! Ada barda değilse ya da bar görünmüyorsa çağıran kendi penceresini açar.

use std::cell::{Cell, RefCell};
use std::time::Duration;

use slint::{Image, Timer, TimerMode};

use crate::widgets::Kind;
use crate::{App, Flash, catalog, with_app};

const LEVEL: Duration = Duration::from_millis(1700);
const NEWS: Duration = Duration::from_millis(5200);

type Action = Box<dyn FnOnce(&App)>;

#[derive(Default)]
pub struct Live {
    timer: Timer,
    /// Görünen habere tıklanınca yapılacak iş.
    action: RefCell<Option<Action>>,
    /// Kaçıncı haber; geç gelen simge başkasının üstüne konmasın.
    turn: Cell<u32>,
}

impl Live {
    fn has_room(app: &App) -> bool {
        let bar = app.here();
        app.board.shows(Kind::Island)
            && !bar.config().edge.is_upright()
            && !(bar.is_hidden() || bar.is_tucked() || bar.editing.get())
            && !app.island.countdown().is_some_and(|(.., over)| over)
    }

    fn put(&self, app: &App, flash: Flash, stay: Duration) {
        self.turn.set(self.turn.get().wrapping_add(1));
        app.each_data(|data| data.set_flash(flash.clone()));
        self.timer.start(TimerMode::SingleShot, stay, || _ = with_app(|app| app.live.clear(app)));
    }

    pub fn level(&self, app: &App, glyph: &str, level: f32) -> bool {
        if !Self::has_room(app) {
            return false;
        }
        self.action.take();
        let value = trf!("%{}", format_args!("{:.0}", level * 100.0)).into();
        self.put(app, Flash { kind: 1, glyph: glyph.into(), level, value, ..Default::default() }, LEVEL);
        true
    }

    /// `program` verilirse simgesi işaretin yerine geçer.
    pub fn news(&self, app: &App, mut flash: Flash, program: Option<String>, action: Option<Action>) -> bool {
        if !(app.bar.config().show_news && Self::has_room(app)) {
            return false;
        }
        if flash.title.is_empty() {
            flash.title = std::mem::take(&mut flash.text);
        }
        self.put(app, Flash { kind: 2, ..flash }, NEWS);
        self.action.replace(action);
        if let Some(program) = program {
            let turn = self.turn.get();
            catalog::icons(vec![program], move |_, pixels| {
                let Some(pixels) = pixels else { return };
                crate::on_app(move |app| {
                    if app.live.turn.get() == turn {
                        let icon = crate::icon::fit(&Image::from_rgba8_premultiplied(pixels), 24.0);
                        app.each_data(|data| data.set_flash(Flash { icon: icon.clone(), ..data.get_flash() }));
                    }
                });
            });
        }
        true
    }

    pub fn clicked(&self, app: &App) {
        let action = self.action.take();
        self.clear(app);
        if let Some(action) = action {
            action(app);
        }
    }

    fn clear(&self, app: &App) {
        self.timer.stop();
        self.action.take();
        self.turn.set(self.turn.get().wrapping_add(1));
        // Yazılar kalır ki kapanırken boşalmasın.
        app.each_data(|data| data.set_flash(Flash { kind: 0, ..data.get_flash() }));
    }
}
