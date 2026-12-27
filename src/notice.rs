//! Barın yanında kısa süre beliren haberler: kulaklık bağlandı, alarm, mola.

use std::cell::{Cell, RefCell};
use std::error::Error;
use std::time::Duration;

use slint::{ComponentHandle, Timer, TimerMode};
use windows::Win32::Foundation::HWND;

use crate::widgets::Kind;
use crate::{App, Flash, Notice, popup, with_app};

const WIDTH: f32 = 340.0;
const HEIGHT: f32 = 84.0;
const GAP: f32 = 6.0;
const SHOWN: Duration = Duration::from_secs(5);
/// Kullanıcının kapatması beklenen haberler de sonsuza kadar durmaz.
const STAY: Duration = Duration::from_secs(60);
const FADE: Duration = Duration::from_millis(360);

type Action = fn(&App);

#[derive(Default)]
pub struct News {
    pub glyph: &'static str,
    pub name: String,
    pub detail: String,
    pub hue: f32,
    /// Halka içinde yüzde: şarj.
    pub share: Option<f32>,
    pub action: Option<(&'static str, Action)>,
    pub stay: bool,
}

pub struct NoticeBox {
    pub ui: Notice,
    hwnd: HWND,
    action: Cell<Option<Action>>,
    timer: Timer,
    /// Kullanıcının kapatmasını bekleyen haber ekranda.
    staying: Cell<bool>,
    /// Beklerken gelen haber, o kapanınca gösterilir.
    next: RefCell<Option<News>>,
}

impl NoticeBox {
    pub async fn new() -> Result<Self, Box<dyn Error>> {
        let ui = Notice::new()?;
        let hwnd = popup::hwnd(ui.window()).await?;
        popup::prepare(hwnd, false);
        crate::glass::watch(hwnd, &ui);
        ui.on_clicked(|| {
            with_app(|app| {
                if let Some(action) = app.notice.action.take() {
                    action(app);
                }
                app.notice.close();
            });
        });
        Ok(Self { ui, hwnd, action: Cell::default(), timer: Timer::default(), staying: Cell::default(), next: RefCell::default() })
    }

    pub fn show(&self, app: &App, news: News) {
        // Film izlerken veya oyundayken araya girmesin; çalan alarm ise kapatılabilmeli.
        if app.here().is_fullscreen() && !news.stay {
            return;
        }
        // Yalnızca okunacak haber adada belirir; düğmesi olan kendi kutusunda kalır.
        if news.action.is_none() && !news.stay {
            let value = news.share.map(|share| trf!("%{}", format_args!("{:.0}", share * 100.0))).unwrap_or_default();
            let flash = Flash { glyph: news.glyph.into(), title: news.name.as_str().into(), text: news.detail.as_str().into(), value: value.into(), hue: news.hue, ..Default::default() };
            if app.live.news(app, flash, None, None) {
                return;
            }
        }
        // Çalan alarmın "Kapat" düğmesi başka bir haberin altında kaybolmasın.
        if self.staying.get() && !news.stay {
            self.next.replace(Some(news));
            return;
        }
        self.staying.set(news.stay);
        self.ui.set_glyph(news.glyph.into());
        self.ui.set_name(news.name.into());
        self.ui.set_detail(news.detail.into());
        self.ui.set_hue(news.hue);
        self.ui.set_share(news.share.unwrap_or(-1.0));
        self.ui.set_action(news.action.map_or("", |(name, _)| name).into());
        self.action.set(news.action.map(|(_, action)| action));

        let center = app.board.center_of(Kind::Island).unwrap_or(app.bar_length() / 2.0);
        let spot = app.beside_middle(center, (WIDTH, HEIGHT), GAP);
        self.ui.set_at_top(spot.from_top);
        popup::place(self.hwnd, spot.x, spot.y);
        popup::show_quietly(self.hwnd);
        if let Err(e) = self.ui.show() {
            return crate::log(&format!("haber gösterilemedi: {e}"));
        }
        self.ui.set_open(true);
        self.timer.start(TimerMode::SingleShot, if news.stay { STAY } else { SHOWN }, || {
            with_app(|app| app.notice.close());
        });
    }

    /// Çalan alarmın haberi ekranda.
    pub fn is_staying(&self) -> bool {
        self.staying.get()
    }

    pub fn close(&self) {
        self.ui.set_open(false);
        self.staying.set(false);
        self.timer.start(TimerMode::SingleShot, FADE, || {
            with_app(|app| {
                let _ = app.notice.ui.hide();
                if let Some(news) = app.notice.next.take() {
                    app.notice.show(app, news);
                }
            });
        });
    }
}
