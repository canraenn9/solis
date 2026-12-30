//! Uygulama içinden güncelleme. Yalnızca kullanıcı "Denetle"ye basınca GitHub'a
//! sorar; kendiliğinden hiçbir yere bağlanmaz ve hiçbir bilgi göndermez.
//! İnen dosyanın özeti GitHub'ın yayındaki özetiyle aynı değilse kurulmaz.

use std::cell::{Cell, RefCell};
use std::process::Command;
use std::{fs, io};

use serde_json::Value;
use windows::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};

use crate::lang::tr;
use crate::http::Call;
use crate::{App, autostart, catalog, on_app};

/// Kodun ve yayınların durduğu herkese açık depo.
const RELEASES: &str = "/repos/canraenn9/solis/releases/latest";
const DOWNLOADS: &str = "https://github.com/canraenn9/solis/releases/download/";
/// Her işlemcinin kendi dosyası var; ARM64 sürümü x64 olanla değişmesin.
const FILE: &str = if cfg!(target_arch = "aarch64") { "solis-arm64.exe" } else { "solis.exe" };
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Eski bar kapanırken görev çubuğunu geri verir; yenisi onu bekler.
const AFTER: &str = "--after";

#[derive(Clone, Debug, PartialEq)]
struct Release {
    version: String,
    path: String,
    digest: String,
}

#[derive(Default)]
pub struct Updater {
    found: RefCell<Option<Release>>,
    busy: Cell<bool>,
}

impl Updater {
    /// Önce sorar; yeni sürüm bulunduysa ikinci basışta indirip kurar.
    pub fn press(&self, app: &App) {
        if self.busy.get() {
            return;
        }
        let Some(release) = self.found.borrow().clone() else {
            self.work(app, tr("Bakılıyor…"), true);
            catalog::worker(|| {
                let latest = latest();
                on_app(move |app| app.updater.checked(app, latest));
            });
            return;
        };
        self.work(app, tr("İndiriliyor…"), true);
        catalog::worker(move || {
            let result = install(&release);
            on_app(move |app| match result {
                Ok(()) => {
                    app.updater.work(app, tr("Kuruldu, yeniden başlatılıyor"), false);
                    restart();
                }
                Err(e) => {
                    crate::log(&format!("güncelleme kurulamadı: {e}"));
                    app.updater.work(app, &e, false);
                }
            });
        });
    }

    fn checked(&self, app: &App, latest: Result<Release, String>) {
        let text = match latest {
            Ok(release) if is_newer(&release.version, VERSION) => {
                let text = trf!("{} hazır", release.version);
                self.found.replace(Some(release));
                text
            }
            Ok(_) => tr("En yeni sürümü kullanıyorsun").into(),
            Err(e) => e,
        };
        self.work(app, &text, false);
    }

    fn work(&self, app: &App, text: &str, busy: bool) {
        self.busy.set(busy);
        app.studio.ui.set_update_note(text.into());
        app.studio.ui.set_update_busy(busy);
        app.studio.ui.set_update_ready(self.found.borrow().is_some());
    }
}

fn latest() -> Result<Release, String> {
    let (status, body) = Call { host: "api.github.com", path: RELEASES, ..Default::default() }.send()?;
    match status {
        200 => read(&body).ok_or_else(|| tr("Yayınlanan sürüm okunamadı").into()),
        404 => Err(tr("Henüz yayınlanmış bir sürüm yok").into()),
        _ => Err(trf!("GitHub {} döndürdü", status)),
    }
}

fn read(body: &str) -> Option<Release> {
    let body: Value = serde_json::from_str(body).ok()?;
    let version = body["tag_name"].as_str()?.trim_start_matches('v').to_owned();
    numbers(&version)?;
    let file = body["assets"].as_array()?.iter().find(|a| a["name"] == FILE)?;
    let path = file["browser_download_url"].as_str().filter(|url| url.starts_with(DOWNLOADS))?.strip_prefix("https://github.com")?;
    let digest = file["digest"].as_str()?.strip_prefix("sha256:")?;
    (digest.len() == 64).then(|| Release { version, path: path.to_owned(), digest: digest.to_lowercase() })
}

fn numbers(version: &str) -> Option<Vec<u32>> {
    let mut all: Vec<u32> = version.split('.').map(|part| part.parse().ok()).collect::<Option<_>>()?;
    // "0.2" ile "0.2.0" aynı sürümdür.
    all.resize(all.len().max(4), 0);
    Some(all)
}

fn is_newer(new: &str, old: &str) -> bool {
    matches!((numbers(new), numbers(old)), (Some(new), Some(old)) if new > old)
}

fn install(release: &Release) -> Result<(), String> {
    let (status, bytes) = Call { host: "github.com", path: &release.path, large: true, patient: true, ..Default::default() }.bytes()?;
    if status != 200 {
        return Err(trf!("GitHub {} döndürdü", status));
    }
    // Yarım inmiş ya da değiştirilmiş dosya çalıştırılmaz.
    if sha256(&bytes).as_ref() != Some(&release.digest) || !bytes.starts_with(b"MZ") {
        return Err(tr("İnen dosya bozuk, kurulmadı").into());
    }
    replace(&bytes).map_err(|e| {
        crate::log(&format!("yeni sürüm yerine konamadı: {e}"));
        tr("Yeni sürüm yerine konamadı").into()
    })
}

fn replace(bytes: &[u8]) -> io::Result<()> {
    let current = std::env::current_exe()?;
    let fresh = current.with_extension("indi");
    fs::write(&fresh, bytes)?;
    let result = autostart::put_in_place(&fresh, &current);
    let _ = fs::remove_file(&fresh);
    result
}

fn sha256(bytes: &[u8]) -> Option<String> {
    let mut out = [0u8; 32];
    let done = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, bytes, &mut out) };
    done.is_ok().then(|| out.iter().map(|b| format!("{b:02x}")).collect())
}

/// Bar kapanır, aynı yerden yeniden açılır.
pub fn restart() {
    let started = std::env::current_exe().and_then(|exe| Command::new(exe).args([AFTER, &std::process::id().to_string()]).spawn());
    match started {
        Ok(_) => _ = slint::quit_event_loop(),
        Err(e) => crate::log(&format!("yeniden başlatılamadı: {e}")),
    }
}

/// Yeniden başlatıldıysa eski kopyanın bitmesini bekler.
pub fn wait_for_old() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let [flag, pid] = &args[..]
        && flag == AFTER
        && let Ok(pid) = pid.parse()
        && let Ok(old) = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) }
    {
        unsafe {
            WaitForSingleObject(old, 20_000);
            let _ = windows::Win32::Foundation::CloseHandle(old);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_as_numbers() {
        assert!(is_newer("0.10.0", "0.9.9") && is_newer("1.0", "0.9.9"));
        assert!(!is_newer("0.2.0", "0.2") && !is_newer("0.2.0", "0.2.0") && !is_newer("0.1.9", "0.2.0") && !is_newer("beta", "0.2.0"));
    }

    #[test]
    fn a_release_needs_our_file_and_its_digest() {
        let body = |url: &str, digest: &str| {
            format!(r#"{{"tag_name":"v1.2.0","assets":[{{"name":"x.zip"}},{{"name":"{FILE}","browser_download_url":"{url}","digest":"{digest}"}}]}}"#)
        };
        let digest = format!("sha256:{}", "AB".repeat(32));
        let ours = format!("{DOWNLOADS}v1.2.0/{FILE}");
        let release = read(&body(&ours, &digest)).unwrap();
        assert_eq!(release, Release { version: "1.2.0".into(), path: ours["https://github.com".len()..].into(), digest: "ab".repeat(32) });
        assert_eq!(read(&body("https://ornek.com/solis.exe", &digest)), None);
        assert_eq!(read(&body("https://github.com/baska/depo/releases/download/v1.2.0/solis.exe", &digest)), None);
        assert_eq!(read(&body(&ours, "")), None);
    }

    #[test]
    fn each_processor_gets_its_own_file() {
        let digest = format!("sha256:{}", "ab".repeat(32));
        let asset = |name: &str| format!(r#"{{"name":"{name}","browser_download_url":"{DOWNLOADS}v1.2.0/{name}","digest":"{digest}"}}"#);
        let body = |assets: &[String]| format!(r#"{{"tag_name":"v1.2.0","assets":[{}]}}"#, assets.join(","));
        let (ours, other) = if cfg!(target_arch = "aarch64") { ("solis-arm64.exe", "solis.exe") } else { ("solis.exe", "solis-arm64.exe") };
        assert!(read(&body(&[asset(other), asset(ours)])).unwrap().path.ends_with(&format!("/{ours}")));
        // Yayında bizimki yoksa ötekisi kurulmaz.
        assert_eq!(read(&body(&[asset(other)])), None);
    }

    #[test]
    fn digests_match_the_standard() {
        assert_eq!(sha256(b"abc").unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
