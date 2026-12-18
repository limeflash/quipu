//! Which projects have a color of their own on the map, shared by the map
//! of the Overview and the Projects screen: the pinned ones, then the
//! largest (or most recently written) active ones, eight in all. Pins and
//! the order are kept in the browser, per space.

/// At most this many projects are pinned.
pub const MAX_PINS: usize = 4;
/// Projects with nothing new for longer than this are in the archive.
pub const ARCHIVE_DAYS: u32 = 30;

/// Which projects get a color first.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Sort {
    Size,
    Recent,
}

/// What a project holds, for the order: its records, and whole days since
/// its newest one.
#[derive(Debug, Clone, Copy)]
pub struct Stat {
    pub n: usize,
    pub days: u32,
}

/// The order the map draws projects in, by their places in `keys`: the
/// colored ones, the other active ones, then the archive. Returns it with
/// the number colored and where the archive begins. Projects without
/// records are left out.
pub fn layout(keys: &[String], stats: &[Stat], sort: Sort, pins: &[String]) -> (Vec<usize>, usize, usize) {
    let by = |a: &usize, b: &usize| {
        let (x, y) = (&stats[*a], &stats[*b]);
        match sort {
            Sort::Size => y.n.cmp(&x.n).then(x.days.cmp(&y.days)),
            Sort::Recent => x.days.cmp(&y.days).then(y.n.cmp(&x.n)),
        }
        .then(a.cmp(b))
    };
    let pinned: Vec<usize> = pins
        .iter()
        .filter_map(|key| keys.iter().position(|k| k == key))
        .filter(|&i| stats[i].n > 0)
        .collect();
    let rest = (0..keys.len()).filter(|i| stats[*i].n > 0 && !pinned.contains(i));
    let (mut active, mut archived): (Vec<usize>, Vec<usize>) =
        rest.partition(|&i| stats[i].days <= ARCHIVE_DAYS);
    active.sort_by(by);
    archived.sort_by(by);
    let all = pinned.len() + active.len() + archived.len();
    let slots: usize = if all <= 9 { 9 } else { 8 };
    let take = slots.saturating_sub(pinned.len()).min(active.len());
    let top = pinned.len() + take;
    let arch_at = pinned.len() + active.len();
    let order = pinned.into_iter().chain(active).chain(archived).collect();
    (order, top, arch_at)
}

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

fn get(key: &str) -> Option<String> {
    storage()?.get_item(key).ok().flatten()
}

fn set(key: &str, value: &str) {
    if let Some(s) = storage() {
        let _ = s.set_item(key, value);
    }
}

/// The pinned projects of a space, in the order they were pinned.
pub fn pins(space: &str) -> Vec<String> {
    get(&format!("quipu.map.pins.{space}"))
        .map(|v| v.split('\n').filter(|p| !p.is_empty()).map(str::to_string).collect())
        .unwrap_or_default()
}

/// Pins or unpins a project; says whether anything changed (a fifth pin
/// does not). Everything that shows pins is told through `version`.
pub fn toggle(space: &str, key: &str, version: leptos::prelude::RwSignal<u32>) -> bool {
    use leptos::prelude::Update;
    let mut now = pins(space);
    if let Some(at) = now.iter().position(|p| p == key) {
        now.remove(at);
    } else if now.len() < MAX_PINS {
        now.push(key.to_string());
    } else {
        return false;
    }
    set(&format!("quipu.map.pins.{space}"), &now.join("\n"));
    version.update(|n| *n += 1);
    true
}

pub fn sort(space: &str) -> Sort {
    if get(&format!("quipu.map.sort.{space}")).as_deref() == Some("recent") {
        Sort::Recent
    } else {
        Sort::Size
    }
}

pub fn set_sort(space: &str, sort: Sort) {
    set(
        &format!("quipu.map.sort.{space}"),
        if sort == Sort::Recent { "recent" } else { "size" },
    );
}

/// Whole days since an ISO-8601 time.
pub fn days_since(iso: &str) -> u32 {
    let then = js_sys::Date::parse(iso);
    if then.is_nan() {
        return u32::MAX;
    }
    ((js_sys::Date::now() - then) / 86_400_000.0).max(0.0) as u32
}
