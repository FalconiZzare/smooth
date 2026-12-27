//! Start and search are one panel: typing turns the first into the second.
use crate::state::*;
use crate::ui::*;
use smooth_core::folders::{self, Drop, Pins};
use smooth_core::i18n::{plural, tr};
use smooth_core::{rect, Rect};

const PAD: f32 = 18.0;
const COLS: usize = 6;
/// The name of an open folder and the way back.
const FOLDER_HEAD: f32 = 50.0;
pub const ROWS: usize = 7;
const ROW: f32 = 50.0;
/// The card next to the results: its picture, names and button, and a line for everything else that can be done.
const CARD: f32 = 198.0;
const LINE: f32 = 34.0;

/// What is pinned in Start: the user's choice, or else the taskbar's pins.
pub fn pinned(st: &State) -> Vec<String> {
    match &st.cfg.bar.start_pins {
        Some(p) => p.clone(),
        None => st.pins().to_vec(),
    }
}
pub fn pins(st: &State) -> Pins {
    Pins { list: pinned(st), folders: st.cfg.bar.start_folders.clone() }
}
/// What is in the folder that is open.
fn opened(st: &State) -> Option<&[String]> {
    st.cfg.bar.start_folders.get(st.folder.as_ref()?).map(|f| f.apps.as_slice())
}
fn folder_name<'a>(st: &'a State, id: &str) -> &'a str {
    st.cfg.bar.start_folders.get(id).map(|f| f.name.as_str()).filter(|n| !n.is_empty()).unwrap_or(tr("Folder"))
}
/// Where `id` would go if it were dropped at a point of the scrolled part, which is so wide.
pub fn target(st: &State, id: &str, (x, y, w): (f32, f32, f32)) -> Option<Drop> {
    if searching(st) {
        return None;
    }
    let tile = (w / COLS as f32, tile_height(st));
    match opened(st) {
        Some(_) if y < FOLDER_HEAD => Some(Drop::Out),
        Some(apps) => folders::drop_at(apps, id, (x, y - FOLDER_HEAD), COLS, tile, false),
        None => folders::drop_at(&pinned(st), id, (x, y - 30.0), COLS, tile, true),
    }
}
/// The apps listed below the pins.
fn listed(st: &State) -> &[smooth_platform::apps::App] {
    if st.cfg.search.all_apps {
        &st.apps
    } else {
        &[]
    }
}
/// The icon, its name and the space around them.
fn tile_height(st: &State) -> f32 {
    52.0 + st.cfg.search.icon_size
}
fn searching(st: &State) -> bool {
    !st.draft(Field::Search).trim().is_empty()
}

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    if searching(st) {
        let list = (st.results.len().min(ROWS) as f32 * ROW).max(CARD + 3.0 * LINE);
        // Enough for any of them, so that it stays as it is while going through the list.
        let list = st.results.iter().take(ROWS).map(|h| CARD + h.more.len() as f32 * LINE).fold(list, f32::max);
        return (800.0f32.min(ctx.w - 24.0), PAD + 48.0 + 12.0 + list + 12.0 + 20.0 + PAD);
    }
    let pins = pinned(st).len().div_ceil(COLS).clamp(1, 3) as f32;
    let recent = if st.cfg.search.recent { st.recent.len().min(6).div_ceil(2) as f32 } else { 0.0 };
    // Pins, recent files and the beginning of all apps, so that it is clear there is more below.
    let apps = if listed(st).is_empty() { 0.0 } else { 34.0 + 2.4 * tile_height(st) };
    let list = 30.0 + pins * tile_height(st) + if recent > 0.0 { 34.0 + recent * 48.0 } else { 0.0 } + apps;
    // An open folder shows at least its first rows, however little is pinned.
    let list = opened(st).map_or(list, |apps| list.max(FOLDER_HEAD + apps.len().div_ceil(COLS).min(3) as f32 * tile_height(st)));
    (640.0, (PAD + 48.0 + 12.0 + list + 10.0 + 40.0 + PAD).min(ctx.h - 24.0))
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    let top = a.cut_top(48.0);
    ui.field(top, Field::Search, tr("Search apps, files and the web"), Some(g::SEARCH), 15.0);
    a.cut_top(12.0);
    if searching(st) {
        return results(ui, a);
    }
    let mut foot = a.cut_bottom(40.0);
    a.cut_bottom(10.0);
    let list = 30.0
        + pinned(st).len().div_ceil(COLS).max(1) as f32 * tile_height(st)
        + if recent(st) > 0 { 34.0 + recent(st).div_ceil(2) as f32 * 48.0 } else { 0.0 }
        + if listed(st).is_empty() { 0.0 } else { 34.0 + listed(st).len().div_ceil(COLS) as f32 * tile_height(st) };
    let list = match opened(st) {
        Some(apps) => FOLDER_HEAD + apps.len().div_ceil(COLS) as f32 * tile_height(st),
        None => list,
    };
    ui.out.body = Some((a, list));

    let me = foot.cut_left(260.0);
    let pic = rect(me.x, me.cy() - 15.0, 30.0, 30.0);
    ui.p.fill(pic, 15.0, c.accent);
    let name = if st.user.is_empty() { &st.cfg.general.name } else { &st.user };
    let initial: String = name.chars().next().unwrap_or('S').to_uppercase().collect();
    ui.center(&initial, pic, 13.5, 600, c.on_accent);
    ui.text(name, rect(pic.right() + 10.0, me.y, me.w - 40.0, me.h), 13.0, 600, c.text);
    ui.spot(me.inset(-4.0, 1.0), tr("Account settings"), 16.0, Act::Url("ms-settings:yourinfo".into()));
    for (gl, l, act) in [
        // Behind a menu, so that no single click turns the computer off.
        (g::POWER, tr("Power"), Act::Open(What::Menu(Menu::Power))),
        (g::LOCK, tr("Lock"), Act::Session(Session::Lock)),
        (g::SETTINGS, tr("Windows settings"), Act::Url("ms-settings:".into())),
    ] {
        let b = foot.cut_right(40.0);
        ui.icon_button(b.center(36.0, 36.0), gl, l, act).tip = Some(l.into());
    }
}
fn recent(st: &State) -> usize {
    if st.cfg.search.recent {
        st.recent.len().min(6)
    } else {
        0
    }
}

fn tile(ui: &mut Ui, r: Rect, id: &str) {
    let st = ui.st;
    let q = r.inset(4.0, 3.0);
    let icon = st.cfg.search.icon_size;
    let held = st.lift.as_ref().is_some_and(|l| l.id == id);
    let name = match st.cfg.bar.start_folders.get(id) {
        Some(f) => {
            let name = folder_name(st, id).to_string();
            let s = ui.spot(q, &name, 16.0, Act::Folder(Some(id.into())));
            s.alt = Act::Open(What::Menu(Menu::Folder(id.into())));
            s.detail = plural(f.apps.len() as u64, "item", "items");
            name
        }
        None => {
            let name = st.app_name(id);
            ui.spot(q, &name, 16.0, Act::Launch(id.into())).alt = Act::Open(What::Menu(Menu::StartApp(id.into())));
            name
        }
    };
    if let Some(s) = ui.out.spots.last_mut() {
        s.drag = Some(id.into());
    }
    // While it hangs on the pointer its place stays empty.
    if !held {
        face(ui, id, rect(q.cx() - icon / 2.0 - 4.0, q.y + 8.0, icon + 8.0, icon + 8.0));
    }
    ui.center(&name, rect(q.x + 5.0, q.bottom() - 28.0, q.w - 10.0, 20.0), 12.0, 400, if held { ui.c.faint } else { ui.c.text });
}

/// The picture of an app, or of a folder with the first apps in it.
pub fn face(ui: &mut Ui, id: &str, r: Rect) {
    let st = ui.st;
    let key = |id: &str| IconRef::App(st.cfg.bar.icons.get(id).map_or(id, |s| s.as_str()).into());
    let Some(f) = st.cfg.bar.start_folders.get(id) else {
        return ui.picture(&key(id), r.inset(4.0, 4.0));
    };
    ui.p.fill(r, r.h * 0.24, ui.c.track);
    ui.p.stroke(r, r.h * 0.24, 1.0, ui.c.line);
    let (edge, gap) = (r.h * 0.13, r.h * 0.07);
    let s = (r.h - 2.0 * edge - gap) / 2.0;
    for (i, app) in f.apps.iter().take(4).enumerate() {
        let (x, y) = ((i % 2) as f32, (i / 2) as f32);
        ui.picture(&key(app), rect(r.x + edge + x * (s + gap), r.y + edge + y * (s + gap), s, s));
    }
}
/// A tile that can be moved, with a mark for what is about to be dropped next to it. `last`: nothing comes after it.
fn pin(ui: &mut Ui, r: Rect, id: &str, last: bool) {
    let accent = ui.c.accent;
    let line = |ui: &mut Ui, x: f32| ui.p.fill(rect(x - 1.5, r.y + 10.0, 3.0, r.h - 20.0), 1.5, accent);
    tile(ui, r, id);
    match ui.st.lift.as_ref().and_then(|l| l.to.as_ref()) {
        Some(Drop::Into(to)) if to == id => {
            let q = r.inset(4.0, 3.0);
            ui.p.fill(q, 16.0, accent.alpha(0.16));
            ui.p.stroke(q, 16.0, 2.0, accent);
        }
        Some(Drop::Before(Some(next))) if next == id => line(ui, r.x + 1.5),
        Some(Drop::Before(None)) if last => line(ui, r.right() - 1.5),
        _ => {}
    }
}
fn folder(ui: &mut Ui, apps: &[String]) {
    let c = ui.c;
    let mut a = ui.p.area();
    let mut head = a.cut_top(FOLDER_HEAD).inset(2.0, 5.0);
    if ui.st.lift.as_ref().is_some_and(|l| l.to == Some(Drop::Out)) {
        ui.p.fill(head, 14.0, c.accent.alpha(0.16));
        ui.p.stroke(head, 14.0, 2.0, c.accent);
    }
    ui.icon_button(head.cut_left(40.0).center(34.0, 34.0), g::BACK, tr("Back"), Act::Folder(None));
    head.cut_left(4.0);
    ui.field(head.cut_left(280.0).center(280.0, 34.0), Field::Folder, tr("Folder"), None, 14.0);
    for (n, row) in apps.chunks(COLS).enumerate() {
        for (i, (id, r)) in row.iter().zip(a.cut_top(tile_height(ui.st)).columns(COLS, 0.0)).enumerate() {
            pin(ui, r, id, n * COLS + i + 1 == apps.len());
        }
    }
}

pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    if let Some(apps) = opened(st) {
        return folder(ui, apps);
    }
    let mut a = ui.p.area();
    ui.text(tr("Pinned"), a.cut_top(30.0).inset(6.0, 0.0), 13.0, 600, c.dim);
    let pins = pinned(st);
    if pins.is_empty() {
        ui.text(tr("Right-click an app to pin it here"), a.cut_top(tile_height(st)).inset(6.0, 0.0), 13.0, 400, c.faint);
    }
    for (n, row) in pins.chunks(COLS).enumerate() {
        for (i, (id, r)) in row.iter().zip(a.cut_top(tile_height(st)).columns(COLS, 0.0)).enumerate() {
            pin(ui, r, id, n * COLS + i + 1 == pins.len());
        }
    }
    if recent(st) > 0 {
        ui.text(tr("Recent"), a.cut_top(34.0).inset(6.0, 0.0), 13.0, 600, c.dim);
        for row in st.recent[..recent(st)].chunks(2) {
            for ((name, path), mut r) in row.iter().zip(a.cut_top(48.0).columns(2, 6.0)) {
                r = r.inset(2.0, 2.0);
                ui.spot(r, name, 12.0, Act::Url(path.clone())).alt = Act::Open(What::Menu(Menu::File(path.clone())));
                r.cut_left(8.0);
                ui.picture(&IconRef::File(path.clone()), r.cut_left(28.0).center(26.0, 26.0));
                r.cut_left(10.0);
                ui.text(name, r, 12.5, 400, c.text);
            }
        }
    }
    // The list takes a moment after the start.
    if !listed(st).is_empty() {
        ui.text(tr("All apps"), a.cut_top(34.0).inset(6.0, 0.0), 13.0, 600, c.dim);
    }
    for row in listed(st).chunks(COLS) {
        for (app, r) in row.iter().zip(a.cut_top(tile_height(st)).columns(COLS, 0.0)) {
            tile(ui, r, &app.id);
        }
    }
}

fn results(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let mut foot = a.cut_bottom(20.0);
    for (key, what) in [("Enter", tr("Open")), ("Ctrl + Enter", tr("As administrator")), ("↑ ↓", tr("Choose")), ("Esc", tr("Close"))] {
        let w = ui.p.measure(key, 11.0, 600) + 12.0;
        let k = foot.cut_left(w);
        ui.p.fill(k, 6.0, c.track);
        ui.center(key, k, 11.0, 600, c.dim);
        foot.cut_left(7.0);
        let w = ui.p.measure(what, 11.5, 400) + 18.0;
        ui.text(what, foot.cut_left(w), 11.5, 400, c.faint);
    }
    a.cut_bottom(12.0);
    let mut side = a.cut_right(a.w * 0.4);
    a.cut_right(14.0);
    if st.results.is_empty() {
        ui.empty(a, g::SEARCH, tr("Nothing found"), st.draft(Field::Search));
        return;
    }
    for (i, h) in st.results.iter().take(ROWS).enumerate() {
        let r = a.cut_top(ROW);
        let q = r.inset(0.0, 1.5);
        if i == st.selected {
            ui.out.ring = Some((q, 13.0));
        }
        let s = ui.spot(q, &format!("{}. {}", h.title, h.kind), 13.0, Act::Result(i));
        s.role = Role::Radio(i == st.selected);
        s.alt = match (&h.act, &h.icon) {
            (Act::Launch(id), _) => Act::Open(What::Menu(Menu::StartApp(id.clone()))),
            (_, IconRef::File(p)) => Act::Open(What::Menu(Menu::File(p.clone()))),
            _ => Act::None,
        };
        let mut r = q.inset(10.0, 0.0);
        ui.picture(&h.icon, r.cut_left(30.0).center(28.0, 28.0));
        r.cut_left(12.0);
        let w = ui.p.measure(h.kind, 11.5, 400) + 4.0;
        ui.right(h.kind, r.cut_right(w), 11.5, 400, c.faint);
        r.cut_right(8.0);
        if h.sub.is_empty() {
            ui.text(&h.title, r, 13.5, 600, c.text);
        } else {
            ui.text(&h.title, rect(r.x, r.y + 5.0, r.w, 20.0), 13.5, 600, c.text);
            ui.text(&h.sub, rect(r.x, r.y + 24.0, r.w, 17.0), 11.5, 400, c.dim);
        }
    }
    let Some(h) = st.results.get(st.selected) else { return };
    ui.card(side);
    side = side.inset(14.0, 16.0);
    let file = matches!(h.icon, IconRef::File(_));
    let pic = side.cut_top(if file { 76.0 } else { 62.0 });
    match &h.icon {
        IconRef::File(p) => ui.picture(&IconRef::File(format!("preview:{p}")), pic.center(110.0, 72.0)),
        i => ui.picture(i, pic.center(58.0, 58.0)),
    }
    side.cut_top(10.0);
    ui.center(&h.title, side.cut_top(24.0), 16.0, 600, c.text);
    ui.center(if h.sub.is_empty() { h.kind } else { &h.sub }, side.cut_top(20.0), 12.0, 400, c.dim);
    side.cut_top(12.0);
    ui.button(side.cut_top(36.0), None, tr("Open"), Kind::Primary, Act::Result(st.selected));
    for (gl, l, act) in &h.more {
        if side.h < LINE {
            break;
        }
        side.cut_top(2.0);
        let mut r = side.cut_top(32.0);
        let bad = *gl == g::DELETE;
        ui.spot(r, l, 10.0, act.clone());
        r.cut_left(10.0);
        ui.p.icon(*gl, r.cut_left(18.0), 14.0, if bad { c.bad } else { c.dim });
        r.cut_left(10.0);
        ui.text(l, r, 13.0, 400, if bad { c.bad } else { c.text });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_folder_fits_and_takes_what_is_dropped() {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let mut st = State::new(Default::default(), look);
        st.cfg.search.all_apps = false;
        st.cfg.bar.start_pins = Some(vec!["folder:1".into(), "x".into()]);
        let apps = (0..8).map(|i| i.to_string()).collect();
        st.cfg.bar.start_folders.insert("folder:1".into(), folders::Folder { name: String::new(), apps });
        let ctx = Ctx { apps: 0, monitor: 0, w: 1920.0, h: 1080.0 };
        let (closed, tile) = (size(&st, ctx).1, tile_height(&st));
        assert_eq!(target(&st, "x", (50.0, 60.0, 600.0)), Some(Drop::Into("folder:1".into())));
        assert_eq!(target(&st, "x", (50.0, -9.0, 600.0)), None);
        st.folder = Some("folder:1".into());
        assert_eq!(size(&st, ctx).1 - closed, FOLDER_HEAD + 2.0 * tile - 30.0 - tile);
        assert_eq!(target(&st, "7", (50.0, -9.0, 600.0)), Some(Drop::Out));
        assert_eq!(target(&st, "7", (10.0, FOLDER_HEAD + 5.0, 600.0)), Some(Drop::Before(Some("0".into()))));
    }
}
