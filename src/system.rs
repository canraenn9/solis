//! Saat, pil ve RAM bilgisi.

use std::time::Duration;

use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::Globalization::*;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::SystemInformation::{GetLocalTime, GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::core::PCWSTR;

pub struct Clock {
    pub time: String,
    pub date: String,
    /// Bir sonraki dakikaya kalan süre.
    pub next: Duration,
}

pub fn clock() -> Clock {
    let now = unsafe { GetLocalTime() };
    let mut time = [0u16; 64];
    // Boş yerel ad: kullanıcının Windows'taki bölge ayarı.
    let time_len = unsafe { GetTimeFormatEx(PCWSTR::null(), TIME_NOSECONDS, Some(&now), PCWSTR::null(), Some(&mut time)) };
    let passed = now.wSecond as u64 * 1000 + now.wMilliseconds as u64;
    Clock { time: text(&time, time_len), date: crate::lang::date(&now, "d MMM ddd"), next: until_next_minute(passed) }
}

/// Saniyesiyle, yine Windows'taki saat biçiminde.
pub fn seconds(now: &SYSTEMTIME) -> String {
    let mut time = [0u16; 64];
    let len = unsafe { GetTimeFormatEx(PCWSTR::null(), TIME_FORMAT_FLAGS(0), Some(now), PCWSTR::null(), Some(&mut time)) };
    text(&time, len)
}

/// Biraz pay eklenir ki zamanlayıcı dakika dolmadan çalışıp boşa dönmesin.
fn until_next_minute(passed_ms: u64) -> Duration {
    Duration::from_millis(60_000_u64.saturating_sub(passed_ms) + 20)
}

/// Uzunluk, sondaki sıfırı da sayar. 0 ise çağrı başarısız olmuştur.
fn text(buffer: &[u16], len: i32) -> String {
    String::from_utf16_lossy(&buffer[..(len.max(1) - 1) as usize])
}

pub struct Battery {
    pub present: bool,
    pub charging: bool,
    pub percent: i32,
}

pub fn battery() -> Battery {
    let mut status = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut status) }.is_err() {
        return Battery { present: false, charging: false, percent: 0 };
    }
    battery_from(status.BatteryFlag, status.ACLineStatus, status.BatteryLifePercent)
}

/// Bayrak: 128 pil yok, 255 bilinmiyor. Yüzde: 255 bilinmiyor.
fn battery_from(flag: u8, ac: u8, percent: u8) -> Battery {
    let present = flag & 128 == 0 && percent <= 100;
    Battery { present, charging: present && ac == 1, percent: if present { percent as i32 } else { 0 } }
}

fn memory_status() -> MEMORYSTATUSEX {
    let mut status = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    // Okunamazsa sıfırlar kalır.
    let _ = unsafe { GlobalMemoryStatusEx(&mut status) };
    status
}

pub fn ram_percent() -> i32 {
    memory_status().dwMemoryLoad as i32
}

/// Kullanılan ve toplam bellek, bayt.
pub fn memory() -> (u64, u64) {
    let status = memory_status();
    (status.ullTotalPhys - status.ullAvailPhys, status.ullTotalPhys)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_wakes_just_after_the_minute() {
        assert_eq!(until_next_minute(0).as_millis(), 60_020);
        assert_eq!(until_next_minute(59_990).as_millis(), 30);
    }

    #[test]
    fn missing_or_unknown_battery_is_not_shown_as_a_level() {
        assert!(!battery_from(128, 1, 255).present);
        assert!(!battery_from(255, 255, 255).present);
    }

    #[test]
    fn plugged_in_battery_is_charging() {
        let battery = battery_from(8, 1, 64);
        assert!(battery.present && battery.charging);
        assert_eq!(battery.percent, 64);
        assert!(!battery_from(0, 0, 64).charging);
    }
}
