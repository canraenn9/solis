//! Win ve Alt+Tab tuşlarını Windows'tan önce görür.
//!
//! Klavye kancası kendi iş parçacığında durur, arayüz takılsa bile yazıyı
//! yavaşlatmaz. Yönetici olarak çalışan bir pencere öndeyken Windows tuşları
//! kancaya vermez; o zaman Windows'un kendi Başlat'ı ve Alt+Tab'ı açılır.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};
use std::thread;

use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Kendi gönderdiğimiz tuşların işareti: "SOLI".
const MARK: usize = 0x534F_4C49;
/// Hiçbir işe atanmamış tuş. Win veya Alt'ın "tek başına basıldı" sayılmasını önler.
const DUMMY: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);

const WM_MASK: u32 = WM_APP + 1;
const WM_REPLAY: u32 = WM_APP + 2;
/// Win basılıyken boş tuş gönderildi mi?
static MASKED: AtomicBool = AtomicBool::new(true);

static START: AtomicBool = AtomicBool::new(false);
static SWITCH: AtomicBool = AtomicBool::new(false);
static CLIPS: AtomicBool = AtomicBool::new(false);
static VOLUME: AtomicBool = AtomicBool::new(false);
/// Kancaya bekleyen istek: 1 pencere geçişini başlat, 2 bitir.
static HOLD: AtomicU8 = AtomicU8::new(0);
/// Fareyle açılan pencere geçişi klavyeyi kullanıyor.
static HELD: AtomicBool = AtomicBool::new(false);
/// Kancanın iş parçacığı, yoksa 0.
static THREAD: AtomicU32 = AtomicU32::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Win tek başına basılıp bırakıldı.
    Start,
    /// Alt'ın bırakıldığı görülemedi, pencere geçişi kapanır.
    Lost,
    Next,
    Previous,
    Up,
    Down,
    /// Seçili pencereyi kapat.
    Close,
    Cancel,
    /// Alt bırakıldı ya da Enter'a basıldı.
    Done,
    /// Pencere ararken yazılan tuş: sanal kodu ve tarama kodu.
    Type(u16, u16),
    Erase,
    /// Win ve bir rakam: bardaki sıradaki uygulama.
    App(usize),
    /// Win+V.
    Clips,
    /// Win+nokta.
    Emoji,
    /// Klavyenin ses tuşları: 1 aç, -1 kıs, 0 sessiz.
    Volume(i32),
}

/// Devralınan tuşlar.
#[derive(Clone, Copy)]
struct Taken {
    start: bool,
    switch: bool,
    clips: bool,
    volume: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verdict {
    Pass,
    Swallow,
    /// Tuşu geçir; işlendikten sonra arkasından boş bir tuş gönder.
    Mask,
    /// Tuşu yut, yerine boş bir tuş gönder.
    SwallowMask,
    /// Tuşu yut, önüne boş bir tuş koyup yeniden gönder.
    Replay,
}

#[derive(Clone, Copy)]
struct Press {
    key: VIRTUAL_KEY,
    down: bool,
    alt: bool,
    shift: bool,
    scan: u16,
    /// Ctrl basılı ya da Win'e basılırken başka bir değiştirici basılı.
    others: bool,
    /// Win şu an basılı. Win+L'den sonra bırakıldığı kilit ekranında kalır ve
    /// kancaya gelmez, o yüzden hatırlanmaz, her seferinde sorulur.
    win: bool,
}

#[derive(Default)]
struct State {
    /// Win basılı ve ondan beri başka tuşa basılmadı.
    win_alone: bool,
    /// Win ile kullanıldığı için bırakılması da yutulacak rakam ya da V.
    digit: Option<VIRTUAL_KEY>,
    /// Sessiz tuşu basılı tutuluyor; ses art arda açılıp kapanmasın.
    muting: bool,
    switching: bool,
    /// Pencere geçişi Alt'sız açıldı, tuş bırakılınca kapanmaz.
    sticky: bool,
}

impl State {
    fn handle(&mut self, press: Press, Taken { start, switch, clips, volume }: Taken) -> (Verdict, Option<Action>) {
        let Press { key, down, alt, shift, others, win, .. } = press;
        if volume && matches!(key, VK_VOLUME_UP | VK_VOLUME_DOWN | VK_VOLUME_MUTE) {
            // Windows bu tuşları görmezse kendi ses kutusunu da göstermez.
            self.win_alone &= !down;
            let repeat = key == VK_VOLUME_MUTE && std::mem::replace(&mut self.muting, down);
            let by = if key == VK_VOLUME_UP { 1 } else if key == VK_VOLUME_DOWN { -1 } else { 0 };
            let verdict = if win && down && !start { Verdict::SwallowMask } else { Verdict::Swallow };
            return (verdict, (down && !repeat).then_some(Action::Volume(by)));
        }
        if self.switching {
            // Yönetici penceresine ya da kilit ekranına geçilince Alt'ın bırakıldığı
            // kancaya gelmez; tuşlar o yüzden yutulup kalmasın.
            if !self.sticky && !alt && down && !matches!(key, VK_MENU | VK_LMENU | VK_RMENU) {
                self.switching = false;
                return (Verdict::Pass, Some(Action::Lost));
            }
            return self.switch_key(press);
        }
        if self.digit == Some(key) {
            // Basılı tutulan rakam uygulamayı tekrar tekrar açıp küçültmesin.
            if !down {
                self.digit = None;
            }
            return (Verdict::Swallow, None);
        }
        let action = match key {
            _ if !(win && down) || alt || shift || others => None,
            VK_V if clips => Some(Action::Clips),
            VK_OEM_PERIOD if clips => Some(Action::Emoji),
            _ if start && (VK_1.0..=VK_9.0).contains(&key.0) => Some(Action::App((key.0 - VK_1.0) as usize)),
            _ => None,
        };
        if action.is_some() {
            // Windows yutulan tuşu görmez; Win tek başına basılmış sayılıp Başlat açılmasın.
            let verdict = if start { Verdict::Swallow } else { Verdict::SwallowMask };
            self.win_alone = false;
            self.digit = Some(key);
            return (verdict, action);
        }
        if switch && key == VK_TAB && down && alt && !others {
            self.switching = true;
            self.win_alone = false;
            return (Verdict::Swallow, Some(if shift { Action::Previous } else { Action::Next }));
        }
        if matches!(key, VK_LWIN | VK_RWIN) {
            if down {
                // Başka tuştan sonra Win kendini tekrarlamaz; her basış yeni sayılır.
                let repeat = self.win_alone;
                self.win_alone = start && !(others || alt || shift);
                // Araya giren boş tuş yüzünden Windows Başlat'ı açmaz, ama Win+E
                // gibi kısayollar çalışmaya devam eder.
                if self.win_alone && !repeat {
                    return (Verdict::Mask, None);
                }
            } else if std::mem::take(&mut self.win_alone) {
                return (Verdict::Pass, Some(Action::Start));
            }
        } else if down {
            self.win_alone = false;
        }
        (Verdict::Pass, None)
    }

    fn switch_key(&mut self, press: Press) -> (Verdict, Option<Action>) {
        let Press { key, down, shift, others, scan, .. } = press;
        if matches!(key, VK_MENU | VK_LMENU | VK_RMENU) {
            if down || self.sticky {
                return (Verdict::Pass, None);
            }
            self.switching = false;
            return (Verdict::Replay, Some(Action::Done));
        }
        // Shift yön değiştirir, uygulamalara da gitsin ki basılı kalmasın.
        if matches!(key, VK_SHIFT | VK_LSHIFT | VK_RSHIFT) {
            return (Verdict::Pass, None);
        }
        let action = match key {
            _ if !down => None,
            VK_TAB if shift => Some(Action::Previous),
            VK_TAB | VK_RIGHT => Some(Action::Next),
            VK_LEFT => Some(Action::Previous),
            VK_UP => Some(Action::Up),
            VK_DOWN => Some(Action::Down),
            VK_DELETE => Some(Action::Close),
            VK_ESCAPE => Some(Action::Cancel),
            VK_RETURN => Some(Action::Done),
            VK_BACK => Some(Action::Erase),
            // Alt basılıyken yazılan harfler pencere arar.
            _ if !others && is_text(key) => Some(Action::Type(key.0, scan)),
            _ => None,
        };
        if self.sticky && matches!(action, Some(Action::Cancel | Action::Done)) {
            (self.switching, self.sticky) = (false, false);
        }
        (Verdict::Swallow, action)
    }
}

/// Harf, rakam, boşluk ve Türkçe klavyenin harf olan noktalama tuşları.
fn is_text(key: VIRTUAL_KEY) -> bool {
    matches!(key.0, 0x30..=0x39 | 0x41..=0x5A | 0x20 | 0xBA..=0xC0 | 0xDB..=0xDF | 0xE2)
}

fn layout_label(locale: &str, active: usize, layouts: &[usize]) -> String {
    let mut label = locale.split('-').next().unwrap_or_default().to_ascii_uppercase();
    if label.is_empty() {
        label = "KB".into();
    }
    // Aynı dilin farklı klavyelerini Windows'un sırasıyla numaralandır.
    // LANGID'nin alt 10 biti temel dili belirtir (ör. en-US ve en-IN).
    let mut same = layouts.iter().filter(|&&id| (id & 0x03ff) == (active & 0x03ff));
    if same.clone().nth(1).is_some()
        && let Some(index) = same.position(|&id| id == active)
    {
        label.push_str(&(index + 1).to_string());
    }
    label
}

pub fn input_language() -> String {
    use windows::Win32::Globalization::LCIDToLocaleName;
    let mut name = [0u16; 85];
    let mut layouts = [HKL::default(); 64];
    let (active, len, count) = unsafe {
        let thread = GetWindowThreadProcessId(GetForegroundWindow(), None);
        let active = GetKeyboardLayout(thread).0 as usize;
        let len = LCIDToLocaleName(active as u16 as u32, Some(&mut name), 0);
        (active, len, GetKeyboardLayoutList(Some(&mut layouts)))
    };
    let locale = String::from_utf16_lossy(&name[..len.max(1) as usize - 1]);
    let count = (count as usize).min(layouts.len());
    layout_label(&locale, active, &layouts.map(|h| h.0 as usize)[..count])
}

/// Tuşun o anki klavye düzenindeki harfi.
pub fn letter(key: u16, scan: u16) -> Option<char> {
    let state = [0u8; 256];
    let mut out = [0u16; 4];
    let count = unsafe {
        let thread = GetWindowThreadProcessId(GetForegroundWindow(), None);
        // 4: klavyenin bekleyen aksan durumuna dokunma.
        ToUnicodeEx(key as u32, scan as u32, &state, &mut out, 4, Some(GetKeyboardLayout(thread)))
    };
    (count > 0).then(|| char::from_u32(out[0] as u32)).flatten().filter(|c| !c.is_control())
}

/// Fareyle açılan pencere geçişi için klavyeyi devralır veya bırakır.
pub fn hold(on: bool) {
    HOLD.store(if on { 1 } else { 2 }, Ordering::Relaxed);
    HELD.store(on, Ordering::Relaxed);
    sync();
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

/// Hangi tuşların devralınacağını ayarlar.
pub fn configure(start: bool, switch: bool, clips: bool, volume: bool) {
    VOLUME.store(volume, Ordering::Relaxed);
    CLIPS.store(clips, Ordering::Relaxed);
    START.store(start, Ordering::Relaxed);
    SWITCH.store(switch, Ordering::Relaxed);
    sync();
}

/// Kanca yalnızca gerekirken durur; her tuş ondan geçer.
fn sync() {
    let wanted = [&START, &SWITCH, &HELD, &CLIPS, &VOLUME].iter().any(|flag| flag.load(Ordering::Relaxed));
    let running = THREAD.load(Ordering::Relaxed);
    if wanted && running == 0 {
        let (send, receive) = std::sync::mpsc::channel();
        thread::spawn(move || {
            // Mesaj kuyruğu açılmadan gönderilen "bitir" kaybolurdu.
            let _ = unsafe { PeekMessageW(&mut MSG::default(), None, WM_USER, WM_USER, PM_NOREMOVE) };
            let _ = send.send(unsafe { GetCurrentThreadId() });
            run();
        });
        THREAD.store(receive.recv().unwrap_or_default(), Ordering::Relaxed);
    } else if !wanted && running != 0 {
        THREAD.store(0, Ordering::Relaxed);
        let _ = unsafe { PostThreadMessageW(running, WM_QUIT, WPARAM(0), LPARAM(0)) };
    }
}

/// winit klavyeyi "ham girdi" olarak da ister. O açıkken Windows, kendi
/// penceremiz öndeyken kancamızı çağırmıyor. Kullanmadığımız için kapatılır.
pub fn stop_raw_input() {
    use windows::Win32::UI::Input::*;
    let device = |usage| RAWINPUTDEVICE { usUsagePage: 1, usUsage: usage, dwFlags: RIDEV_REMOVE, ..Default::default() };
    // 2 fare, 6 klavye.
    if let Err(e) = unsafe { RegisterRawInputDevices(&[device(2), device(6)], size_of::<RAWINPUTDEVICE>() as u32) } {
        crate::log(&format!("ham girdi kapatılamadı: {e}"));
    }
}

fn run() {
    unsafe {
        // Tuşlar buradan geçiyor; yoğun işlemcide bile gecikmesin.
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        let hook = match SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), None, 0) {
            Ok(hook) => hook,
            Err(e) => return crate::log(&format!("klavye izlenemiyor: {e}")),
        };
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            if msg.message == WM_MASK && !MASKED.swap(true, Ordering::Relaxed) {
                nudge();
            }
            if msg.message == WM_REPLAY {
                replay(VIRTUAL_KEY(msg.wParam.0 as u16), msg.lParam.0 as u16, msg.lParam.0 >> 16 != 0);
            }
            DispatchMessageW(&msg);
        }
        let _ = UnhookWindowsHookEx(hook);
    }
}

/// Kancanın içinden gönderilen tuş, o an işlenen tuşun önüne geçer. Bu yüzden
/// gönderme işi, kanca döndükten sonra çalışan mesaj döngüsüne bırakılır.
fn later(message: u32, wparam: usize, lparam: isize) {
    let _ = unsafe { PostThreadMessageW(GetCurrentThreadId(), message, WPARAM(wparam), LPARAM(lparam)) };
}

fn start_is_open() -> bool {
    let mut class = [0u16; 32];
    let len = unsafe { GetClassNameW(GetForegroundWindow(), &mut class) } as usize;
    String::from_utf16_lossy(&class[..len]) == "Windows.UI.Core.CoreWindow"
}

fn held(key: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(key.0 as i32) < 0 }
}

unsafe extern "system" fn hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let next = || unsafe { CallNextHookEx(None, code, wparam, lparam) };
    if code != HC_ACTION as i32 {
        return next();
    }
    let event = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
    if event.dwExtraInfo == MARK {
        return next();
    }
    let press = Press {
        key: VIRTUAL_KEY(event.vkCode as u16),
        down: matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN),
        alt: event.flags.contains(LLKHF_ALTDOWN) || held(VK_MENU),
        shift: held(VK_SHIFT),
        scan: event.scanCode as u16,
        win: held(VK_LWIN) || held(VK_RWIN),
        others: held(VK_CONTROL),
    };
    match HOLD.swap(0, Ordering::Relaxed) {
        1 => STATE.with(|s| {
            let mut state = s.borrow_mut();
            (state.switching, state.sticky) = (true, true);
        }),
        2 => STATE.with(|s| {
            let mut state = s.borrow_mut();
            // Alt hâlâ basılıysa bırakılması beklenir.
            if state.sticky {
                (state.switching, state.sticky) = (false, false);
            }
        }),
        _ => {}
    }
    // Windows'un Başlat'ı veya araması açıksa Win onu kapatmalı.
    let start = START.load(Ordering::Relaxed) && !(press.down && start_is_open());
    let taken = Taken { start, switch: SWITCH.load(Ordering::Relaxed), clips: CLIPS.load(Ordering::Relaxed), volume: VOLUME.load(Ordering::Relaxed) };
    let (verdict, action) = STATE.with(|state| state.borrow_mut().handle(press, taken));
    // Çok hızlı dokunuşta boş tuş henüz gitmemiş olabilir.
    let late = action == Some(Action::Start) && !MASKED.swap(true, Ordering::Relaxed);
    let verdict = if late { Verdict::Replay } else { verdict };
    if verdict == Verdict::Replay {
        let extended = event.flags.contains(LLKHF_EXTENDED) as isize;
        let scan = event.scanCode as isize & 0xffff;
        later(WM_REPLAY, press.key.0 as usize, extended << 16 | scan);
    }
    if let Some(action) = action {
        crate::on_ui(move || crate::on_key(action));
    }
    match verdict {
        Verdict::Pass => next(),
        Verdict::Mask | Verdict::SwallowMask => {
            MASKED.store(false, Ordering::Relaxed);
            later(WM_MASK, 0, 0);
            if verdict == Verdict::Mask { next() } else { LRESULT(1) }
        }
        Verdict::Swallow | Verdict::Replay => LRESULT(1),
    }
}

fn input(key: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: key, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: MARK } },
    }
}

/// Önce boş tuş, sonra asıl tuşun bırakılması.
fn replay(key: VIRTUAL_KEY, scan: u16, extended: bool) {
    let flags = if extended { KEYEVENTF_KEYUP | KEYEVENTF_EXTENDEDKEY } else { KEYEVENTF_KEYUP };
    let inputs = [input(DUMMY, 0, Default::default()), input(DUMMY, 0, KEYEVENTF_KEYUP), input(key, scan, flags)];
    unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
}

/// Boş bir tuş gönderir. Windows, son girdiyi gönderen sürecin öne geçmesine izin verir.
pub fn nudge() {
    let inputs = [input(DUMMY, 0, Default::default()), input(DUMMY, 0, KEYEVENTF_KEYUP)];
    unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
}

/// Yazıyı panoya dokunmadan, klavyeden yazılmış gibi gönderir.
pub fn type_text(text: &str) {
    let unit = |unit: u16, up: bool| {
        let flags = if up { KEYEVENTF_UNICODE | KEYEVENTF_KEYUP } else { KEYEVENTF_UNICODE };
        input(VIRTUAL_KEY(0), unit, flags)
    };
    let inputs: Vec<INPUT> = text.encode_utf16().flat_map(|u| [unit(u, false), unit(u, true)]).collect();
    unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
}

/// Windows'un bir kısayoluna basar, örneğin Win+D. Sondaki tuş asıl tuştur.
pub fn shortcut(keys: &[VIRTUAL_KEY]) {
    // Win ve Tab gibi tuşlar "genişletilmiş" sayılmazsa bazı kısayollar çalışmaz.
    let flags = |key: VIRTUAL_KEY| if key == VK_LWIN { KEYEVENTF_EXTENDEDKEY } else { Default::default() };
    let down = keys.iter().map(|k| input(*k, 0, flags(*k)));
    let up = keys.iter().rev().map(|k| input(*k, 0, flags(*k) | KEYEVENTF_KEYUP));
    let inputs: Vec<INPUT> = down.chain(up).collect();
    unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
}

#[cfg(test)]
mod tests {
    use super::*;

    const E: VIRTUAL_KEY = VK_E;
    const ALL: Taken = Taken { start: true, switch: true, clips: true, volume: true };

    #[test]
    fn input_labels_follow_the_active_keyboard() {
        let layouts = [0x04090409, 0x041f041f, 0xf0010409];
        assert_eq!(layout_label("en-US", layouts[0], &layouts), "EN1");
        assert_eq!(layout_label("tr-TR", layouts[1], &layouts), "TR");
        assert_eq!(layout_label("en-US", layouts[2], &layouts), "EN2");
        assert_eq!(layout_label("en-IN", 0x4009, &[0x0409, 0x0439, 0x4009]), "EN2");
        assert_eq!(layout_label("hi-IN", 0x0439, &[0x0409, 0x0439, 0x4009]), "HI");
        assert_eq!(layout_label("", 0, &[]), "KB");
    }

    fn press(key: VIRTUAL_KEY, down: bool) -> Press {
        Press { key, down, alt: false, shift: false, scan: 0, others: false, win: false }
    }

    fn with_win(key: VIRTUAL_KEY, down: bool) -> Press {
        Press { win: true, ..press(key, down) }
    }

    fn alt(key: VIRTUAL_KEY, down: bool) -> Press {
        Press { alt: true, ..press(key, down) }
    }

    fn run(presses: &[Press]) -> Vec<(Verdict, Option<Action>)> {
        let mut state = State::default();
        presses.iter().map(|p| state.handle(*p, ALL)).collect()
    }

    #[test]
    fn win_alone_opens_search_instead_of_start() {
        let out = run(&[press(VK_LWIN, true), press(VK_LWIN, true), press(VK_LWIN, false)]);
        assert_eq!(out, [(Verdict::Mask, None), (Verdict::Pass, None), (Verdict::Pass, Some(Action::Start))]);
    }

    #[test]
    fn win_shortcuts_are_untouched() {
        let out = run(&[press(VK_LWIN, true), press(E, true), press(E, false), press(VK_LWIN, false)]);
        assert_eq!(out[0], (Verdict::Mask, None));
        assert!(out[1..].iter().all(|o| *o == (Verdict::Pass, None)));
    }

    #[test]
    fn win_works_again_after_the_lock_screen_ate_the_release() {
        let mut state = State::default();
        state.handle(press(VK_LWIN, true), ALL);
        state.handle(press(VK_L, true), ALL);
        state.handle(press(VK_LWIN, true), ALL);
        assert_eq!(state.handle(press(VK_LWIN, false), ALL).1, Some(Action::Start));
    }

    #[test]
    fn win_with_ctrl_held_is_a_shortcut() {
        let mut state = State::default();
        state.handle(Press { others: true, ..press(VK_LWIN, true) }, ALL);
        assert_eq!(state.handle(press(VK_LWIN, false), ALL), (Verdict::Pass, None));
    }

    #[test]
    fn alt_tab_is_ours_until_alt_is_released() {
        let out = run(&[
            alt(VK_LMENU, true),
            alt(VK_TAB, true),
            alt(VK_TAB, false),
            Press { shift: true, ..alt(VK_TAB, true) },
            alt(E, true),
            press(VK_LMENU, false),
            press(VK_TAB, true),
        ]);
        let expected = [
            (Verdict::Pass, None),
            (Verdict::Swallow, Some(Action::Next)),
            (Verdict::Swallow, None),
            (Verdict::Swallow, Some(Action::Previous)),
            (Verdict::Swallow, Some(Action::Type(E.0, 0))),
            (Verdict::Replay, Some(Action::Done)),
            (Verdict::Pass, None),
        ];
        assert_eq!(out, expected);
    }

    #[test]
    fn ctrl_alt_tab_stays_with_windows() {
        let out = run(&[Press { others: true, ..alt(VK_TAB, true) }]);
        assert_eq!(out, [(Verdict::Pass, None)]);
    }

    #[test]
    fn nothing_is_taken_when_turned_off() {
        let mut state = State::default();
        for p in [press(VK_LWIN, true), press(VK_LWIN, false), alt(VK_TAB, true), press(VK_VOLUME_UP, true), press(VK_VOLUME_MUTE, true)] {
            assert_eq!(state.handle(p, Taken { start: false, switch: false, clips: false, volume: false }), (Verdict::Pass, None));
        }
    }

    #[test]
    fn win_and_a_digit_pick_an_app_once() {
        let out = run(&[press(VK_LWIN, true), with_win(VK_2, true), with_win(VK_2, true), with_win(VK_2, false), press(VK_LWIN, false)]);
        assert_eq!(out[1], (Verdict::Swallow, Some(Action::App(1))));
        assert_eq!(out[2..4], [(Verdict::Swallow, None), (Verdict::Swallow, None)]);
        assert_eq!(out[4], (Verdict::Pass, None));
    }

    #[test]
    fn volume_keys_never_reach_windows() {
        let out = run(&[press(VK_VOLUME_UP, true), press(VK_VOLUME_UP, true), press(VK_VOLUME_UP, false), press(VK_VOLUME_DOWN, true)]);
        let up = (Verdict::Swallow, Some(Action::Volume(1)));
        assert_eq!(out, [up, up, (Verdict::Swallow, None), (Verdict::Swallow, Some(Action::Volume(-1)))]);
        // Basılı tutulan sessiz tuşu sesi açıp kapayıp durmaz.
        let mute = [press(VK_VOLUME_MUTE, true), press(VK_VOLUME_MUTE, true), press(VK_VOLUME_MUTE, false), press(VK_VOLUME_MUTE, true)];
        let out: Vec<_> = run(&mute).into_iter().map(|(_, action)| action).collect();
        assert_eq!(out, [Some(Action::Volume(0)), None, None, Some(Action::Volume(0))]);
        // Alt+Tab ekranı açıkken de çalışır ve onu kapatmaz.
        let mut state = State::default();
        state.handle(alt(VK_TAB, true), ALL);
        assert_eq!(state.handle(alt(VK_VOLUME_UP, true), ALL), up);
        assert!(state.switching);
    }

    #[test]
    fn digits_are_typed_after_the_lock_screen_ate_the_release() {
        let out = run(&[press(VK_LWIN, true), with_win(VK_L, true), press(VK_1, true), press(VK_1, false)]);
        assert_eq!(out[2..], [(Verdict::Pass, None), (Verdict::Pass, None)]);
    }

    #[test]
    fn letters_search_while_alt_is_held() {
        let mut state = State::default();
        state.handle(alt(VK_TAB, true), ALL);
        assert_eq!(state.handle(alt(VK_C, true), ALL), (Verdict::Swallow, Some(Action::Type(VK_C.0, 0))));
        assert_eq!(state.handle(alt(VK_BACK, true), ALL).1, Some(Action::Erase));
        assert_eq!(state.handle(press(VK_MENU, false), ALL).1, Some(Action::Done));
        assert_eq!(state.handle(press(VK_C, true), ALL), (Verdict::Pass, None));
    }

    #[test]
    fn typing_goes_on_when_the_release_of_alt_was_never_seen() {
        let mut state = State::default();
        state.handle(alt(VK_TAB, true), ALL);
        assert_eq!(state.handle(press(VK_C, true), ALL), (Verdict::Pass, Some(Action::Lost)));
        assert_eq!(state.handle(press(VK_C, false), ALL), (Verdict::Pass, None));
    }

    #[test]
    fn a_sticky_switch_waits_for_enter() {
        let mut state = State { switching: true, sticky: true, ..Default::default() };
        assert_eq!(state.handle(press(VK_MENU, false), ALL), (Verdict::Pass, None));
        assert_eq!(state.handle(press(VK_RETURN, true), ALL).1, Some(Action::Done));
        assert_eq!(state.handle(press(VK_C, true), ALL), (Verdict::Pass, None));
    }

    #[test]
    fn win_v_opens_the_clipboard_history_once() {
        let mut state = State::default();
        state.handle(press(VK_LWIN, true), ALL);
        assert_eq!(state.handle(with_win(VK_V, true), ALL), (Verdict::Swallow, Some(Action::Clips)));
        assert_eq!(state.handle(with_win(VK_V, true), ALL), (Verdict::Swallow, None));
        assert_eq!(state.handle(with_win(VK_V, false), ALL), (Verdict::Swallow, None));
        assert_eq!(state.handle(press(VK_LWIN, false), ALL), (Verdict::Pass, None));
        assert_eq!(state.handle(press(VK_V, true), ALL), (Verdict::Pass, None));
        assert_eq!(state.handle(with_win(VK_OEM_PERIOD, true), ALL), (Verdict::Swallow, Some(Action::Emoji)));
        assert_eq!(state.handle(with_win(VK_OEM_PERIOD, false), ALL), (Verdict::Swallow, None));
        // Başlat Windows'taysa, Win bırakılınca açılmasın diye araya boş tuş girer.
        let only = Taken { start: false, switch: false, clips: true, volume: false };
        assert_eq!(state.handle(with_win(VK_V, true), only), (Verdict::SwallowMask, Some(Action::Clips)));
        state.handle(with_win(VK_V, false), only);
        assert_eq!(state.handle(with_win(VK_1, true), only), (Verdict::Pass, None));
    }
}
