//! Pencere ekranı kaplayınca barın çekilmesi, fare ekranın kenarına
//! dokununca ya da bir uygulama dikkat isteyince geri gelmesi.
//!
//! Çekiliyken kenarda iki noktalık, gözle görülmeyen bir pencere durur; fare
//! ona değince Windows haber verir. Bar geri geldiğinde yalnızca görünür
//! kaldığı sürece ara sıra bakılır.
//!
//! Her ekranın barı kendi başına çekilir: yalnızca o ekranı kaplayan pencereye bakılır.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use slint::{Timer, TimerMode};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{HMONITOR, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL, MonitorFromPoint, MonitorFromWindow};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

use crate::appbar::AppBar;
use crate::geometry::{self, Rect};
use crate::{App, apps, on_ui, with_app};

/// Fare bardan ayrılınca çekilmeden önceki bekleme.
const LINGER: Duration = Duration::from_millis(450);
/// Dikkat isteyen uygulama için barın görünür kaldığı süre.
const CALL: Duration = Duration::from_secs(4);
const FRAME: Duration = Duration::from_millis(15);
/// Kayarak gelip gitme bu kadar karede biter.
const STEPS: i32 = 9;
/// Kenardaki pencerenin kalınlığı, fiziksel piksel.
const THIN: i32 = 2;
const CLASS: PCWSTR = w!("SolisEdge");

#[derive(Default)]
pub struct Tuck {
    lanes: RefCell<Vec<Rc<Lane>>>,
    hook: RefCell<Option<Hook>>,
}

/// Tek bir ekranın barı.
struct Lane {
    bar: &'static AppBar,
    /// Zamanlayıcılar kendi barını bununla bulur.
    me: Weak<Lane>,
    /// Çekilmesi gerekirken geçici olarak gösteriliyor.
    out: Cell<bool>,
    until: Cell<Option<Instant>>,
    timer: Timer,
    slide: Timer,
    /// Kayma: 0 yerinde, `STEPS` tamamen dışarıda.
    step: Cell<i32>,
    sensor: Cell<Option<HWND>>,
}

impl Drop for Lane {
    fn drop(&mut self) {
        if let Some(sensor) = self.sensor.take() {
            let _ = unsafe { DestroyWindow(sensor) };
        }
    }
}

/// Öndeki pencerenin büyümesi ve küçülmesi ayrıca haber verilmez; yalnızca o
/// pencerenin iş parçacığının hareketleri dinlenir.
struct Hook {
    handle: HWINEVENTHOOK,
    window: HWND,
    /// Kapladığı ekran. Büyütülmüş pencere öteki ekrana da taşınabilir.
    fills: Cell<Option<HMONITOR>>,
}

impl Drop for Hook {
    fn drop(&mut self) {
        let _ = unsafe { UnhookWinEvent(self.handle) };
    }
}

impl Tuck {
    /// Pencereler, öndeki pencere ya da ayar değişti.
    pub fn sync(&self, app: &App) {
        let on = app.bar.config().hide_for_maximized;
        self.follow(on);
        let filled: Vec<HMONITOR> = if on { app.apps.windows_here().into_iter().filter_map(filled_screen).collect() } else { Vec::new() };
        for lane in self.lanes(app) {
            lane.sync(app, lane.screen().is_some_and(|screen| filled.contains(&screen)));
        }
    }

    /// Şu anki barlar. Çıkarılan ekranınki bırakılır, yeni gelenin de olur.
    fn lanes(&self, app: &App) -> Vec<Rc<Lane>> {
        let mut bars = vec![app.bar];
        app.twins.each(|twin| bars.push(twin.bar));
        let old = self.lanes.take();
        let lanes: Vec<Rc<Lane>> =
            bars.into_iter().map(|bar| old.iter().find(|lane| std::ptr::eq(lane.bar, bar)).cloned().unwrap_or_else(|| Lane::new(bar))).collect();
        self.lanes.replace(lanes.clone());
        lanes
    }

    /// Win tuşuna basıldı: kullanıcının başında olduğu bar gelir.
    pub fn reveal(&self, app: &App, bar: &AppBar) {
        if let Some(lane) = self.lanes(app).iter().find(|lane| std::ptr::eq(lane.bar, bar)) {
            lane.reveal(app);
        }
    }

    /// Fare bir ekranın kenarındaki pencereye değdi.
    fn touched(&self, app: &App, sensor: HWND) {
        if let Some(lane) = self.lanes(app).iter().find(|lane| lane.sensor.get() == Some(sensor)) {
            lane.reveal(app);
        }
    }

    /// Bir uygulama dikkat istiyor.
    pub fn call(&self, app: &App) {
        for lane in self.lanes(app) {
            lane.until.set(Some(Instant::now() + CALL));
            lane.reveal(app);
        }
    }

    fn follow(&self, on: bool) {
        let front = apps::foreground();
        if !on {
            self.hook.take();
            return;
        }
        if self.hook.borrow().as_ref().is_some_and(|h| h.window == front) {
            return;
        }
        self.hook.take();
        let mut pid = 0;
        let thread = unsafe { GetWindowThreadProcessId(front, Some(&mut pid)) };
        if thread == 0 || pid == std::process::id() {
            return;
        }
        let handle = unsafe { SetWinEventHook(EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE, None, Some(on_resized), pid, thread, WINEVENT_OUTOFCONTEXT) };
        if !handle.is_invalid() {
            self.hook.replace(Some(Hook { handle, window: front, fills: Cell::new(filled_screen(front)) }));
        }
    }
}

impl Lane {
    fn new(bar: &'static AppBar) -> Rc<Self> {
        Rc::new_cyclic(|me| Self {
            bar,
            me: me.clone(),
            out: Cell::default(),
            until: Cell::default(),
            timer: Timer::default(),
            slide: Timer::default(),
            step: Cell::default(),
            sensor: Cell::default(),
        })
    }

    /// Barın durduğu ekran. Çekilen barın penceresi ekranın dışında olabilir,
    /// o yüzden pencereye bakılmaz.
    fn screen(&self) -> Option<HMONITOR> {
        let area = self.bar.monitor()?.area;
        let screen = unsafe { MonitorFromPoint(POINT { x: area.left, y: area.top }, MONITOR_DEFAULTTONULL) };
        (!screen.is_invalid()).then_some(screen)
    }

    fn sync(&self, app: &App, hide: bool) {
        if !hide {
            self.timer.stop();
            self.out.set(false);
            self.until.set(None);
        }
        self.settle(app, hide);
    }

    fn reveal(&self, app: &App) {
        if !self.bar.is_tucked() {
            return;
        }
        self.out.set(true);
        self.watch();
        self.settle(app, true);
    }

    /// Yalnızca bu barın görünürlüğü değişti.
    fn shown_changed(&self, app: &App) {
        if std::ptr::eq(self.bar, app.bar) {
            return app.shown_changed();
        }
        app.twins.show();
        app.sync_sleep();
    }

    fn watch(&self) {
        let me = self.me.clone();
        self.timer.start(TimerMode::Repeated, LINGER, move || {
            let Some(lane) = me.upgrade() else { return };
            with_app(|app| {
                if lane.until.get().is_some_and(|until| Instant::now() < until) || lane.in_use(app) {
                    return;
                }
                lane.timer.stop();
                lane.out.set(false);
                lane.until.set(None);
                app.tuck.sync(app);
            });
        });
    }

    /// Fare barda, bardan açılmış bir kutu duruyor ya da bar düzenleniyor.
    fn in_use(&self, app: &App) -> bool {
        let rect = self.bar.rect();
        let inside = self.bar.cursor().is_some_and(|(x, y)| (0..rect.right - rect.left).contains(&x) && (0..rect.bottom - rect.top).contains(&y));
        // Kutular kullanıcının başında olduğu bara aittir; öteki bar onları beklemez.
        let open = || app.has_open_box() || app.island.is_open() || app.preview.is_open() || app.apps.is_held();
        inside || std::ptr::eq(self.bar, app.here()) && open() || self.bar.editing.get()
    }

    /// Barı olması gereken yere kaydırır.
    fn settle(&self, app: &App, hide: bool) {
        if hide && !self.out.get() && !self.bar.is_tucked() && self.in_use(app) {
            // Kullanıcı şu an barı kullanıyor; işi bitince çekilir.
            self.out.set(true);
            self.watch();
        }
        let away = hide && !self.out.get();
        if away == self.bar.is_tucked() {
            return self.guard_edge();
        }
        self.bar.set_tucked(away);
        self.guard_edge();
        if !away {
            self.bar.set_gone(false);
            self.bar.slide(self.offset());
            self.shown_changed(app);
        } else if std::ptr::eq(self.bar, app.here()) {
            app.hide_tooltip();
        }
        let me = self.me.clone();
        self.slide.start(TimerMode::Repeated, FRAME, move || {
            if let Some(lane) = me.upgrade() {
                with_app(|app| lane.frame(app));
            }
        });
    }

    fn frame(&self, app: &App) {
        let goal = if self.bar.is_tucked() { STEPS } else { 0 };
        let step = self.step.get() + (goal - self.step.get()).signum();
        self.step.set(step);
        self.bar.slide(self.offset());
        if step == goal {
            self.slide.stop();
            if goal == STEPS {
                // Dışarıdaki bar çizilmesin, bellek de tutmasın.
                self.bar.set_gone(true);
                self.shown_changed(app);
            }
        }
    }

    fn offset(&self) -> i32 {
        let rect = self.bar.rect();
        let edge = self.bar.config().edge;
        let thickness = if edge.is_upright() { rect.right - rect.left } else { rect.bottom - rect.top };
        let far = eased(self.step.get(), thickness);
        if edge.is_near() { -far } else { far }
    }

    fn guard_edge(&self) {
        let on = self.bar.is_tucked() && !self.bar.is_fullscreen();
        if !on && self.sensor.get().is_none() {
            return;
        }
        let Some(sensor) = self.sensor.get().or_else(|| {
            let made = open_sensor().map_err(|e| crate::log(&format!("ekran kenarı izlenemiyor: {e}"))).ok();
            self.sensor.set(made);
            made
        }) else {
            return;
        };
        let Rect { left, top, right, bottom } = geometry::strip(self.bar.rect(), self.bar.config().edge, THIN);
        let flags = SWP_NOACTIVATE | if on { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW };
        let _ = unsafe { SetWindowPos(sensor, Some(HWND_TOPMOST), left, top, right - left, bottom - top, flags) };
    }
}

/// `step` adımda alınan yol; sona doğru yavaşlar.
fn eased(step: i32, height: i32) -> i32 {
    let left = 1.0 - step as f32 / STEPS as f32;
    (height as f32 * (1.0 - left * left)).round() as i32
}

/// Büyütülmüş pencerenin kapladığı ekran; büyütülmemişse yoktur.
fn filled_screen(hwnd: HWND) -> Option<HMONITOR> {
    unsafe { (IsZoomed(hwnd).as_bool() && !IsIconic(hwnd).as_bool()).then(|| MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST)) }
}

unsafe extern "system" fn on_resized(_: HWINEVENTHOOK, _: u32, hwnd: HWND, object: i32, _: i32, _: u32, _: u32) {
    if object != OBJID_WINDOW.0 {
        return;
    }
    with_app(|app| {
        let changed = app.tuck.hook.borrow().as_ref().is_some_and(|h| {
            h.window == hwnd && {
                let fills = filled_screen(hwnd);
                h.fills.replace(fills) != fills
            }
        });
        if changed {
            app.tuck.sync(app);
        }
    });
}

fn open_sensor() -> windows::core::Result<HWND> {
    unsafe {
        let instance = HINSTANCE(GetModuleHandleW(None)?.0);
        let class = WNDCLASSW { lpfnWndProc: Some(touched), hInstance: instance, lpszClassName: CLASS, ..Default::default() };
        RegisterClassW(&class);
        let style = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let hwnd = CreateWindowExW(style, CLASS, PCWSTR::null(), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance), None)?;
        // Tamamen saydam pencereye fare değmez.
        SetLayeredWindowAttributes(hwnd, COLORREF(0), 1, LWA_ALPHA)?;
        Ok(hwnd)
    }
}

unsafe extern "system" fn touched(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        // Tuş basılıyken kenara gelen fare bir şey sürüklüyordur.
        WM_MOUSEMOVE if wparam.0 == 0 => {
            let sensor = hwnd.0 as isize;
            on_ui(move || _ = with_app(|app| app.tuck.touched(app, HWND(sensor as *mut _))));
            LRESULT(0)
        }
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_slide_starts_in_place_and_ends_outside() {
        assert_eq!((eased(0, 44), eased(STEPS, 44)), (0, 44));
        assert!((0..STEPS).all(|s| eased(s, 44) < eased(s + 1, 44)));
    }
}
