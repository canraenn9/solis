//! Uygulamaların kendi ses seviyeleri. Yalnızca bir yerde gösterilirken
//! dinlenir; gösterilmeyince iş parçacığı biter, geriye hiçbir şey kalmaz.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::Duration;

use slint::{ModelRc, Timer, TimerMode, VecModel};
use windows::Win32::Foundation::{HWND, S_OK};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize};
use windows::core::{BOOL, GUID, Interface, PCWSTR, Ref, Result, implement};

use crate::lang::tr;
use crate::audio::Level;
use crate::{App, MixerRow, apps, catalog, gauges, icon, matching, quick, with_app};

/// Tekerlekle ayardan sonra bu kadar daha dinlenir.
const HOLD: Duration = Duration::from_secs(2);

/// Sesi olan bir uygulama. Aynı programın bütün oturumları tektir.
#[derive(Clone, Debug, PartialEq)]
struct Voice {
    /// Programın dosyası; Windows'un kendi sesleri için boş.
    path: String,
    name: String,
    volume: f32,
    muted: bool,
    /// Şu an ses çıkarıyor mu?
    active: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct State {
    voices: Vec<Voice>,
    /// Müziği çalanın sırası.
    music: Option<usize>,
}

enum Message {
    /// Bir seviye değişti, liste aynı.
    Levels,
    /// Uygulama eklendi veya gitti.
    List,
    Set(String, f32),
    Mute(String),
    /// Müziğin sesine eklenecek miktar.
    Nudge(f32),
    /// Bardaki bir simgenin sesine eklenecek miktar: dosyası ve mağaza kimliği.
    NudgeApp(String, Option<String>, f32),
    /// Müziği çalan uygulamanın kimliği.
    Music(String),
    Stop,
}

pub struct Mixer {
    worker: RefCell<Option<Sender<Message>>>,
    state: RefCell<State>,
    rows: Rc<VecModel<MixerRow>>,
    /// Kaçıncı dinleme; biten bir dinleme yenisinin yerini boşaltmasın.
    round: Cell<u32>,
    hold: Timer,
}

impl Mixer {
    pub fn new() -> Self {
        Self { worker: RefCell::default(), state: RefCell::default(), rows: Rc::default(), round: Cell::default(), hold: Timer::default() }
    }

    pub fn rows(&self) -> ModelRc<MixerRow> {
        ModelRc::from(self.rows.clone())
    }

    /// Gösteren bir yer açılınca başlar, hepsi kapanınca biter.
    pub fn sync(&self, app: &App) {
        let wanted = app.quick.shows_mixer() || app.island.shows_player(app) || self.hold.running();
        if wanted == self.worker.borrow().is_some() {
            return;
        }
        if wanted {
            let (send, receive) = channel();
            let sender = send.clone();
            let round = self.round.get().wrapping_add(1);
            self.round.set(round);
            thread::spawn(move || {
                let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
                if let Err(e) = run(&sender, receive, |state| {
                    crate::on_app(move |app| app.mixer.changed(app, state));
                }) {
                    crate::log(&format!("uygulama sesleri okunamıyor: {e}"));
                    crate::on_app(move |app| {
                        if app.mixer.round.get() == round {
                            app.mixer.worker.take();
                        }
                    });
                }
                unsafe { CoUninitialize() };
            });
            let _ = send.send(Message::Music(app.island.music_app()));
            self.worker.replace(Some(send));
        } else {
            self.send(Message::Stop);
            self.worker.replace(None);
            self.state.take();
            // Yeniden açılınca kapanmış uygulamalar bir an görünmesin.
            self.show(app);
        }
    }

    fn send(&self, message: Message) {
        if let Some(worker) = &*self.worker.borrow() {
            let _ = worker.send(message);
        }
    }

    /// Başka uygulama çalmaya başladı veya müzik bitti.
    pub fn music_changed(&self, app: &App) {
        self.sync(app);
        self.send(Message::Music(app.island.music_app()));
    }

    /// Ses aygıtı takıldı veya çıkarıldı.
    pub fn devices_changed(&self) {
        self.send(Message::List);
    }

    fn changed(&self, app: &App, state: State) {
        // Kapandıktan sonra yolda kalmış haber.
        if self.worker.borrow().is_none() {
            return;
        }
        self.state.replace(state);
        self.show(app);
    }

    pub fn show(&self, app: &App) {
        let state = self.state.borrow();
        let rows: Vec<MixerRow> = state
            .voices
            .iter()
            .map(|v| MixerRow {
                icon: if v.path.is_empty() { Default::default() } else { app.cards.icon(&v.path) },
                name: v.name.as_str().into(),
                glyph: glyph(v).into(),
                volume: v.volume,
                muted: v.muted,
            })
            .collect();
        // Satırlar yerinde değişir; sürüklenen sürgü elden kaçmasın.
        crate::cards::sync_rows(&self.rows, rows);
        app.island.show_volume(state.music.map(|i| &state.voices[i]).map(|v| (v.volume, v.muted, glyph(v))));
    }

    fn path(&self, row: usize) -> Option<String> {
        self.state.borrow().voices.get(row).map(|v| v.path.clone())
    }

    pub fn set(&self, row: usize, to: f32) {
        if let Some(path) = self.path(row) {
            self.send(Message::Set(path, to));
        }
    }

    pub fn toggle_mute(&self, row: usize) {
        if let Some(path) = self.path(row) {
            self.send(Message::Mute(path));
        }
    }

    fn music(&self) -> Option<usize> {
        self.state.borrow().music
    }

    pub fn set_music(&self, to: f32) {
        if let Some(row) = self.music() {
            self.set(row, to);
        }
    }

    pub fn toggle_music(&self) {
        if let Some(row) = self.music() {
            self.toggle_mute(row);
        }
    }

    /// Tekerlek. Panel kapalıyken de çalışsın diye dinleme kısa süre açılır.
    pub fn nudge_music(&self, app: &App, by: f32) {
        self.listen_briefly(app);
        self.send(Message::Nudge(by));
    }

    /// Bardaki simgenin üstünde çevrilen tekerlek: yalnızca o uygulamanın sesi.
    pub fn nudge_app(&self, app: &App, hwnd: HWND, by: f32) {
        let Some(path) = icon::exe_path(hwnd) else { return };
        self.listen_briefly(app);
        self.send(Message::NudgeApp(path, icon::any_id(hwnd), by));
    }

    fn listen_briefly(&self, app: &App) {
        self.hold.start(TimerMode::SingleShot, HOLD, || {
            with_app(|app| app.mixer.sync(app));
        });
        self.sync(app);
    }
}

fn glyph(voice: &Voice) -> &'static str {
    quick::volume_glyph(Level { present: true, volume: voice.volume, muted: voice.muted })
}

/// Bir programın bir ses oturumu. Bırakılınca kaydı da silinir.
struct Session {
    control: IAudioSessionControl2,
    events: IAudioSessionEvents,
    volume: ISimpleAudioVolume,
    pid: u32,
    path: String,
    name: String,
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = unsafe { self.control.UnregisterAudioSessionNotification(&self.events) };
    }
}

impl Session {
    fn read(&self) -> Option<(f32, bool, AudioSessionState)> {
        unsafe { Some((self.volume.GetMasterVolume().ok()?, self.volume.GetMute().ok()?.as_bool(), self.control.GetState().ok()?)) }
    }
}

/// Bir ses çıkışındaki yeni oturumların kaydı.
struct Watched {
    manager: IAudioSessionManager2,
    events: IAudioSessionNotification,
}

impl Drop for Watched {
    fn drop(&mut self) {
        let _ = unsafe { self.manager.UnregisterSessionNotification(&self.events) };
    }
}

fn run(send: &Sender<Message>, receive: Receiver<Message>, on_change: impl Fn(State)) -> Result<()> {
    let devices: IMMDeviceEnumerator = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }?;
    let mut names = HashMap::new();
    let mut opened = open(&devices, send, &mut names);
    let (mut id, mut music) = (String::new(), None);
    let mut last = None;
    loop {
        let voices = group(&opened.1);
        let state = State { music: voices.iter().position(|v| Some(&v.path) == music.as_ref()), voices };
        if last.as_ref() != Some(&state) {
            on_change(state.clone());
            last = Some(state);
        }
        let Ok(first) = receive.recv() else { return Ok(()) };
        let (mut reopen, mut look, mut nudge) = (false, false, 0.0);
        for message in std::iter::once(first).chain(receive.try_iter()) {
            match message {
                Message::Levels => {}
                Message::List => reopen = true,
                Message::Set(path, to) => set(&opened.1, &path, to),
                Message::Nudge(by) => nudge += by,
                Message::NudgeApp(path, id, by) => {
                    let level = of_app(&opened.1, &path, id.as_deref()).and_then(|path| {
                        let voice = group(&opened.1).into_iter().find(|v| v.path == path)?;
                        let to = (if voice.muted { 0.0 } else { voice.volume } + by).clamp(0.0, 1.0);
                        set(&opened.1, &path, to);
                        Some((quick::volume_glyph(Level { present: true, volume: to, muted: false }), to))
                    });
                    crate::on_app(move |app| app.show_app_level(level));
                }
                Message::Mute(path) => {
                    let muted = group(&opened.1).iter().any(|v| v.path == path && v.muted);
                    change(&opened.1, &path, |v, _| {
                        let _ = unsafe { v.SetMute(!muted, std::ptr::null()) };
                    });
                }
                Message::Music(new) => (id, look) = (new, true),
                Message::Stop => return Ok(()),
            }
        }
        if reopen {
            opened = open(&devices, send, &mut names);
        }
        if reopen || look {
            music = owner(&id, &opened.1);
        }
        // Her adım o anki sesin üstüne eklenir; hızlı çevrilen teker adım kaybetmez.
        if nudge != 0.0
            && let Some(path) = &music
            && let Some(voice) = group(&opened.1).iter().find(|v| v.path == *path)
        {
            set(&opened.1, path, if voice.muted { 0.0 } else { voice.volume } + nudge);
        }
    }
}

fn set(sessions: &[Session], path: &str, to: f32) {
    change(sessions, path, |v, muted| unsafe {
        if muted && to > 0.0 {
            let _ = v.SetMute(false, std::ptr::null());
        }
        let _ = v.SetMasterVolume(to.clamp(0.0, 1.0), std::ptr::null());
    });
}

fn change(sessions: &[Session], path: &str, action: impl Fn(&ISimpleAudioVolume, bool)) {
    for session in sessions.iter().filter(|s| s.path == path) {
        action(&session.volume, session.read().is_some_and(|(_, muted, _)| muted));
    }
}

/// Bütün ses çıkışlarındaki oturumlar: uygulamalar farklı çıkışlara
/// ayarlanmış olabilir. O sırada çıkarılan veya hata veren çıkış atlanır.
fn open(devices: &IMMDeviceEnumerator, send: &Sender<Message>, names: &mut HashMap<String, String>) -> (Vec<Watched>, Vec<Session>) {
    let (mut watched, mut sessions) = (Vec::new(), Vec::new());
    let processes = apps::processes();
    let outputs = || unsafe {
        let list = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        Ok::<_, windows::core::Error>((0..list.GetCount()?).filter_map(|i| list.Item(i).ok()).collect::<Vec<_>>())
    };
    for output in outputs().unwrap_or_default() {
        let mut look = || unsafe {
            let manager: IAudioSessionManager2 = output.Activate(CLSCTX_ALL, None)?;
            let events: IAudioSessionNotification = Arrivals(send.clone()).into();
            manager.RegisterSessionNotification(&events)?;
            watched.push(Watched { manager: manager.clone(), events });
            // Yeni oturum haberleri ancak liste bir kez okununca gelmeye başlar.
            let found = manager.GetSessionEnumerator()?;
            for i in 0..found.GetCount()? {
                if let Ok(control) = found.GetSession(i)
                    && let Ok(session) = listen(&control, send, &processes, names)
                {
                    sessions.push(session);
                }
            }
            Ok::<_, windows::core::Error>(())
        };
        if let Err(e) = look() {
            crate::log(&format!("bir ses çıkışı okunamadı: {e}"));
        }
    }
    (watched, sessions)
}

fn listen(control: &IAudioSessionControl, send: &Sender<Message>, processes: &HashMap<u32, (u32, String)>, names: &mut HashMap<String, String>) -> Result<Session> {
    let control: IAudioSessionControl2 = control.cast()?;
    let volume = control.cast()?;
    let system = unsafe { control.IsSystemSoundsSession() } == S_OK;
    let pid = if system { 0 } else { unsafe { control.GetProcessId() }? };
    let (owner, path) = if system { (0, String::new()) } else { program(pid, processes) };
    let name = if system {
        tr("Sistem sesleri").to_owned()
    } else {
        names.entry(path.clone()).or_insert_with(|| store_name(owner).unwrap_or_else(|| gauges::program_name(&path))).clone()
    };
    let events: IAudioSessionEvents = Changes(send.clone()).into();
    unsafe { control.RegisterAudioSessionNotification(&events) }?;
    Ok(Session { control, events, volume, pid, path, name })
}

/// Oturumun sahibi. İçinde tarayıcı gömülü uygulamalarda sesi yardımcı süreç
/// çıkarır; asıl uygulama onu başlatandır.
fn program(mut pid: u32, processes: &HashMap<u32, (u32, String)>) -> (u32, String) {
    let name = |pid: u32| processes.get(&pid).map(|(_, name)| name.clone()).unwrap_or_default();
    for _ in 0..6 {
        match processes.get(&pid) {
            Some((parent, name)) if name.eq_ignore_ascii_case("msedgewebview2.exe") => pid = *parent,
            _ => break,
        }
    }
    (pid, icon::process_path(pid).unwrap_or_else(|| name(pid)))
}

/// Mağaza uygulamalarının dosya adı kullanıcıya bir şey söylemez.
fn store_name(pid: u32) -> Option<String> {
    catalog::display_name(&format!("shell:AppsFolder\\{}", icon::package_of(pid)?))
}

fn group(sessions: &[Session]) -> Vec<Voice> {
    let mut voices: Vec<Voice> = Vec::new();
    for session in sessions {
        let Some((volume, muted, state)) = session.read().filter(|(.., state)| *state != AudioSessionStateExpired) else { continue };
        // Windows'un ses motoru; uygulama değil.
        if stem(&session.path).eq_ignore_ascii_case("audiodg") {
            continue;
        }
        let active = state == AudioSessionStateActive;
        match voices.iter_mut().find(|v| v.path == session.path) {
            // Sesi çıkan oturum, susmuş eskisinden doğru söyler.
            Some(voice) if active && !voice.active => (voice.volume, voice.muted, voice.active) = (volume, muted, true),
            Some(_) => {}
            None => voices.push(Voice { path: session.path.clone(), name: session.name.clone(), volume, muted, active }),
        }
    }
    voices.sort_by_cached_key(|v| (v.path.is_empty(), matching::fold(&v.name)));
    voices
}

/// Müziği çalan programın dosyası. `id`, uygulamanın Windows'a kendini
/// tanıttığı addır: dosya adı, mağaza kimliği veya penceresinin kimliği olabilir.
fn owner(id: &str, sessions: &[Session]) -> Option<String> {
    if id.is_empty() {
        return None;
    }
    let find = |test: &dyn Fn(&Session) -> bool| sessions.iter().find(|s| !s.path.is_empty() && test(s)).map(|s| s.path.clone());
    let from_window = || {
        let hwnd = apps::by_recency().into_iter().find(|hwnd| icon::app_id(*hwnd).as_deref() == Some(id))?;
        let path = icon::exe_path(hwnd)?;
        find(&|s| s.path.eq_ignore_ascii_case(&path))
    };
    // Kimliği hiçbirine benzemiyor ama tek ses çıkaran oysa odur.
    let only = || {
        let voices = group(sessions);
        let mut active = voices.into_iter().filter(|v| v.active && !v.path.is_empty());
        active.next().filter(|_| active.next().is_none()).map(|v| v.path)
    };
    find(&|s| is_file(id, &s.path))
        .or_else(|| find(&|s| icon::package_of(s.pid).as_deref() == Some(id)))
        .or_else(from_window)
        .or_else(|| find(&|s| resembles(id, &s.path)))
        .or_else(only)
}

/// Bardaki uygulamanın sesi hangi programın adına çıkıyor?
fn of_app(sessions: &[Session], path: &str, id: Option<&str>) -> Option<String> {
    let find = |test: &dyn Fn(&Session) -> bool| sessions.iter().find(|s| !s.path.is_empty() && test(s)).map(|s| s.path.clone());
    find(&|s| s.path.eq_ignore_ascii_case(path)).or_else(|| find(&|s| id.is_some() && icon::package_of(s.pid).as_deref() == id))
}

fn stem(path: &str) -> &str {
    let file = path.rsplit('\\').next().unwrap_or(path);
    file.rsplit_once('.').map_or(file, |(stem, _)| stem)
}

fn is_file(id: &str, path: &str) -> bool {
    let stem = stem(path);
    id.eq_ignore_ascii_case(stem) || id.eq_ignore_ascii_case(&format!("{stem}.exe"))
}

/// "OperaSoftware.OperaGXWebBrowser" ile "opera.exe" gibi.
fn resembles(id: &str, path: &str) -> bool {
    let stem = stem(path).to_lowercase();
    stem.len() >= 4 && id.to_lowercase().contains(&stem)
}

#[implement(IAudioSessionNotification)]
struct Arrivals(Sender<Message>);

impl IAudioSessionNotification_Impl for Arrivals_Impl {
    fn OnSessionCreated(&self, _: Ref<IAudioSessionControl>) -> Result<()> {
        let _ = self.0.send(Message::List);
        Ok(())
    }
}

#[implement(IAudioSessionEvents)]
struct Changes(Sender<Message>);

impl IAudioSessionEvents_Impl for Changes_Impl {
    fn OnDisplayNameChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnIconPathChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnSimpleVolumeChanged(&self, _: f32, _: BOOL, _: *const GUID) -> Result<()> {
        let _ = self.0.send(Message::Levels);
        Ok(())
    }
    fn OnChannelVolumeChanged(&self, _: u32, _: *const f32, _: u32, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnGroupingParamChanged(&self, _: *const GUID, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnStateChanged(&self, state: AudioSessionState) -> Result<()> {
        let _ = self.0.send(if state == AudioSessionStateExpired { Message::List } else { Message::Levels });
        Ok(())
    }
    fn OnSessionDisconnected(&self, _: AudioSessionDisconnectReason) -> Result<()> {
        let _ = self.0.send(Message::List);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn music_apps_are_recognized_by_their_id() {
        assert!(is_file("Spotify.exe", "C:\\Users\\x\\Spotify\\Spotify.exe"));
        assert!(is_file("MSEdge", "C:\\Program Files\\Edge\\msedge.exe"));
        assert!(!is_file("Chrome", "C:\\discord.exe"));
        assert!(resembles("OperaSoftware.OperaGXWebBrowser.1", "C:\\Opera GX\\opera.exe"));
        // Kısa adlar her kimliğin içinde geçebilir.
        assert!(!resembles("Contoso.Vlchat", "C:\\vlc.exe"));
    }

    #[test]
    fn helpers_are_named_after_the_program_that_started_them() {
        let name = |n: &str| n.to_owned();
        let missing = u32::MAX - 7;
        let processes = HashMap::from([
            (missing - 1, (missing, name("msedgewebview2.exe"))),
            (missing, (1, name("sohbet.exe"))),
        ]);
        assert_eq!(program(missing - 1, &processes), (missing, name("sohbet.exe")));
    }

    /// Gerçek ses oturumlarını listeler ve yalnızca bu sürecin kendi sesini değiştirir.
    /// `cargo test sessions_answer -- --ignored --nocapture`
    #[test]
    #[ignore = "ses çıkışı ister"]
    fn sessions_answer() {
        use windows::Win32::Media::Audio::{PlaySoundW, SND_ALIAS, SND_ASYNC, SND_LOOP};
        use windows::core::w;
        let (send, receive) = channel();
        let (report, states) = channel();
        let worker = send.clone();
        thread::spawn(move || {
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            run(&worker, receive, |state| drop(report.send(state))).unwrap();
        });
        let wait = |what: &str, done: &dyn Fn(&State) -> bool| loop {
            let state = states.recv_timeout(Duration::from_secs(5)).unwrap_or_else(|_| panic!("{what} gelmedi"));
            if done(&state) {
                return state;
            }
        };
        for voice in &wait("liste", &|_| true).voices {
            println!("{} | {} | {:.2} {} {}", voice.name, stem(&voice.path), voice.volume, voice.muted, voice.active);
        }
        let own = std::env::current_exe().unwrap().to_string_lossy().into_owned();
        let level = |state: &State| state.voices.iter().find(|v| v.path.eq_ignore_ascii_case(&own)).map(|v| (v.path.clone(), v.volume, v.muted));
        // Sesi duyulmasın diye önce kısılır, sonra seviyesi oynatılır.
        let _ = unsafe { PlaySoundW(w!("SystemAsterisk"), None, SND_ALIAS | SND_ASYNC | SND_LOOP) };
        let (path, ..) = level(&wait("yeni oturum", &|s| level(s).is_some())).unwrap();
        send.send(Message::Set(path.clone(), 0.02)).unwrap();
        wait("seviye", &|s| level(s).is_some_and(|(_, v, _)| (v - 0.02).abs() < 0.01));
        send.send(Message::Mute(path.clone())).unwrap();
        wait("sessiz", &|s| level(s).is_some_and(|(.., muted)| muted));
        send.send(Message::Music(own.rsplit('\\').next().unwrap().into())).unwrap();
        let state = wait("müzik", &|s| s.music.is_some());
        assert_eq!(state.voices[state.music.unwrap()].path, path);
        send.send(Message::Set(path.clone(), 1.0)).unwrap();
        wait("geri alma", &|s| level(s).is_some_and(|(_, v, muted)| v > 0.99 && !muted));
        let _ = unsafe { PlaySoundW(PCWSTR::null(), None, Default::default()) };
        send.send(Message::Stop).unwrap();
    }
}
