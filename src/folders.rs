//! Bardaki uygulama klasörleri: açılan kutu, menüler ve bırakılan simgeler.

use windows::Win32::Foundation::HWND;

use crate::lang::tr;
use crate::menu::{self, Item, header, item, separator};
use crate::{App, catalog, gauges};

/// Programın adını arka planda öğrenir; dosyasından okumak sürebilir.
pub fn named(program: String, done: impl FnOnce(&App, String, String) + Send + 'static) {
    catalog::worker(move || {
        let name = catalog::display_name(&program).unwrap_or_else(|| gauges::program_name(&program));
        crate::on_app(move |app| done(app, program, name));
    });
}

/// Python gibi genel programlar tek başına açılınca uygulamayı getirmez.
pub fn can_hold(program: &str) -> bool {
    !program.is_empty() && !crate::tray::is_host(program)
}

/// Simge bir başkasının ya da klasörün üstüne bırakıldı.
pub fn join(app: &App, from: usize, into: usize) {
    let target = (app.apps.folder(into), app.apps.program(into));
    let program = app.apps.program(from).filter(|p| can_hold(p));
    app.apps.hold(false);
    match (program, target) {
        (Some(program), (Some(folder), _)) => put(program, folder),
        (Some(program), (None, Some(other))) if can_hold(&other) && !crate::apps::same(&other, &program) => {
            named(other, move |_, other, other_name| {
                named(program, move |app, program, name| {
                    app.apps.new_folder(vec![(other, other_name), (program, name)]);
                });
            });
        }
        _ => {}
    }
}

fn put(program: String, folder: String) {
    named(program, move |app, program, name| {
        if !app.apps.put_in_folder(&folder, &program, &name) {
            tell_full(app);
        }
    });
}

pub fn tell_full(app: &App) {
    app.notice.show(app, crate::notice::News { glyph: "\u{E8B7}", name: tr("Klasör dolu").into(), detail: trf!("En çok {} uygulama sığar", crate::apps::FOLDER_ROOM), ..Default::default() });
}

/// Klasörün kutusu, simgesinin hizasında.
pub fn open(app: &App, folder: &str) {
    let Some((name, items)) = contents(app, folder) else { return };
    app.menu.open_folder(app, folder, &name, items);
}

/// Bara sığmayan uygulamalar, sondaki düğmenin üstünde.
pub fn open_rest(app: &App, from: usize, center: f32) {
    app.close_popups();
    // Kutu açıkken pencere kapanmış, numarası başkasına geçmiş olabilir.
    let live = |app: &App, window: Option<HWND>, program: &str| window.filter(|hwnd| app.apps.program_of(*hwnd).as_deref() == Some(program));
    let rest = app.apps.rest(from).into_iter().map(|(window, program, name, face)| {
        let (open, more, label) = (program.clone(), program, name.clone());
        let click = move |app: &App| match live(app, window, &open) {
            Some(hwnd) => app.apps.toggle_window(hwnd),
            None if face.folder => self::open(app, &open),
            None => app.apps.open_program(&open),
        };
        menu::cell(name, face.icon, !face.closed, click, move |app| match app.apps.folder_apps(&more) {
            Some((name, _)) => app.menu.open(app, items(app, &more, &name)),
            None => {
                let window = live(app, window, &more);
                menu::open_for_program(app, menu::program_items(app, &more, window), more.clone(), window, label.as_str().into());
            }
        })
    });
    app.menu.open_grid(app, rest.collect(), center);
}

/// Kutu açıkken içi değişti.
pub fn refresh(app: &App) {
    let folder = app.menu.folder();
    if let Some((_, items)) = folder.and_then(|folder| contents(app, &folder)) {
        app.menu.refill_grid(items);
    }
}

fn contents(app: &App, folder: &str) -> Option<(String, Vec<Item>)> {
    let (name, apps) = app.apps.folder_apps(folder)?;
    let mut items: Vec<Item> = apps
        .into_iter()
        .map(|inside| {
            let (open, more) = (inside.program.clone(), inside.program.clone());
            let title = slint::SharedString::from(&inside.name);
            let running = !inside.windows.is_empty();
            menu::cell(inside.name, inside.icon, running, move |app| app.apps.open_program(&open), move |app| {
                let window = app.apps.windows_of(&more).first().copied();
                menu::open_for_program(app, inside_items(app, &more, window), more.clone(), window, title.clone());
            })
        })
        .collect();
    if items.len() < crate::apps::FOLDER_ROOM {
        let folder = folder.to_owned();
        items.push(item("\u{E710}", tr("Ekle"), move |app| app.search.pick_for(app, &folder)));
    }
    Some((name, items))
}

/// Klasördeki uygulamaya sağ tıklanınca.
fn inside_items(app: &App, program: &str, window: Option<HWND>) -> Vec<Item> {
    let mut items = menu::program_items(app, program, window);
    items.push(separator());
    let (p, q) = (program.to_owned(), program.to_owned());
    items.push(item("\u{E718}", tr("Klasörden bara taşı"), move |app| app.apps.take_out(&p, true)));
    items.push(item("\u{E711}", tr("Klasörden sil"), move |app| app.apps.take_out(&q, false)));
    items
}

/// Bardaki klasöre sağ tıklanınca.
pub fn items(app: &App, folder: &str, name: &str) -> Vec<Item> {
    let [open_it, add, gone] = [folder.to_owned(), folder.to_owned(), folder.to_owned()];
    let mut items = vec![
        header(Default::default(), "\u{E8B7}", name),
        item("\u{E838}", tr("Aç ve adını değiştir"), move |app| {
            open(app, &open_it);
            app.menu.edit_name();
        }),
    ];
    if app.apps.folder_apps(folder).is_some_and(|(_, apps)| apps.len() < crate::apps::FOLDER_ROOM) {
        items.push(item("\u{E710}", tr("Uygulama ekle"), move |app| app.search.pick_for(app, &add)));
    }
    items.push(item("\u{E8F4}", tr("Klasörü dağıt"), move |app| app.apps.dissolve(&gone)));
    items
}

/// "Klasöre koy" sayfası.
pub fn choices(app: &App, program: &str) -> Vec<Item> {
    let mut items = vec![header(Default::default(), "\u{E8B7}", tr("Hangi klasöre?"))];
    for (folder, name) in app.apps.folders() {
        let program = program.to_owned();
        items.push(item("\u{E8B7}", name, move |_| put(program.clone(), folder.clone())));
    }
    let program = program.to_owned();
    items.push(item("\u{E8F4}", tr("Yeni klasör"), move |_| {
        named(program.clone(), |app, program, name| {
            let folder = app.apps.new_folder(vec![(program, name)]);
            open(app, &folder);
            app.menu.edit_name();
        });
    }));
    items
}

/// Boş bir klasör açar ve adını sorar.
pub fn create(app: &App) {
    let folder = app.apps.new_folder(Vec::new());
    open(app, &folder);
    app.menu.edit_name();
}
