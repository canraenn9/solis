//! Zaman widget'larının hesapları: hafta, ay evresi, ilerleme, dünya saati.

use std::cell::RefCell;
use std::collections::BTreeMap;

use windows::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime};
use windows::Win32::System::Time::*;

use crate::lang::tr;
use crate::calendar::Date;

/// ISO hafta numarası: yılın ilk perşembesini içeren hafta birincidir.
pub fn week(date: Date) -> i64 {
    let thursday = date.add_days(3 - date.weekday());
    (thursday.to_days() - Date::new(thursday.year, 1, 1).to_days()) / 7 + 1
}

/// Yılın ne kadarı geçti, 0 ile 1 arası.
pub fn year_progress(date: Date) -> f32 {
    let start = Date::new(date.year, 1, 1).to_days();
    let end = Date::new(date.year + 1, 1, 1).to_days();
    (date.to_days() - start) as f32 / (end - start) as f32
}

pub fn days_to_new_year(date: Date) -> i64 {
    Date::new(date.year + 1, 1, 1).to_days() - date.to_days()
}

/// Yılbaşının öncesi ve sonrası: 15 Aralık ile 7 Ocak arası.
pub fn is_festive(date: Date) -> bool {
    matches!((date.month, date.day), (12, 15..) | (1, ..=7))
}

/// Ayın evresi: 0 yeni ay, 0,5 dolunay. Öğlene göre, birkaç saat yanılabilir.
pub fn moon(date: Date) -> f32 {
    // 6 Ocak 2000 18:14 UTC yeni aydı.
    const NEW_MOON: f64 = 10_962.76;
    const MONTH: f64 = 29.530_588_853;
    ((date.to_days() as f64 + 0.5 - NEW_MOON) / MONTH).rem_euclid(1.0) as f32
}

pub fn moon_name(phase: f32) -> &'static str {
    [tr("Yeni ay"), tr("Hilal"), tr("İlk dördün"), tr("Şişkin ay"), tr("Dolunay"), tr("Şişkin ay"), tr("Son dördün"), tr("Hilal")]
        [(phase * 8.0).round() as usize % 8]
}

pub fn greeting(hour: u32) -> &'static str {
    match hour {
        5..=11 => tr("Günaydın"),
        12..=17 => tr("İyi günler"),
        18..=22 => tr("İyi akşamlar"),
        _ => tr("İyi geceler"),
    }
}

/// Güneşin doğuştan batışa yolunun neresinde olduğu ve gece mi. Gece aynı yolu
/// batıştan doğuşa ay yürür.
pub fn sky(now: u32, (up, down): (u32, u32)) -> (f32, bool) {
    let day = down.saturating_sub(up).clamp(1, 1439);
    let since = (now + 1440 - up) % 1440;
    if since < day { (since as f32 / day as f32, false) } else { ((since - day) as f32 / (1440 - day) as f32, true) }
}

/// Gece yarısından beri geçen dakika.
pub fn minute_of_day() -> u32 {
    let now = unsafe { GetLocalTime() };
    now.wHour as u32 * 60 + now.wMinute as u32
}

/// Saatin okunuşu: "on dört yirmi beş", "dokuz buçuk".
pub fn in_words(hour: u32, minute: u32) -> String {
    if crate::lang::current() != crate::config::Language::Turkish {
        return crate::spoken::time(crate::lang::current(), hour, minute);
    }
    const ONES: [&str; 10] = ["", "bir", "iki", "üç", "dört", "beş", "altı", "yedi", "sekiz", "dokuz"];
    const TENS: [&str; 6] = ["", "on", "yirmi", "otuz", "kırk", "elli"];
    let number = |n: u32| format!("{} {}", TENS[n as usize / 10], ONES[n as usize % 10]).trim().to_owned();
    let hours = if hour == 0 { "sıfır".to_owned() } else { number(hour) };
    match (hour, minute) {
        (0, 0) => "gece yarısı".into(),
        (_, 0) => format!("saat {hours}"),
        (0, 30) => "yarım".into(),
        (_, 30) => format!("{hours} buçuk"),
        (_, 1..10) => format!("{hours} sıfır {}", number(minute)),
        _ => format!("{hours} {}", number(minute)),
    }
}

/// Şehir ve Windows'taki saat diliminin adı.
pub const CITIES: [(&str, &str); 9] = [
    ("Londra", "GMT Standard Time"),
    ("Berlin", "W. Europe Standard Time"),
    ("New York", "Eastern Standard Time"),
    ("Los Angeles", "Pacific Standard Time"),
    ("Dubai", "Arabian Standard Time"),
    ("Seul", "Korea Standard Time"),
    ("Tokyo", "Tokyo Standard Time"),
    ("Sidney", "AUS Eastern Standard Time"),
    ("Bakü", "Azerbaijan Standard Time"),
];

/// O şehirde saat kaç? Yaz saati kuralları Windows'tan gelir.
pub fn time_in(zone: &str) -> Option<(u16, u16)> {
    let info = zone_info(zone)?;
    unsafe {
        let utc = GetSystemTime();
        let mut local = Default::default();
        SystemTimeToTzSpecificLocalTimeEx(Some(&info), &utc, &mut local).ok()?;
        Some((local.wHour, local.wMinute))
    }
}

/// Kurallar kayıt defterinden okunur; her dakika yeniden taranmasın.
fn zone_info(zone: &str) -> Option<DYNAMIC_TIME_ZONE_INFORMATION> {
    thread_local! {
        static KNOWN: RefCell<BTreeMap<String, DYNAMIC_TIME_ZONE_INFORMATION>> = const { RefCell::new(BTreeMap::new()) };
    }
    if let Some(info) = KNOWN.with_borrow(|known| known.get(zone).copied()) {
        return Some(info);
    }
    let mut info = DYNAMIC_TIME_ZONE_INFORMATION::default();
    let mut index = 0;
    // Sıfır dışında bir değer listenin bittiğini söyler.
    while unsafe { EnumDynamicTimeZoneInformation(index, &mut info) } == 0 {
        let name = &info.TimeZoneKeyName;
        let len = name.iter().position(|c| *c == 0).unwrap_or(name.len());
        if String::from_utf16_lossy(&name[..len]) == zone {
            KNOWN.with_borrow_mut(|known| known.insert(zone.to_owned(), info));
            return Some(info);
        }
        index += 1;
    }
    None
}

/// "3 g 4 sa", "4 sa 12 dk" veya "12 dk".
pub fn duration(minutes: u64) -> String {
    match (minutes / 1440, minutes / 60 % 24, minutes % 60) {
        (0, 0, m) => trf!("{} dk", m),
        (0, h, m) => trf!("{} sa {} dk", h, m),
        (d, h, _) => trf!("{} g {} sa", d, h),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sun_crosses_the_day_and_the_moon_the_night() {
        let day = (420, 1140);
        assert_eq!([sky(420, day), sky(780, day), sky(1140, day)], [(0.0, false), (0.5, false), (0.0, true)]);
        assert_eq!(sky(60, day), (0.5, true));
        assert!(sky(419, day).0 < 1.0);
        assert!(sky(0, (0, 0)).0.is_finite());
    }

    #[test]
    fn weeks_follow_the_iso_rule() {
        assert_eq!(week(Date::new(2026, 12, 24)), 52);
        assert_eq!(week(Date::new(2027, 1, 1)), 53);
        assert_eq!(week(Date::new(2027, 1, 4)), 1);
        assert_eq!(week(Date::new(2024, 12, 30)), 1);
    }

    #[test]
    fn year_runs_from_zero_to_one() {
        assert_eq!(year_progress(Date::new(2026, 1, 1)), 0.0);
        assert!(year_progress(Date::new(2026, 12, 31)) > 0.99);
        assert_eq!(days_to_new_year(Date::new(2026, 12, 24)), 8);
    }

    #[test]
    fn known_moons_are_recognised() {
        // 17 Şubat 2026 yeni ay, 3 Mart 2026 dolunay (tutulmalar).
        assert_eq!(moon_name(moon(Date::new(2026, 2, 17))), "Yeni ay");
        assert_eq!(moon_name(moon(Date::new(2026, 3, 3))), "Dolunay");
    }

    #[test]
    fn every_city_has_a_time() {
        for (city, zone) in CITIES {
            assert!(time_in(zone).is_some(), "{city}");
        }
        assert_eq!(time_in("yok"), None);
    }

    #[test]
    fn times_are_read_aloud() {
        assert_eq!(in_words(14, 25), "on dört yirmi beş");
        assert_eq!(in_words(9, 30), "dokuz buçuk");
        assert_eq!(in_words(0, 30), "yarım");
        assert_eq!(in_words(20, 0), "saat yirmi");
        assert_eq!(in_words(10, 5), "on sıfır beş");
        assert_eq!(in_words(0, 40), "sıfır kırk");
    }

    #[test]
    fn durations_stay_short() {
        assert_eq!(duration(12), "12 dk");
        assert_eq!(duration(252), "4 sa 12 dk");
        assert_eq!(duration(4560), "3 g 4 sa");
    }
}
