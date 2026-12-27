//! Telefon: KDE Connect'in açık protokolüyle konuşur, telefonda o uygulama
//! kurulu olur. Bağlantı ev ağının içinde ve şifrelidir, araya sunucu girmez.
//! Kullanıcı eşleştirmeyi başlatana kadar hiçbir kapı açılmaz.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket};
use std::os::windows::io::AsRawSocket;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use slint::{Image, Timer, TimerMode};
use windows::Win32::Networking::WinSock::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::Win32::UI::Shell::{FOS_ALLOWMULTISELECT, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH};

use crate::apple::Apple;
use crate::cards::line;
use crate::lang::tr;
use crate::notice::News;
use crate::store::Store;
use crate::tls::{Identity, Reader, Side, Tls, Writer, public_key};
use crate::widgets::Card;
use crate::{App, CardState, Line, catalog, mime, on_app};

const PORT: u16 = 1716;
const VERSION: i64 = 8;
const WAIT: Duration = Duration::from_secs(10);
/// Bir paketin en uzun hali.
const LONGEST: u64 = 1 << 20;
/// Aynı anda el sıkışan yabancı bağlantı sayısı.
const CROWD: usize = 8;
const KEPT: usize = 60;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    id: String,
    certificate: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    phone: Option<Phone>,
    #[serde(skip_serializing_if = "Option::is_none")]
    iphone: Option<Iphone>,
}

/// Bildirimleri Bluetooth'la gelen iPhone.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Iphone {
    id: String,
    name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Phone {
    id: String,
    name: String,
    certificate: String,
}

/// Bağlantı iş parçacıklarının gördüğü.
struct Shared {
    identity: Identity,
    /// Kendimizi tanıtan paket.
    hello: String,
    id: String,
    trusted: Mutex<Option<Phone>>,
    seeking: AtomicBool,
    joined: Mutex<Vec<String>>,
    crowd: AtomicUsize,
}

impl Shared {
    fn trusted(&self) -> Option<Phone> {
        self.trusted.lock().ok().and_then(|p| p.clone())
    }

    /// Bu kimlikle konuşulur mu? Eşleşme aranmıyorsa yalnızca bilinen telefonla.
    fn welcomes(&self, id: &str) -> bool {
        id != self.id && (self.trusted().is_some_and(|p| p.id == id) || self.seeking.load(Ordering::SeqCst))
    }

    /// Bağlantıyı açan taraf kimi aradığını da söyler; başkasına düşerse karşıdaki kapatır.
    fn hello_to(&self, found: &Peer) -> String {
        let mut packet: Value = serde_json::from_str(&self.hello).unwrap_or_default();
        packet["body"]["targetDeviceId"] = found.id.as_str().into();
        packet["body"]["targetProtocolVersion"] = found.version.into();
        packet.to_string() + "\n"
    }

    fn is_joined(&self, id: &str) -> bool {
        self.joined.lock().is_ok_and(|all| all.iter().any(|i| i == id))
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

pub fn seconds() -> i64 {
    now() as i64
}

/// Telefona yeni düşen bildirimi barın üstünde gösterir.
pub fn announce_notice(app: &App, notice: &Notice) {
    let detail = if notice.title.is_empty() { notice.text.clone() } else { format!("{}: {}", notice.title, notice.text) };
    app.notice.show(app, News { glyph: "\u{E8EA}", name: notice.app.clone(), detail: detail.replace('\n', " "), hue: 150.0, action: Some((tr("Aç"), |app| app.inbox.open(app))), ..Default::default() });
}

fn packet(kind: &str, body: Value) -> String {
    json!({ "id": now() * 1000, "type": format!("kdeconnect.{kind}"), "body": body }).to_string() + "\n"
}

/// Deneme kopyası yalnızca kendi bilgisayarını duyar; ağ izni de sordurmaz.
fn door() -> Ipv4Addr {
    if crate::autostart::testing() { Ipv4Addr::LOCALHOST } else { Ipv4Addr::UNSPECIFIED }
}

fn device_name() -> String {
    let name = std::env::var("COMPUTERNAME").unwrap_or_default();
    let name: String = name.chars().filter(|c| !"\"',;:.!?()[]<>".contains(*c) && !c.is_control()).take(32).collect();
    if name.trim().is_empty() { "Solis".into() } else { name.trim().into() }
}

#[derive(Clone, Debug, PartialEq)]
struct Peer {
    id: String,
    name: String,
    port: u16,
    version: i64,
}

/// Karşıdakinin tanıtım paketi.
fn peer(line: &str) -> Option<Peer> {
    let packet: Value = serde_json::from_str(line).ok()?;
    let body = packet.get("body").filter(|_| packet["type"] == "kdeconnect.identity")?;
    let id = body["deviceId"].as_str()?;
    if !(32..=38).contains(&id.len()) || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
        return None;
    }
    let name: String = body["deviceName"].as_str().unwrap_or_default().chars().filter(|c| !c.is_control()).take(32).collect();
    Some(Peer {
        id: id.into(),
        name: if name.trim().is_empty() { tr("Telefon").into() } else { name.trim().into() },
        port: body["tcpPort"].as_u64().filter(|p| (1714..=1764).contains(p)).unwrap_or(PORT as u64) as u16,
        version: body["protocolVersion"].as_i64().unwrap_or_default(),
    })
}

/// Tanıtım paketi başka bir aygıtı arıyorsa cevap verilmez.
fn is_for(line: &str, id: &str) -> bool {
    let packet: Value = serde_json::from_str(line).unwrap_or_default();
    packet["body"]["targetDeviceId"].as_str().is_none_or(|target| target == id)
        && packet["body"]["targetProtocolVersion"].as_i64().is_none_or(|version| version == VERSION)
}

/// Şifreden önceki tek satır; fazladan okunan bayt el sıkışmayı bozar.
fn first_line(stream: &mut TcpStream) -> io::Result<String> {
    let mut line = Vec::new();
    let mut byte = [0];
    while line.len() < 8192 {
        stream.read_exact(&mut byte)?;
        if byte[0] == b'\n' {
            return String::from_utf8(line).map_err(io::Error::other);
        }
        line.push(byte[0]);
    }
    Err(io::ErrorKind::InvalidData.into())
}

/// Sessizce kopan telefon, soru sormadan Windows tarafından fark edilsin.
fn keep_alive(stream: &TcpStream) {
    let settings = tcp_keepalive { onoff: 1, keepalivetime: 30_000, keepaliveinterval: 5_000 };
    let mut size = 0;
    unsafe {
        WSAIoctl(SOCKET(stream.as_raw_socket() as _), SIO_KEEPALIVE_VALS, Some((&raw const settings).cast()), size_of::<tcp_keepalive>() as u32, None, 0, &mut size, None, None);
    }
}

/// Şifreli konuşmaya geçer, iki taraf kendini bir daha tanıtır.
fn greet(shared: &Arc<Shared>, stream: TcpStream, plain: Peer, serves: bool) -> io::Result<()> {
    if plain.version < VERSION {
        if shared.seeking.load(Ordering::SeqCst) {
            on_app(|app| app.link.say(app, tr("Telefondaki KDE Connect eski, önce onu güncelle")));
        }
        return Ok(());
    }
    let address = stream.peer_addr()?.ip();
    let side = if serves { Side::Server(&shared.identity) } else { Side::Client(&shared.identity) };
    let tls = Tls::new(stream, side)?;
    let certificate = mime::base64(&tls.peer().ok_or(io::ErrorKind::PermissionDenied)?);
    let Tls { reader, mut writer } = tls;
    let mut reader = BufReader::new(reader);
    writer.write_all(shared.hello.as_bytes())?;
    let found = read_packet(&mut reader)?.and_then(|line| peer(&line)).ok_or(io::ErrorKind::InvalidData)?;
    let stranger = match shared.trusted() {
        // Kimliği aynı, sertifikası başka: bu bizim telefon değil.
        Some(phone) if phone.id == found.id => phone.certificate != certificate,
        _ => !shared.seeking.load(Ordering::SeqCst),
    };
    if found.id != plain.id || found.version != plain.version || stranger {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let stream = reader.get_ref().stream();
    stream.set_read_timeout(None)?;
    keep_alive(stream);
    let (out, orders) = channel();
    let wire = Wire { turn: TURN.fetch_add(1, Ordering::SeqCst), out, name: found.name.clone(), certificate, address, stream: stream.try_clone()? };
    let turn = wire.turn;
    if let Ok(mut all) = shared.joined.lock() {
        all.push(found.id.clone());
    }
    std::thread::spawn(move || write_all(writer, orders));
    let id = found.id.clone();
    on_app(move |app| app.link.joined(app, id, wire));
    let result = listen(&mut reader, &found.id, turn);
    if let Ok(mut all) = shared.joined.lock()
        && let Some(at) = all.iter().position(|i| *i == found.id)
    {
        all.swap_remove(at);
    }
    on_app(move |app| app.link.left(app, &found.id, turn));
    result
}

static TURN: AtomicUsize = AtomicUsize::new(1);

fn read_packet(from: &mut impl BufRead) -> io::Result<Option<String>> {
    let mut line = Vec::new();
    if from.take(LONGEST).read_until(b'\n', &mut line)? == 0 {
        return Ok(None);
    }
    if line.pop() != Some(b'\n') {
        return Err(io::ErrorKind::InvalidData.into());
    }
    String::from_utf8(line).map(Some).map_err(io::Error::other)
}

fn listen(reader: &mut BufReader<Reader>, id: &str, turn: usize) -> io::Result<()> {
    while let Some(line) = read_packet(reader)? {
        let Ok(packet) = serde_json::from_str::<Value>(&line) else { continue };
        let id = id.to_owned();
        on_app(move |app| app.link.heard(app, &id, turn, packet));
    }
    Ok(())
}

fn write_all(mut writer: Writer, orders: Receiver<String>) {
    for order in orders {
        if writer.write_all(order.as_bytes()).is_err() {
            return;
        }
    }
    writer.close();
}

/// Tek bağlantının başından sonuna, kendi iş parçacığında.
fn visit(shared: &Arc<Shared>, work: impl FnOnce(&Arc<Shared>) -> io::Result<()> + Send + 'static) {
    if shared.crowd.fetch_add(1, Ordering::SeqCst) >= CROWD {
        shared.crowd.fetch_sub(1, Ordering::SeqCst);
        return;
    }
    let shared = shared.clone();
    std::thread::spawn(move || {
        if let Err(e) = work(&shared) {
            crate::log(&format!("telefon bağlantısı bitti: {e}"));
        }
        shared.crowd.fetch_sub(1, Ordering::SeqCst);
    });
}

fn ready(stream: TcpStream) -> io::Result<TcpStream> {
    stream.set_read_timeout(Some(WAIT))?;
    stream.set_write_timeout(Some(WAIT))?;
    stream.set_nodelay(true)?;
    Ok(stream)
}

/// Bağlantı kapılarını açar. Windows burada güvenlik duvarı iznini sorar.
fn open_doors(shared: Arc<Shared>, udp: UdpSocket, tcp: TcpListener) {
    let own = shared.clone();
    std::thread::spawn(move || {
        for stream in tcp.incoming().flatten() {
            visit(&own, move |shared| {
                let mut stream = ready(stream)?;
                let line = first_line(&mut stream)?;
                if !is_for(&line, &shared.id) {
                    return Ok(());
                }
                match peer(&line) {
                    Some(found) if shared.welcomes(&found.id) => greet(shared, stream, found, false),
                    _ => Ok(()),
                }
            });
        }
    });
    std::thread::spawn(move || {
        let mut buffer = [0u8; 8192];
        loop {
            // Uzaktaki kapının kapalı olması bir sonraki okumada hata gibi görünür.
            let Ok((size, from)) = udp.recv_from(&mut buffer) else {
                std::thread::sleep(Duration::from_millis(200));
                continue;
            };
            let Some(found) = std::str::from_utf8(&buffer[..size]).ok().and_then(peer) else { continue };
            if !shared.welcomes(&found.id) || shared.is_joined(&found.id) {
                continue;
            }
            visit(&shared, move |shared| {
                let mut stream = ready(TcpStream::connect_timeout(&SocketAddr::new(from.ip(), found.port), WAIT)?)?;
                stream.write_all(shared.hello_to(&found).as_bytes())?;
                greet(shared, stream, found, true)
            });
        }
    });
}

/// Ağdaki telefonlara burada olduğumuzu bir kez duyurur.
fn announce(shared: &Shared) {
    if crate::autostart::testing() {
        return;
    }
    let hello = shared.hello.clone();
    std::thread::spawn(move || {
        let host = std::env::var("COMPUTERNAME").unwrap_or_default();
        let own = (host.as_str(), 0).to_socket_addrs().map(|all| all.map(|a| a.ip()).filter(IpAddr::is_ipv4).collect::<Vec<_>>());
        for address in own.unwrap_or_else(|_| vec![Ipv4Addr::UNSPECIFIED.into()]) {
            let _ = UdpSocket::bind((address, 0)).and_then(|socket| {
                socket.set_broadcast(true)?;
                socket.send_to(hello.as_bytes(), (Ipv4Addr::BROADCAST, PORT))
            });
        }
    });
}

/// İki ekranda da aynı görünen onay kodu.
fn verification(own: &[u8], other: &[u8], timestamp: u64) -> Option<String> {
    let (a, b) = (public_key(own)?, public_key(other)?);
    let (first, second) = if a < b { (b, a) } else { (a, b) };
    let all = [first, second, timestamp.to_string().into_bytes()].concat();
    let hash = crate::tls::sha256(&all);
    Some(hash[..4].iter().map(|b| format!("{b:02X}")).collect())
}

struct Wire {
    turn: usize,
    out: Sender<String>,
    name: String,
    certificate: String,
    address: IpAddr,
    stream: TcpStream,
}

impl Wire {
    fn send(&self, kind: &str, body: Value) {
        let _ = self.out.send(packet(kind, body));
    }
}

struct Pairing {
    id: String,
    key: String,
    /// Eşleşmeyi telefon istedi, burada onaylanacak.
    from_phone: bool,
}

#[derive(Clone, Default)]
pub struct Notice {
    pub id: String,
    pub app: String,
    pub title: String,
    pub text: String,
    /// 1970'ten beri saniye.
    pub time: i64,
    /// Cevap yazılabiliyorsa telefonun verdiği ad.
    pub reply: Option<String>,
    pub icon: Image,
}

pub struct Link {
    pub apple: Apple,
    store: Store<Saved>,
    shared: RefCell<Option<Arc<Shared>>>,
    wires: RefCell<HashMap<String, Wire>>,
    pairing: RefCell<Option<Pairing>>,
    notices: RefCell<Vec<Notice>>,
    battery: Cell<Option<(i32, bool)>>,
    status: RefCell<String>,
    seeking: Cell<bool>,
    /// Cevap yazılan bildirim.
    answering: RefCell<Option<String>>,
    seek_timer: Timer,
    pair_timer: Timer,
}

impl Link {
    pub fn new(dir: &Path) -> Self {
        Self {
            apple: Apple::default(),
            store: Store::new(dir, "phone.toml", "telefon"),
            shared: RefCell::default(),
            wires: RefCell::default(),
            pairing: RefCell::default(),
            notices: RefCell::default(),
            battery: Cell::default(),
            status: RefCell::default(),
            seeking: Cell::default(),
            answering: RefCell::default(),
            seek_timer: Timer::default(),
            pair_timer: Timer::default(),
        }
    }

    /// Eşleşmiş telefon varsa bağlantıyı bekler.
    pub fn start(&self, app: &App) {
        if self.phone().is_some() {
            self.open(app);
        }
        if let Some(iphone) = self.iphone() {
            self.apple.connect(iphone.id);
        }
    }

    fn iphone(&self) -> Option<Iphone> {
        self.store.get().iphone.clone()
    }

    /// Windows'la eşleşmiş iPhone aranınca ne bulundu.
    pub fn apple_found(&self, app: &App, found: Option<(String, String)>) {
        let Some((id, name)) = found else {
            return self.say(app, tr("iPhone bulunamadı. Bluetooth sayfasından eşle, telefonda bildirimlere izin ver, sonra yeniden dene."));
        };
        self.apple.connect(id.clone());
        self.store.change(|saved| saved.iphone = Some(Iphone { id, name }));
        self.say(app, "");
    }

    pub fn phone(&self) -> Option<Phone> {
        self.store.get().phone.clone()
    }

    fn with_phone<T>(&self, action: impl FnOnce(&Wire) -> T) -> Option<T> {
        let id = self.phone()?.id;
        self.wires.borrow().get(&id).map(action)
    }

    /// Telefon aranıyor ya da kod onayı bekleniyor; kart o sırada kapanmaz.
    pub fn is_busy(&self) -> bool {
        self.seeking.get() || self.pairing.borrow().is_some()
    }

    pub fn is_near(&self) -> bool {
        self.with_phone(|_| ()).is_some()
    }

    pub fn battery(&self) -> Option<(i32, bool)> {
        self.battery.get().filter(|_| self.is_near())
    }

    /// Kapılar ilk gereken anda açılır. Sertifika arka planda hazırlanır.
    fn open(&self, app: &App) {
        if let Some(shared) = self.shared.borrow().as_ref() {
            return announce(shared);
        }
        let saved = self.store.get().clone();
        catalog::worker(move || {
            let made = prepare(&saved);
            on_app(move |app| match made {
                Ok((shared, id, certificate)) => {
                    let link = &app.link;
                    if link.shared.borrow().is_some() {
                        return;
                    }
                    link.store.change(|saved| (saved.id, saved.certificate) = (id, certificate));
                    shared.seeking.store(link.seeking.get(), Ordering::SeqCst);
                    announce(&shared);
                    link.shared.replace(Some(shared));
                }
                Err(e) => {
                    crate::log(&format!("telefon bağlantısı açılamadı: {e}"));
                    app.link.say(app, tr("Bağlantı açılamadı, KDE Connect bu bilgisayarda da açık olabilir"));
                }
            });
        });
        self.draw(app);
    }

    pub fn network_changed(&self) {
        if self.phone().is_some() && !self.is_near()
            && let Some(shared) = self.shared.borrow().as_ref()
        {
            announce(shared);
        }
    }

    fn seek(&self, app: &App, on: bool) {
        self.seeking.set(on);
        if let Some(shared) = self.shared.borrow().as_ref() {
            shared.seeking.store(on, Ordering::SeqCst);
        }
        if !on {
            self.seek_timer.stop();
            // Eşleşmeyen aygıtlarla bağ kesilir.
            let known = self.phone().map(|p| p.id);
            self.wires.borrow_mut().retain(|id, wire| Some(id) == known.as_ref() || wire.stream.shutdown(Shutdown::Both).is_err());
            self.pairing.take();
            return;
        }
        self.open(app);
        // Yalnızca kart açıkken, telefon bulunana kadar; unutulan arama üç dakikada biter.
        let calls = Cell::new(0);
        self.seek_timer.start(TimerMode::Repeated, Duration::from_secs(4), move || {
            calls.set(calls.get() + 1);
            crate::with_app(|app| {
                if calls.get() > 45 {
                    app.link.seek(app, false);
                    app.link.say(app, "");
                    return app.island.close_if_left();
                }
                if let Some(shared) = app.link.shared.borrow().as_ref().filter(|_| app.link.wires.borrow().is_empty()) {
                    announce(shared);
                }
            });
        });
    }

    /// Kart kapandı.
    pub fn leave(&self, app: &App) {
        self.answering.take();
        self.status.take();
        if self.seeking.get() {
            self.seek(app, false);
        }
    }

    fn joined(&self, app: &App, id: String, wire: Wire) {
        let ours = self.phone().is_some_and(|p| p.id == id);
        if !ours && !self.seeking.get() {
            let _ = wire.stream.shutdown(Shutdown::Both);
            return;
        }
        if ours {
            self.notices.borrow_mut().clear();
            wire.send("notification.request", json!({ "request": true }));
            let name = wire.name.clone();
            self.store.change(|saved| {
                if let Some(phone) = &mut saved.phone {
                    phone.name = name;
                }
            });
        }
        if let Some(old) = self.wires.borrow_mut().insert(id, wire) {
            let _ = old.stream.shutdown(Shutdown::Both);
        }
        self.say(app, "");
    }

    fn left(&self, app: &App, id: &str, turn: usize) {
        if self.wires.borrow().get(id).is_none_or(|w| w.turn != turn) {
            return;
        }
        self.wires.borrow_mut().remove(id);
        if self.pairing.borrow().as_ref().is_some_and(|p| p.id == id) {
            self.pairing.take();
        }
        if self.phone().is_some_and(|p| p.id == id) {
            // Uzaktaki bildirimler artık yönetilemez.
            self.notices.borrow_mut().clear();
            self.battery.set(None);
        }
        self.draw(app);
    }

    fn heard(&self, app: &App, id: &str, turn: usize, packet: Value) {
        if self.wires.borrow().get(id).is_none_or(|w| w.turn != turn) {
            return;
        }
        let body = &packet["body"];
        let kind = packet["type"].as_str().unwrap_or_default().strip_prefix("kdeconnect.").unwrap_or_default();
        if kind == "pair" {
            return self.pair_heard(app, id, body);
        }
        // Eşleşmemiş aygıtın başka hiçbir isteği dinlenmez.
        if self.phone().is_none_or(|p| p.id != id) {
            return;
        }
        match kind {
            "battery" => {
                let charge = body["currentCharge"].as_i64().filter(|c| (0..=100).contains(c));
                self.battery.set(charge.map(|c| (c as i32, body["isCharging"].as_bool().unwrap_or_default())));
                self.draw(app);
            }
            "notification" => self.noticed(app, &packet),
            _ => {}
        }
    }

    fn noticed(&self, app: &App, packet: &Value) {
        let body = &packet["body"];
        // Bazı sürümler doğruyu yazıyla gönderir.
        let is = |name: &str| body[name].as_bool().unwrap_or_else(|| body[name].as_str() == Some("true"));
        let Some(id) = body["id"].as_str().map(str::to_owned) else { return };
        if is("isCancel") {
            self.notices.borrow_mut().retain(|n| n.id != id);
            return self.draw(app);
        }
        let text = |name: &str, longest: usize| body[name].as_str().unwrap_or_default().chars().filter(|c| !c.is_control() || *c == '\n').take(longest).collect::<String>();
        let mut notice = Notice {
            app: text("appName", 60),
            title: text("title", 200),
            text: text("text", 2000),
            time: body["time"].as_str().and_then(|t| t.parse::<i64>().ok()).or_else(|| body["time"].as_i64()).map_or_else(|| now() as i64, |ms| ms / 1000),
            reply: body["requestReplyId"].as_str().filter(|r| !r.is_empty()).map(str::to_owned),
            icon: Image::default(),
            id,
        };
        if notice.title.is_empty() && notice.text.is_empty() {
            notice.text = text("ticker", 2000);
        }
        if notice.title.is_empty() && notice.text.is_empty() {
            return;
        }
        let mut all = self.notices.borrow_mut();
        let old = all.iter().position(|n| n.id == notice.id).map(|at| all.remove(at));
        let same = old.as_ref().is_some_and(|o| o.title == notice.title && o.text == notice.text);
        if let Some(old) = old {
            notice.icon = old.icon;
        }
        let bare = notice.icon.size().width == 0;
        all.insert(0, notice.clone());
        all.sort_by_key(|n| std::cmp::Reverse(n.time));
        all.truncate(KEPT);
        drop(all);
        if bare {
            self.fetch_icon(packet, notice.id.clone());
        }
        // Bağlanınca topluca gelen eski bildirimler yeniden haber verilmez.
        if !is("silent") && !same {
            announce_notice(app, &notice);
        }
        self.draw(app);
    }

    /// Uygulamanın simgesi telefondan ayrı bir bağlantıyla alınır.
    fn fetch_icon(&self, packet: &Value, id: String) {
        let size = packet["payloadSize"].as_u64().filter(|s| (1..=LONGEST).contains(s));
        let port = packet["payloadTransferInfo"]["port"].as_u64().and_then(|p| u16::try_from(p).ok());
        let (Some(size), Some(port), Some(shared)) = (size, port, self.shared.borrow().clone()) else { return };
        let Some((address, certificate)) = self.with_phone(|w| (w.address, w.certificate.clone())) else { return };
        std::thread::spawn(move || {
            let read = || -> io::Result<Vec<u8>> {
                let stream = ready(TcpStream::connect_timeout(&SocketAddr::new(address, port), WAIT)?)?;
                let mut tls = Tls::new(stream, Side::Client(&shared.identity))?;
                if tls.peer().map(|c| mime::base64(&c)) != Some(certificate) {
                    return Err(io::ErrorKind::PermissionDenied.into());
                }
                let mut bytes = vec![0; size as usize];
                tls.reader.read_exact(&mut bytes)?;
                Ok(bytes)
            };
            if let Ok(bytes) = read() {
                on_app(move |app| {
                    let Ok(image) = Image::load_from_data(&bytes, None) else { return };
                    let image = crate::icon::fit(&image, 30.0);
                    if let Some(notice) = app.link.notices.borrow_mut().iter_mut().find(|n| n.id == id) {
                        notice.icon = image;
                    }
                    app.link.draw(app);
                });
            }
        });
    }

    fn pair_heard(&self, app: &App, id: &str, body: &Value) {
        let wants = body["pair"].as_bool().unwrap_or_default();
        let ours = self.phone().is_some_and(|p| p.id == id);
        if !wants {
            self.pair_timer.stop();
            if ours {
                self.forget(app, false);
                return self.say(app, tr("Telefon eşleşmeyi kaldırdı"));
            }
            self.pairing.take();
            return self.say(app, tr("Telefon isteği kabul etmedi"));
        }
        let asked = self.pairing.borrow().as_ref().is_some_and(|p| p.id == id && !p.from_phone);
        if asked {
            return self.paired(app, id);
        }
        let timestamp = body["timestamp"].as_u64().unwrap_or_default();
        if !self.seeking.get() {
            return;
        }
        if timestamp.abs_diff(now()) > 1800 {
            return self.say(app, tr("Telefonun saati bilgisayarınkinden farklı, eşleşme yapılamadı"));
        }
        if let Some(key) = self.key(id, timestamp) {
            self.pairing.replace(Some(Pairing { id: id.into(), key, from_phone: true }));
            self.say(app, "");
        }
    }

    fn key(&self, id: &str, timestamp: u64) -> Option<String> {
        let own = self.shared.borrow().as_ref()?.identity.der();
        let other = mime::from_base64(self.wires.borrow().get(id)?.certificate.as_bytes());
        verification(&own, &other, timestamp)
    }

    fn paired(&self, app: &App, id: &str) {
        let Some(phone) = self.wires.borrow().get(id).map(|w| Phone { id: id.into(), name: w.name.clone(), certificate: w.certificate.clone() }) else { return };
        self.pair_timer.stop();
        self.pairing.take();
        if let Some(shared) = self.shared.borrow().as_ref()
            && let Ok(mut trusted) = shared.trusted.lock()
        {
            *trusted = Some(phone.clone());
        }
        self.store.change(|saved| saved.phone = Some(phone));
        self.seek(app, false);
        self.with_phone(|w| w.send("notification.request", json!({ "request": true })));
        self.say(app, "");
    }

    fn forget(&self, app: &App, tell: bool) {
        if tell {
            self.with_phone(|w| w.send("pair", json!({ "pair": false })));
        }
        if let Some(shared) = self.shared.borrow().as_ref()
            && let Ok(mut trusted) = shared.trusted.lock()
        {
            *trusted = None;
        }
        self.store.change(|saved| saved.phone = None);
        // Kuyruktaki son söz gitsin diye bağlantı yazarın elinde kapanır.
        self.wires.borrow_mut().clear();
        self.notices.borrow_mut().clear();
        self.battery.set(None);
        self.draw(app);
    }

    pub fn act(&self, app: &App, which: usize) {
        match which {
            0 => self.seek(app, true),
            1 => {
                let accepted = self.pairing.borrow().as_ref().filter(|p| p.from_phone).map(|p| p.id.clone());
                if let Some(id) = accepted {
                    if let Some(wire) = self.wires.borrow().get(&id) {
                        wire.send("pair", json!({ "pair": true }));
                    }
                    return self.paired(app, &id);
                }
            }
            2 => {
                self.pair_timer.stop();
                if let Some(pairing) = self.pairing.take()
                    && let Some(wire) = self.wires.borrow().get(&pairing.id)
                {
                    wire.send("pair", json!({ "pair": false }));
                }
            }
            3 => {
                let rang = self.with_phone(|w| w.send("findmyphone.request", json!({}))).is_some();
                return self.say(app, if rang { tr("Telefon çalıyor") } else { tr("Telefon bağlı değil") });
            }
            4 => return self.pick(app),
            5 => {
                self.apple.stop();
                self.store.change(|saved| saved.iphone = None);
                return self.forget(app, true);
            }
            6 => return crate::search::open("https://play.google.com/store/apps/details?id=org.kde.kdeconnect_tp", false),
            8 => return crate::search::open("ms-settings:bluetooth", false),
            9 => {
                self.apple.look();
            }
            10 => return crate::search::open("https://apps.apple.com/app/id1580245991", false),
            _ => self.seek(app, false),
        }
        self.say(app, "");
    }

    /// Bulunan aygıtlardan birine eşleşme isteği yollar.
    pub fn choose(&self, app: &App, row: usize) {
        if self.stage() == 4 {
            let id = self.notices().get(row).map(|n| n.id.clone());
            if let Some(id) = id {
                self.answer(app, &id);
            }
            return;
        }
        let Some(id) = self.found().get(row).map(|(id, _)| id.clone()) else { return };
        let timestamp = now();
        let Some(key) = self.key(&id, timestamp) else { return };
        if let Some(wire) = self.wires.borrow().get(&id) {
            wire.send("pair", json!({ "pair": true, "timestamp": timestamp }));
        }
        self.pairing.replace(Some(Pairing { id, key, from_phone: false }));
        self.pair_timer.start(TimerMode::SingleShot, Duration::from_secs(30), || {
            crate::with_app(|app| {
                app.link.pairing.take();
                app.link.say(app, tr("Telefon cevap vermedi"));
            });
        });
        self.say(app, "");
    }

    fn found(&self) -> Vec<(String, String)> {
        let mut found: Vec<_> = self.wires.borrow().iter().map(|(id, w)| (id.clone(), w.name.clone())).collect();
        found.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
        found
    }

    /// İki yoldan gelenler, yenisi üstte.
    pub fn notices(&self) -> Vec<Notice> {
        let mut all = self.notices.borrow().clone();
        all.extend(self.apple.notices());
        all.sort_by_key(|n| std::cmp::Reverse(n.time));
        all
    }

    /// Kartın hangi yüzü açık: 0 başlangıç, 1 arama, 2-3 kod onayı, 4 bağlı telefon.
    fn stage(&self) -> i32 {
        match (self.phone(), &*self.pairing.borrow()) {
            (Some(_), _) => 4,
            (None, Some(p)) if p.from_phone => 3,
            (None, Some(_)) => 2,
            _ if self.seeking.get() => 1,
            _ if self.iphone().is_some() => 4,
            _ => 0,
        }
    }

    /// Cevap yazılacak bildirimi açar ya da kapatır.
    pub fn answer(&self, app: &App, id: &str) {
        let can = self.notices.borrow().iter().any(|n| n.id == id && n.reply.is_some());
        let open = self.answering.borrow().as_deref() == Some(id);
        self.answering.replace((can && !open).then(|| id.to_owned()));
        self.say(app, "");
    }

    /// Cevap yazılan bildirim.
    pub fn answering(&self) -> Option<Notice> {
        let id = self.answering.borrow().clone()?;
        self.notices.borrow().iter().find(|n| n.id == id).cloned()
    }

    pub fn reply(&self, app: &App, text: &str) {
        let Some(reply) = self.answering().and_then(|n| n.reply).filter(|_| !text.trim().is_empty()) else { return };
        let sent = self.with_phone(|w| w.send("notification.reply", json!({ "requestReplyId": reply, "message": text.trim() }))).is_some();
        if sent {
            self.answering.take();
        }
        self.say(app, if sent { tr("Gönderildi") } else { tr("Telefon bağlı değil") });
    }

    pub fn dismiss(&self, app: &App, id: &str) {
        if id.starts_with(crate::apple::MARK) {
            self.apple.dismiss(id);
            return self.draw(app);
        }
        self.with_phone(|w| w.send("notification.request", json!({ "cancel": id })));
        self.notices.borrow_mut().retain(|n| n.id != id);
        self.draw(app);
    }

    fn pick(&self, app: &App) {
        if !self.is_near() {
            return self.say(app, tr("Telefon bağlı değil"));
        }
        app.island.close();
        catalog::worker(|| match choose_files() {
            Ok(files) if !files.is_empty() => on_app(move |app| app.link.send_files(app, files)),
            _ => {}
        });
    }

    pub fn send_files(&self, app: &App, files: Vec<PathBuf>) {
        let sent = self.with_phone(|w| (w.out.clone(), w.address, w.certificate.clone(), w.name.clone()));
        let (Some((out, address, certificate, name)), Some(shared)) = (sent, self.shared.borrow().clone()) else {
            return crate::cards::tell(app, tr("Dosya gönderilemedi"), tr("Telefon bağlı değil").into());
        };
        app.notice.show(app, News { glyph: "\u{E724}", name: tr("Gönderiliyor").into(), detail: name.clone(), hue: 150.0, ..Default::default() });
        std::thread::spawn(move || {
            let result = send_files(&shared, &out, address, &certificate, &files);
            on_app(move |app| match result {
                Ok(count) => app.notice.show(app, News { glyph: "\u{E73E}", name: name.clone(), detail: trf!("{} dosya gönderildi", count), hue: 150.0, ..Default::default() }),
                Err(e) => crate::cards::tell(app, tr("Dosya gönderilemedi"), e.to_string()),
            });
        });
    }

    fn say(&self, app: &App, what: &str) {
        self.status.replace(what.into());
        self.draw(app);
    }

    pub fn draw(&self, app: &App) {
        app.cards.refresh_only(app, &[Card::Phone]);
        app.tiles.show_phone(app);
        app.inbox.show(app);
    }

    pub fn card(&self, app: &App) -> (CardState, Vec<Line>) {
        let phone = self.phone();
        let pairing = self.pairing.borrow();
        let name = |id: &str| self.wires.borrow().get(id).map(|w| w.name.clone()).unwrap_or_default();
        let stage = self.stage();
        let near = self.is_near() || self.apple.is_near();
        let answering = self.answering();
        app.island.show_phone(stage, answering.as_ref().map(|n| if n.title.is_empty() { &n.app } else { &n.title }).cloned().unwrap_or_default(), phone.is_some());
        let battery = self.battery();
        let state = CardState {
            title: phone.as_ref().map(|p| p.name.clone()).or_else(|| pairing.as_ref().map(|p| name(&p.id))).or_else(|| self.iphone().map(|i| i.name)).unwrap_or_default().into(),
            big: pairing.as_ref().map(|p| p.key.clone()).unwrap_or_default().into(),
            sub: match battery {
                Some((charge, true)) => trf!("%{} · şarj oluyor", charge),
                Some((charge, false)) => trf!("%{}", charge),
                None if near => tr("Bağlı").into(),
                None => tr("Bağlı değil").into(),
            }
            .into(),
            note: if self.apple.is_looking() { tr("iPhone aranıyor").into() } else { self.status.borrow().as_str().into() },
            value: battery.map_or(-1.0, |(charge, _)| charge as f32 / 100.0),
            warn: near,
            ..Default::default()
        };
        let lines = if stage == 4 {
            self.notices()
                .iter()
                .map(|n| Line { icon: n.icon.clone(), detail: n.text.replace('\n', " ").into(), value: crate::calendar::when(n.time).into(), on: answering.as_ref().is_some_and(|a| a.id == n.id), warn: false, ..line(if n.reply.is_some() { "\u{E8BD}" } else { "\u{EA8F}" }, if n.title.is_empty() { n.app.as_str() } else { n.title.as_str() }) })
                .collect()
        } else {
            self.found().into_iter().map(|(_, name)| line("\u{E8EA}", name.as_str())).collect()
        };
        (state, lines)
    }
}

/// Sertifika ve kapılar; ilk seferde yeni bir kimlik üretilir.
fn prepare(saved: &Saved) -> Result<(Arc<Shared>, String, String), String> {
    let id = if saved.id.is_empty() { format!("{:032x}", windows::core::GUID::new().map_err(|e| e.message())?.to_u128()) } else { saved.id.clone() };
    let key = if crate::autostart::testing() { "Solis deneme telefon" } else { "Solis telefon" };
    let old = mime::from_base64(saved.certificate.as_bytes());
    let identity = Identity::new(&id, key, (!old.is_empty()).then_some(&old)).map_err(|e| e.message())?;
    let certificate = mime::base64(&identity.der());
    let udp = UdpSocket::bind((door(), PORT)).map_err(|e| e.to_string())?;
    let tcp = (PORT..=1738).find_map(|port| TcpListener::bind((door(), port)).ok()).ok_or("kapı yok")?;
    let port = tcp.local_addr().map_err(|e| e.to_string())?.port();
    let hello = packet(
        "identity",
        json!({
            "deviceId": id, "deviceName": device_name(), "deviceType": "desktop", "protocolVersion": VERSION, "tcpPort": port,
            "incomingCapabilities": ["kdeconnect.notification", "kdeconnect.battery", "kdeconnect.ping"],
            "outgoingCapabilities": ["kdeconnect.notification.request", "kdeconnect.notification.reply", "kdeconnect.findmyphone.request", "kdeconnect.share.request", "kdeconnect.ping"],
        }),
    );
    let shared = Arc::new(Shared {
        identity,
        hello,
        id: id.clone(),
        trusted: Mutex::new(saved.phone.clone()),
        seeking: AtomicBool::default(),
        joined: Mutex::default(),
        crowd: AtomicUsize::default(),
    });
    open_doors(shared.clone(), udp, tcp);
    Ok((shared, id, certificate))
}

fn choose_files() -> windows::core::Result<Vec<PathBuf>> {
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetOptions(dialog.GetOptions()? | FOS_ALLOWMULTISELECT | FOS_FILEMUSTEXIST | FOS_FORCEFILESYSTEM)?;
        dialog.Show(None)?;
        let items = dialog.GetResults()?;
        let mut files = Vec::new();
        for i in 0..items.GetCount()? {
            let name = items.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH)?;
            files.push(PathBuf::from(name.to_string().unwrap_or_default()));
            CoTaskMemFree(Some(name.0.cast()));
        }
        Ok(files)
    }
}

/// Bağlantı gelene kadar, en çok yarım dakika bekler.
/// Yalnızca `address`ten gelen bağlantı; ağdaki başka biri araya girip gönderimi bozamaz.
fn accept(listener: &TcpListener, address: IpAddr) -> io::Result<TcpStream> {
    let until = Instant::now() + Duration::from_secs(30);
    loop {
        let left = until.saturating_duration_since(Instant::now()).as_millis() as i32;
        let mut wanted = [WSAPOLLFD { fd: SOCKET(listener.as_raw_socket() as _), events: POLLRDNORM, revents: WSAPOLL_EVENT_FLAGS(0) }];
        if left == 0 || unsafe { WSAPoll(wanted.as_mut_ptr(), 1, left) } <= 0 {
            return Err(io::Error::new(io::ErrorKind::TimedOut, tr("Telefon dosyayı almadı")));
        }
        let (stream, from) = listener.accept()?;
        if from.ip() == address {
            return Ok(stream);
        }
    }
}

fn send_files(shared: &Shared, out: &Sender<String>, address: IpAddr, certificate: &str, files: &[PathBuf]) -> io::Result<usize> {
    let mut opened = Vec::new();
    for path in files {
        let file = std::fs::File::open(path)?;
        let size = file.metadata()?.len();
        if size > 0 {
            opened.push((path.file_name().unwrap_or_default().to_string_lossy().into_owned(), file, size));
        }
    }
    let (count, total) = (opened.len(), opened.iter().map(|(.., size)| size).sum::<u64>());
    for (name, file, size) in opened {
        let listener = (1739..=1764).find_map(|port| TcpListener::bind((door(), port)).ok()).ok_or(io::ErrorKind::AddrInUse)?;
        let port = listener.local_addr()?.port();
        let packet = json!({
            "id": now() * 1000, "type": "kdeconnect.share.request",
            "body": { "filename": name, "numberOfFiles": count, "totalPayloadSize": total },
            "payloadSize": size, "payloadTransferInfo": { "port": port },
        });
        out.send(packet.to_string() + "\n").map_err(|_| io::ErrorKind::NotConnected)?;
        let stream = accept(&listener, address)?;
        let mut tls = Tls::new(ready(stream)?, Side::Server(&shared.identity))?;
        if tls.peer().map(|c| mime::base64(&c)).as_deref() != Some(certificate) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        // Duyurulan boydan fazlası gönderilmez, dosya o arada büyümüş olabilir.
        let mut file = file.take(size);
        let mut buffer = vec![0; 256 * 1024];
        loop {
            let read = file.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            tls.writer.write_all(&buffer[..read])?;
        }
        if file.limit() > 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        tls.writer.close();
        // Telefon son baytı da alıp kapatana kadar bağlantı durur.
        let _ = tls.reader.read(&mut [0]);
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_real_identities_are_heard() {
        let id = "a".repeat(32);
        let line = |id: &str, port: u32| json!({ "type": "kdeconnect.identity", "body": { "deviceId": id, "deviceName": "Telefon\u{7}um", "protocolVersion": 8, "tcpPort": port } }).to_string();
        assert_eq!(peer(&line(&id, 1720)), Some(Peer { id: id.clone(), name: "Telefonum".into(), port: 1720, version: 8 }));
        assert_eq!(peer(&line(&id, 22)).unwrap().port, PORT);
        assert_eq!(peer(&line("../kisa", 1716)), None);
        assert_eq!(peer("{\"type\":\"kdeconnect.pair\",\"body\":{}}"), None);
        assert_eq!(peer("çöp"), None);
        assert!(is_for(&line(&id, 1716), "x"));
        assert!(!is_for("{\"body\":{\"targetDeviceId\":\"y\"}}", "x"));
    }

    #[test]
    fn packets_end_with_a_line() {
        let mut from = &b"{\"a\":1}\n{\"b\":"[..];
        assert_eq!(read_packet(&mut from).unwrap().as_deref(), Some("{\"a\":1}"));
        assert!(read_packet(&mut from).is_err());
        assert!(read_packet(&mut &b""[..]).unwrap().is_none());
        assert!(packet("pair", json!({ "pair": true })).ends_with("}\n"));
    }

    #[test]
    fn a_phone_is_kept_with_its_certificate() {
        let saved = Saved { id: "x".into(), certificate: "y".into(), phone: Some(Phone { id: "p".into(), name: "T".into(), certificate: "c".into() }), iphone: Some(Iphone { id: "i".into(), name: "A".into() }) };
        assert_eq!(toml::from_str::<Saved>(&toml::to_string(&saved).unwrap()).unwrap(), saved);
        assert_eq!(toml::from_str::<Saved>("").unwrap(), Saved::default());
    }
}
