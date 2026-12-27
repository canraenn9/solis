//! iPhone'un bildirimleri: Apple'ın herkese açık bildirim hizmeti (ANCS)
//! Bluetooth üzerinden okunur, telefonda ek uygulama istemez. Hizmet cevap
//! yazmaya izin vermez; bildirim yalnızca okunur ve silinir.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

use windows::Devices::Bluetooth::GenericAttributeProfile::*;
use windows::Devices::Bluetooth::{BluetoothCacheMode, BluetoothConnectionStatus, BluetoothLEDevice};
use windows::Devices::Enumeration::DeviceInformation;
use windows::Foundation::TypedEventHandler;
use windows::Storage::Streams::{DataReader, DataWriter, IBuffer};
use windows::Win32::Foundation::{E_ACCESSDENIED, E_FAIL, SYSTEMTIME};
use windows::Win32::System::Time::TzSpecificLocalTimeToSystemTime;
use windows::core::{GUID, HSTRING, Ref, Result};

use crate::calendar::Date;
use crate::link::Notice;
use crate::{App, catalog, on_app};

const SERVICE: GUID = GUID::from_u128(0x7905F431_B5CE_4E99_A40F_4B1E122D00D0);
const SOURCE: GUID = GUID::from_u128(0x9FBF120D_6301_42D9_8C58_25E699A21DBD);
const CONTROL: GUID = GUID::from_u128(0x69D1D8F3_45E1_49A8_9821_9BBDFDAAD9D9);
const DATA: GUID = GUID::from_u128(0x22EAC6E9_24D6_4BB5_BE44_B36ACE7C7BFB);
/// Bildirim adlarının başı; öteki telefonunkilerle karışmasın.
pub const MARK: &str = "iphone:";
const KEPT: usize = 60;
const SILENT: u8 = 1;
const OLD: u8 = 1 << 2;
const CAN_CLEAR: u8 = 1 << 4;

enum Event {
    /// Bağlantı ya da hizmet listesi değişti.
    Link,
    Source(Vec<u8>),
    Data(Vec<u8>),
    Clear(u32),
    Stop,
}

/// Sırayla sorulur: üst üste yazılan istekleri telefon düşürür.
#[derive(Clone, Debug, PartialEq)]
enum Ask {
    Notice { uid: u32, flags: u8 },
    App(String),
}

impl Ask {
    fn bytes(&self) -> Vec<u8> {
        match self {
            Self::Notice { uid, .. } => {
                let mut all = vec![0];
                all.extend(uid.to_le_bytes());
                all.push(0);
                for (id, longest) in [(1u8, 200u16), (2, 200), (3, 1000)] {
                    all.push(id);
                    all.extend(longest.to_le_bytes());
                }
                all.push(5);
                all
            }
            Self::App(id) => [&[1], id.as_bytes(), &[0, 0]].concat(),
        }
    }

    /// Cevabın başında yinelenen baytlar.
    fn head(&self) -> usize {
        match self {
            Self::Notice { .. } => 5,
            Self::App(id) => id.len() + 2,
        }
    }

    /// Cevap tamamlandıysa alanları; `None` devamı gelecek demektir.
    fn answer(&self, bytes: &[u8]) -> Option<Vec<String>> {
        let count = if matches!(self, Self::App(_)) { 1 } else { 5 };
        let mut rest = bytes.get(self.head()..)?;
        let mut found = Vec::new();
        for _ in 0..count {
            let size = u16::from_le_bytes([*rest.get(1)?, *rest.get(2)?]) as usize;
            found.push(String::from_utf8_lossy(rest.get(3..3 + size)?).chars().filter(|c| !c.is_control() || *c == '\n').collect());
            rest = &rest[3 + size..];
        }
        Some(found)
    }

    /// Gelen parça bu sorunun cevabı mı?
    fn begins(&self, bytes: &[u8]) -> bool {
        bytes.iter().zip(&self.bytes()[..self.head()]).all(|(a, b)| a == b)
    }
}

/// `20261227T143000`, telefonun yerel saati.
fn time(text: &str) -> Option<i64> {
    let part = |from: usize, to: usize| text.get(from..to)?.parse::<u16>().ok();
    let local = SYSTEMTIME { wYear: part(0, 4)?, wMonth: part(4, 6)?, wDay: part(6, 8)?, wHour: part(9, 11)?, wMinute: part(11, 13)?, wSecond: part(13, 15)?, ..Default::default() };
    let mut utc = SYSTEMTIME::default();
    unsafe { TzSpecificLocalTimeToSystemTime(None, &local, &mut utc) }.ok()?;
    let day = Date::parse(&format!("{:04}-{:02}-{:02}", utc.wYear, utc.wMonth, utc.wDay))?;
    let epoch = Date::parse("1970-01-01")?;
    Some((day.to_days() - epoch.to_days()) * 86400 + utc.wHour as i64 * 3600 + utc.wMinute as i64 * 60 + utc.wSecond as i64)
}

fn bytes(buffer: &IBuffer) -> Result<Vec<u8>> {
    let mut all = vec![0; buffer.Length()? as usize];
    DataReader::FromBuffer(buffer)?.ReadBytes(&mut all)?;
    Ok(all)
}

/// Telefondan okunan bildirim; simgesi olmadığı için iş parçacıkları arasında taşınır.
struct Told {
    uid: u32,
    flags: u8,
    app: String,
    title: String,
    text: String,
    time: i64,
}

/// Açık abonelik. Bırakılınca hizmet kapanır, Windows telefonu serbest bırakır.
struct Tap {
    service: GattDeviceService,
    control: GattCharacteristic,
    _heard: [GattCharacteristic; 2],
}

impl Drop for Tap {
    fn drop(&mut self) {
        let _ = self.service.Close();
    }
}

impl Tap {
    fn open(device: &BluetoothLEDevice, events: &Sender<Event>) -> Result<Self> {
        let found = device.GetGattServicesForUuidWithCacheModeAsync(SERVICE, BluetoothCacheMode::Uncached)?.join()?;
        if found.Status()? != GattCommunicationStatus::Success || found.Services()?.Size()? == 0 {
            return Err(E_FAIL.into());
        }
        let service = found.Services()?.GetAt(0)?;
        let opened = service.OpenAsync(GattSharingMode::SharedReadAndWrite)?.join()?;
        if opened != GattOpenStatus::Success && opened != GattOpenStatus::AlreadyOpened {
            return Err(E_ACCESSDENIED.into());
        }
        let one = |id: GUID| -> Result<GattCharacteristic> {
            let all = service.GetCharacteristicsForUuidWithCacheModeAsync(id, BluetoothCacheMode::Uncached)?.join()?;
            all.Characteristics()?.GetAt(0)
        };
        let (control, source, data) = (one(CONTROL)?, one(SOURCE)?, one(DATA)?);
        // Önce cevapların yolu açılır, bildirimler sonra gelmeye başlar.
        for (from, make) in [(&data, Event::Data as fn(Vec<u8>) -> Event), (&source, Event::Source)] {
            let events = events.clone();
            from.ValueChanged(&TypedEventHandler::new(move |_, args: Ref<GattValueChangedEventArgs>| {
                let _ = events.send(make(bytes(&args.ok()?.CharacteristicValue()?)?));
                Ok(())
            }))?;
            if from.WriteClientCharacteristicConfigurationDescriptorAsync(GattClientCharacteristicConfigurationDescriptorValue::Notify)?.join()? != GattCommunicationStatus::Success {
                return Err(E_ACCESSDENIED.into());
            }
        }
        Ok(Self { service, control, _heard: [source, data] })
    }

    fn write(&self, what: &[u8]) -> bool {
        let send = || -> Result<GattCommunicationStatus> {
            let writer = DataWriter::new()?;
            writer.WriteBytes(what)?;
            self.control.WriteValueWithOptionAsync(&writer.DetachBuffer()?, GattWriteOption::WriteWithResponse)?.join()
        };
        send().is_ok_and(|status| status == GattCommunicationStatus::Success)
    }
}

/// Windows'la eşleşmiş aygıtlardan bildirim hizmeti olan.
fn find() -> Option<(String, String)> {
    let filter = BluetoothLEDevice::GetDeviceSelectorFromPairingState(true).ok()?;
    let all = DeviceInformation::FindAllAsyncAqsFilter(&filter).ok()?.join().ok()?;
    (0..all.Size().ok()?).find_map(|i| {
        let id = all.GetAt(i).ok()?.Id().ok()?;
        let device = BluetoothLEDevice::FromIdAsync(&id).ok()?.join().ok()?;
        let services = device.GetGattServicesForUuidWithCacheModeAsync(SERVICE, BluetoothCacheMode::Uncached).ok()?.join().ok()?;
        let has = services.Services().ok()?.Size().ok()? > 0;
        let name = device.Name().ok()?.to_string_lossy();
        let _ = device.Close();
        has.then(|| (id.to_string_lossy(), name))
    })
}

/// Bir iPhone'la konuşmanın başından sonuna, kendi iş parçacığında.
fn talk(id: &str, turn: u32, own: Sender<Event>, events: Receiver<Event>) -> Result<()> {
    let device = BluetoothLEDevice::FromIdAsync(&HSTRING::from(id))?.join()?;
    // Telefon menzile girince Windows kendisi bağlanır, yoklama gerekmez.
    let session = GattSession::FromDeviceIdAsync(&device.BluetoothDeviceId()?)?.join()?;
    session.SetMaintainConnection(true)?;
    let told = own.clone();
    device.ConnectionStatusChanged(&TypedEventHandler::new(move |_, _| {
        let _ = told.send(Event::Link);
        Ok(())
    }))?;
    let told = own.clone();
    device.GattServicesChanged(&TypedEventHandler::new(move |_, _| {
        let _ = told.send(Event::Link);
        Ok(())
    }))?;
    let _ = own.send(Event::Link);

    let mut tap: Option<Tap> = None;
    let mut names: HashMap<String, String> = HashMap::new();
    let mut asks: VecDeque<Ask> = VecDeque::new();
    let mut asked: Option<Ask> = None;
    let mut heard: Vec<u8> = Vec::new();
    // Uygulamasının adı sorulurken bekleyen bildirim.
    let mut waiting: Option<Told> = None;
    loop {
        let event = match asked {
            Some(_) => match events.recv_timeout(Duration::from_secs(10)) {
                Ok(event) => Some(event),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            },
            None => match events.recv() {
                Ok(event) => Some(event),
                Err(_) => break,
            },
        };
        match event {
            Some(Event::Stop) => break,
            Some(Event::Link) => {
                let near = device.ConnectionStatus()? == BluetoothConnectionStatus::Connected;
                if !near {
                    (tap, asked, waiting) = (None, None, None);
                    asks.clear();
                    heard.clear();
                    on_app(move |app| app.link.apple.set_near(app, turn, false));
                } else if tap.is_none() {
                    match Tap::open(&device, &own) {
                        Ok(open) => {
                            tap = Some(open);
                            on_app(move |app| app.link.apple.set_near(app, turn, true));
                        }
                        Err(e) => crate::log(&format!("iPhone bildirimleri açılamadı: {e}")),
                    }
                }
            }
            Some(Event::Source(all)) => {
                if let [kind, flags, _, _, a, b, c, d] = all[..] {
                    let uid = u32::from_le_bytes([a, b, c, d]);
                    asks.retain(|ask| !matches!(ask, Ask::Notice { uid: other, .. } if *other == uid));
                    if kind == 2 {
                        on_app(move |app| app.link.apple.gone(app, turn, uid));
                    } else {
                        asks.push_back(Ask::Notice { uid, flags });
                    }
                }
            }
            Some(Event::Clear(uid)) => {
                if let Some(tap) = &tap {
                    tap.write(&[&[2][..], &uid.to_le_bytes(), &[1]].concat());
                }
            }
            Some(Event::Data(part)) => {
                if let Some(ask) = &asked {
                    heard.extend(part);
                    if !ask.begins(&heard) || heard.len() > 8192 {
                        heard.clear();
                    } else if let Some(found) = ask.answer(&heard) {
                        match (asked.take(), &found[..]) {
                            (Some(Ask::Notice { uid, flags }), [app, title, more, text, date]) => {
                                let text = [more, text].into_iter().filter(|t| !t.is_empty()).map(String::as_str).collect::<Vec<_>>().join("\n");
                                let told = Told { uid, flags, app: app.clone(), title: title.clone(), text, time: time(date).unwrap_or_else(crate::link::seconds) };
                                if names.contains_key(app) {
                                    tell(turn, told, &names);
                                } else {
                                    asks.push_front(Ask::App(app.clone()));
                                    waiting = Some(told);
                                }
                            }
                            (Some(Ask::App(id)), [name]) => {
                                names.insert(id, name.clone());
                            }
                            _ => {}
                        }
                        heard.clear();
                    }
                }
            }
            // Cevap gelmedi: bildirim o arada silinmiş olabilir, sıradakine geçilir.
            None => {
                asked = None;
                heard.clear();
            }
        }
        while asked.is_none() {
            // Adı öğrenilemeyen uygulamanın bildirimi de gösterilir.
            if !matches!(asks.front(), Some(Ask::App(_)))
                && let Some(told) = waiting.take()
            {
                tell(turn, told, &names);
            }
            let (Some(tap), Some(ask)) = (&tap, asks.pop_front()) else { break };
            heard.clear();
            if tap.write(&ask.bytes()) {
                asked = Some(ask);
            }
        }
    }
    drop(tap);
    let _ = session.Close();
    let _ = device.Close();
    Ok(())
}

fn tell(turn: u32, mut told: Told, names: &HashMap<String, String>) {
    if let Some(name) = names.get(&told.app).filter(|n| !n.is_empty()) {
        told.app = name.clone();
    } else if let Some(last) = told.app.rsplit('.').next() {
        told.app = last.to_owned();
    }
    on_app(move |app| app.link.apple.came(app, turn, told));
}

#[derive(Default)]
pub struct Apple {
    events: RefCell<Option<Sender<Event>>>,
    /// Eski bağlantının geç kalan sözleri dinlenmesin.
    turn: Cell<u32>,
    near: Cell<bool>,
    looking: Cell<bool>,
    notices: RefCell<Vec<Notice>>,
    clearable: RefCell<Vec<String>>,
}

impl Apple {
    pub fn is_near(&self) -> bool {
        self.near.get()
    }

    pub fn is_looking(&self) -> bool {
        self.looking.get()
    }

    pub fn notices(&self) -> Vec<Notice> {
        self.notices.borrow().clone()
    }

    /// Eşleşmiş iPhone'u arar; bulunursa `Link` saklar ve bağlanır.
    pub fn look(&self) {
        if self.looking.replace(true) {
            return;
        }
        catalog::worker(|| {
            let found = find();
            on_app(move |app| {
                app.link.apple.looking.set(false);
                app.link.apple_found(app, found);
            });
        });
    }

    pub fn connect(&self, id: String) {
        self.stop();
        let turn = self.turn.get();
        let (own, events) = channel();
        self.events.replace(Some(own.clone()));
        catalog::worker(move || {
            if let Err(e) = talk(&id, turn, own, events) {
                crate::log(&format!("iPhone bağlantısı bitti: {e}"));
            }
            on_app(move |app| app.link.apple.set_near(app, turn, false));
        });
    }

    pub fn stop(&self) {
        self.turn.set(self.turn.get() + 1);
        if let Some(events) = self.events.take() {
            let _ = events.send(Event::Stop);
        }
        self.near.set(false);
        self.notices.borrow_mut().clear();
        self.clearable.borrow_mut().clear();
    }

    fn set_near(&self, app: &App, turn: u32, near: bool) {
        if turn != self.turn.get() {
            return;
        }
        self.near.set(near);
        if !near {
            self.notices.borrow_mut().clear();
            self.clearable.borrow_mut().clear();
        }
        app.link.draw(app);
    }

    fn came(&self, app: &App, turn: u32, told: Told) {
        let flags = told.flags;
        let notice = Notice { id: format!("{MARK}{}", told.uid), app: told.app, title: told.title, text: told.text, time: told.time, ..Default::default() };
        if turn != self.turn.get() || notice.title.is_empty() && notice.text.is_empty() {
            return;
        }
        let mut all = self.notices.borrow_mut();
        let known = all.iter().any(|n| n.id == notice.id);
        all.retain(|n| n.id != notice.id);
        all.insert(0, notice.clone());
        all.truncate(KEPT);
        drop(all);
        let mut clearable = self.clearable.borrow_mut();
        clearable.retain(|id| *id != notice.id && self.notices.borrow().iter().any(|n| n.id == *id));
        if flags & CAN_CLEAR != 0 {
            clearable.push(notice.id.clone());
        }
        drop(clearable);
        // Bağlanınca topluca gelen eskiler yeniden haber verilmez.
        if flags & (SILENT | OLD) == 0 && !known {
            crate::link::announce_notice(app, &notice);
        }
        app.link.draw(app);
    }

    fn gone(&self, app: &App, turn: u32, uid: u32) {
        if turn == self.turn.get() {
            let id = format!("{MARK}{uid}");
            self.notices.borrow_mut().retain(|n| n.id != id);
            app.link.draw(app);
        }
    }

    /// Bildirimi listeden, izin veriyorsa telefondan da siler.
    pub fn dismiss(&self, id: &str) {
        if self.clearable.borrow().iter().any(|c| c == id)
            && let Some(uid) = id.strip_prefix(MARK).and_then(|uid| uid.parse().ok())
            && let Some(events) = &*self.events.borrow()
        {
            let _ = events.send(Event::Clear(uid));
        }
        self.notices.borrow_mut().retain(|n| n.id != id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_are_read_even_in_pieces() {
        let ask = Ask::Notice { uid: 0x01020304, flags: 0 };
        assert_eq!(ask.bytes(), [0, 4, 3, 2, 1, 0, 1, 200, 0, 2, 200, 0, 3, 232, 3, 5]);
        let mut all = vec![0, 4, 3, 2, 1];
        for (id, text) in [(0u8, "com.ornek.app"), (1, "Elif"), (2, ""), (3, "Akşam\u{7} geliyor musun?"), (5, "20261227T143000")] {
            all.push(id);
            all.extend((text.len() as u16).to_le_bytes());
            all.extend(text.as_bytes());
        }
        for cut in 0..all.len() {
            assert!(ask.begins(&all[..cut]));
            assert_eq!(ask.answer(&all[..cut]), None);
        }
        assert_eq!(ask.answer(&all).unwrap(), ["com.ornek.app", "Elif", "", "Akşam geliyor musun?", "20261227T143000"]);
        assert!(!ask.begins(&[0, 9, 9]));

        let ask = Ask::App("a.b".into());
        assert_eq!(ask.bytes(), *b"\x01a.b\0\0");
        assert_eq!(ask.answer(b"\x01a.b\0\0\x04\0Mail").unwrap(), ["Mail"]);
    }

    #[test]
    fn times_are_local() {
        let (a, b) = (time("20261227T143000").unwrap(), time("20261228T143001").unwrap());
        assert_eq!(b - a, 86401);
        assert_eq!(time("dün"), None);
    }
}
