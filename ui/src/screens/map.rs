//! The map of the memory on the Overview: every record a dot, grouped by
//! project. The drawing and the behaviour follow the design's own code
//! (docs/UI.md) step for step; only the dots are real.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use leptos::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::CanvasRenderingContext2d;

use crate::api;
use crate::app::{Screen, ctx};
use crate::fmt;
use crate::i18n::{tf, tn, tr};

const W: f64 = 780.0;
const H: f64 = 160.0;
/// The frame the dots sit in: from `TOP`, `BOX` high.
const TOP: f64 = 44.5;
const BOX: f64 = 109.0;
const RADIUS: f64 = 10.0;
/// The design's grid: a dot every 7 px, 14 to a column, 4 px wide.
const PITCH: f64 = 7.0;
const ROWS: usize = 14;
/// A memory too big for that grid gets a finer one, down to this.
const MIN_PITCH: f64 = 3.0;
/// Space a segment keeps around its columns.
const SEG_PAD: f64 = 12.0;
const SCAN_MS: f64 = 1900.0;
const RECOLOR_MS: f64 = 650.0;
const PROJECT_COLORS: [&str; 9] = [
    "#4C8DFF", "#3DDC6E", "#F2468E", "#9B6BFF", "#22C7D9", "#F5C518", "#A1A1AA", "#FF8A3D",
    "#FF4D5E",
];
const MACHINE_COLORS: [&str; 2] = ["#4C8DFF", "#FF8A3D"];
const WHITE: &str = "#FFFFFF";

/// What the dots are colored by, and what the legend lists.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Mode {
    Project,
    Kind,
    Machine,
}

const MODES: [(Mode, &str); 3] = [
    (Mode::Project, "Project"),
    (Mode::Kind, "Kind"),
    (Mode::Machine, "Machine"),
];

/// One entry of a legend: the mode it belongs to and its place there.
type Pick = (Mode, usize);

struct Dot {
    x: f64,
    y: f64,
    seg: usize,
    kind: usize,
    machine: usize,
    /// Whole days since it was written.
    day: u32,
    /// Unix seconds.
    written: f64,
    old: bool,
    /// Drawn at full strength: written this week, or one of the few older
    /// ones the design lights up, more of them the newer they are.
    lit: bool,
    /// How far it is shown, 0 to 1; it moves toward its target every frame.
    k: f64,
    speed: f64,
    /// Where an out-of-date dot flies in from.
    dx: f64,
    dy: f64,
    id: String,
}

struct Sweep {
    t0: f64,
    dur: f64,
    /// A scan hides what the beam has not reached; a recoloring shows it in
    /// the colors of `from`.
    hide: bool,
    from: Mode,
}

#[derive(Default)]
struct Engine {
    dots: Vec<Dot>,
    /// `(x, width)` of each project's segment.
    segs: Vec<(f64, f64)>,
    projects: Vec<String>,
    kinds: Vec<String>,
    machines: Vec<String>,
    pitch: f64,
    /// Records left out because even the finest grid has no room for them.
    left_out: usize,
    mx: f64,
    my: f64,
    sweep: Option<Sweep>,
    /// What the last frame drew, to skip a frame that would draw the same.
    drawn: Option<Stamp>,
}

/// Everything a still frame depends on.
#[derive(Clone, PartialEq)]
struct Stamp {
    mode: Mode,
    hover: Option<Pick>,
    focus: Option<Pick>,
    dot: Option<usize>,
    rewind: u32,
    hide_old: bool,
    mouse: (i32, i32),
    scale: i32,
}

/// The design's generator, so that the scatter of lit dots looks as it does
/// there and the same record always gets the same numbers.
struct Rnd(u64);

impl Rnd {
    fn next(&mut self) -> f64 {
        self.0 = (self.0 * 16807) % 2_147_483_647;
        self.0 as f64 / 2_147_483_647.0
    }
}

fn now() -> f64 {
    js_sys::Date::now()
}

fn iso(unix_secs: f64) -> String {
    String::from(js_sys::Date::new(&(unix_secs * 1000.0).into()).to_iso_string())
}

fn reduced_motion() -> bool {
    window()
        .match_media("(prefers-reduced-motion: reduce)")
        .ok()
        .flatten()
        .is_some_and(|m| m.matches())
}

fn project_color(i: usize) -> &'static str {
    PROJECT_COLORS[i % PROJECT_COLORS.len()]
}

fn machine_color(i: usize) -> &'static str {
    MACHINE_COLORS[i % MACHINE_COLORS.len()]
}

impl Engine {
    /// Lays the records out as the design does: a segment per project, its
    /// records down columns, oldest first.
    fn new(map: api::Map) -> Engine {
        let today = now() / 1000.0;
        let mut per_project = vec![0usize; map.projects.len()];
        for dot in &map.dots {
            if let Some(n) = per_project.get_mut(dot.0) {
                *n += 1;
            }
        }
        // The design's grid when everything fits in it, else the finest one
        // that holds everything, else the finest one and only the newest.
        let width = |pitch: f64, rows: usize, counts: &[usize]| -> f64 {
            counts
                .iter()
                .map(|&n| n.div_ceil(rows) as f64 * pitch + SEG_PAD)
                .sum()
        };
        let rows_at = |pitch: f64| {
            if pitch == PITCH {
                ROWS
            } else {
                (ROWS as f64 * PITCH / pitch) as usize
            }
        };
        let mut pitch = PITCH;
        while pitch > MIN_PITCH && width(pitch, rows_at(pitch), &per_project) > W {
            pitch -= 1.0;
        }
        let rows = rows_at(pitch);
        let mut shown = per_project.clone();
        while width(pitch, rows, &shown) > W {
            let Some(biggest) = shown.iter_mut().max() else {
                break;
            };
            if *biggest <= rows {
                break;
            }
            *biggest -= rows;
        }

        let mut segs = Vec::with_capacity(shown.len());
        let mut x = 0.0;
        for &n in &shown {
            let w = n.div_ceil(rows) as f64 * pitch + SEG_PAD;
            segs.push((x, w));
            x += w;
        }
        // Of a project that does not fit whole, the oldest are left out.
        let mut skip: Vec<usize> = per_project
            .iter()
            .zip(&shown)
            .map(|(all, kept)| all - kept)
            .collect();
        let left_out = skip.iter().sum();
        let mut placed = vec![0usize; shown.len()];
        let mut dots = Vec::with_capacity(map.dots.len());
        for (seg, kind, machine, written, flags, id) in map.dots {
            if seg >= shown.len() {
                continue;
            }
            if skip[seg] > 0 {
                skip[seg] -= 1;
                continue;
            }
            let j = placed[seg];
            placed[seg] += 1;
            let day = ((today - written) / 86_400.0).max(0.0) as u32;
            let age = (j as f64 / shown[seg].max(1) as f64).min(1.0);
            let mut rnd = Rnd(u64::from_str_radix(&id, 16).unwrap_or(77) % 2_147_483_646 + 1);
            rnd.next();
            dots.push(Dot {
                x: segs[seg].0 + SEG_PAD / 2.0 + (j / rows) as f64 * pitch + pitch / 2.0,
                y: 50.0 + (j % rows) as f64 * pitch + pitch / 2.0,
                seg,
                kind,
                machine,
                day,
                written,
                old: flags & 1 != 0,
                lit: day < 7 || rnd.next() < 0.04 + 0.22 * age * age,
                k: 1.0,
                speed: 0.06 + rnd.next() * 0.14,
                dx: rnd.next() * 44.0 - 12.0,
                dy: -(18.0 + rnd.next() * 34.0),
                id,
            });
        }
        Engine {
            dots,
            segs,
            projects: map.projects,
            kinds: map.kinds,
            machines: map.machines,
            pitch,
            left_out,
            mx: -999.0,
            my: -999.0,
            ..Engine::default()
        }
    }

    fn color(&self, dot: &Dot, mode: Mode) -> &'static str {
        match mode {
            Mode::Project => project_color(dot.seg),
            Mode::Kind => fmt::kind_color(self.kinds.get(dot.kind).map_or("", String::as_str)),
            Mode::Machine => machine_color(dot.machine),
        }
    }

    fn matches(dot: &Dot, pick: Pick) -> bool {
        match pick.0 {
            Mode::Project => dot.seg == pick.1,
            Mode::Kind => dot.kind == pick.1,
            Mode::Machine => dot.machine == pick.1,
        }
    }

    /// How many dots each entry of a legend has, and how many dots there are
    /// with and without the rewind: `(per entry, visible, all)`.
    fn counts(&self, mode: Mode, rewind: u32, hide_old: bool) -> (Vec<usize>, usize, usize) {
        let len = match mode {
            Mode::Project => self.projects.len(),
            Mode::Kind => self.kinds.len(),
            Mode::Machine => self.machines.len(),
        };
        let mut per = vec![0usize; len];
        let (mut visible, mut all) = (0, 0);
        for d in &self.dots {
            if d.old && hide_old {
                continue;
            }
            all += 1;
            if d.day < rewind {
                continue;
            }
            visible += 1;
            let at = match mode {
                Mode::Project => d.seg,
                Mode::Kind => d.kind,
                Mode::Machine => d.machine,
            };
            if let Some(n) = per.get_mut(at) {
                *n += 1;
            }
        }
        (per, visible, all)
    }
}

/// The design's `shape`: a box whose left and right corners round apart.
fn shape(c: &CanvasRenderingContext2d, x: f64, y: f64, w: f64, h: f64, left: f64, right: f64) {
    c.begin_path();
    c.move_to(x + left, y);
    c.line_to(x + w - right, y);
    let _ = c.arc_to(x + w, y, x + w, y + right, right);
    c.line_to(x + w, y + h - right);
    let _ = c.arc_to(x + w, y + h, x + w - right, y + h, right);
    c.line_to(x + left, y + h);
    let _ = c.arc_to(x, y + h, x, y + h - left, left);
    c.line_to(x, y + left);
    let _ = c.arc_to(x, y, x + left, y, left);
    c.close_path();
}

/// One frame, as the design's `frame`. Says whether anything is still
/// moving, so that a still map is not drawn again.
#[allow(clippy::too_many_arguments)]
fn draw(
    c: &CanvasRenderingContext2d,
    e: &mut Engine,
    dpr: f64,
    stamp: &Stamp,
    reduce: bool,
    empty: bool,
) -> bool {
    let t = now();
    let _ = c.set_transform(dpr, 0.0, 0.0, dpr, 0.0, 0.0);
    c.clear_rect(0.0, 0.0, W, H);
    let mut beam = f64::INFINITY;
    if let Some(sw) = &e.sweep {
        let q = (t - sw.t0) / sw.dur;
        if q >= 1.0 {
            e.sweep = None;
        } else {
            beam = q * (W + 50.0);
        }
    }
    let act = stamp.hover.or(stamp.focus);
    let hiding = e.sweep.as_ref().is_some_and(|sw| sw.hide);
    let recolor_from = e.sweep.as_ref().filter(|sw| !sw.hide).map(|sw| sw.from);
    let sweeping = e.sweep.is_some();

    shape(c, 0.5, TOP, W - 1.0, BOX, RADIUS, RADIUS);
    c.set_fill_style_str("#121316");
    c.fill();
    c.set_stroke_style_str("#232428");
    c.set_line_width(1.0);
    c.stroke();
    if empty {
        return false;
    }

    c.save();
    if hiding {
        c.begin_path();
        c.rect(0.0, 0.0, beam.min(W), H);
        c.clip();
    }
    let last = e.segs.len().saturating_sub(1);
    for (i, &(x, w)) in e.segs.iter().enumerate() {
        let on = act == Some((Mode::Project, i));
        let dim = act.is_some() && !on;
        let color = if stamp.mode == Mode::Project {
            project_color(i)
        } else {
            "#6B6C73"
        };
        // The outer frame is round: so is the segment that touches an end.
        let at_end = i == last && x + w >= W - 0.5;
        shape(
            c,
            x + 0.5,
            TOP,
            if at_end { w - 1.0 } else { w },
            BOX,
            if i == 0 { RADIUS } else { 0.0 },
            if at_end { RADIUS } else { 0.0 },
        );
        c.set_global_alpha(if on { 0.16 } else { 0.07 } * if dim { 0.4 } else { 1.0 });
        c.set_fill_style_str(color);
        c.fill();
        c.set_global_alpha(if dim {
            0.2
        } else if on {
            1.0
        } else {
            0.6
        });
        c.set_stroke_style_str(color);
        c.set_shadow_color(color);
        c.set_shadow_blur(if dim {
            0.0
        } else if on {
            18.0
        } else {
            7.0
        });
        c.stroke();
        c.set_shadow_blur(0.0);
    }
    c.restore();

    let base = (e.pitch - 3.0).max(2.0);
    let (mx, my) = (e.mx, e.my);
    let mut moving = sweeping;
    for n in 0..e.dots.len() {
        let d = &e.dots[n];
        if hiding && d.x > beam {
            continue;
        }
        let mode = match recolor_from {
            Some(from) if d.x > beam => from,
            _ => stamp.mode,
        };
        let mut color = e.color(d, mode);
        let visible = d.day >= stamp.rewind && !(d.old && stamp.hide_old);
        let target = if visible { 1.0 } else { 0.0 };
        let k = if reduce {
            target
        } else {
            d.k + (target - d.k) * d.speed
        };
        let settled = (k - target).abs() < 0.002;
        let k = if settled { target } else { k };
        moving |= !settled;
        let (x0, y0, old, lit, dx, dy) = (d.x, d.y, d.old, d.lit, d.dx, d.dy);
        let matched = act.is_none_or(|pick| Engine::matches(d, pick));
        e.dots[n].k = k;
        if k < 0.02 {
            continue;
        }
        let mut a = if lit {
            1.0
        } else if act.is_some() && matched {
            0.55
        } else {
            0.3
        };
        if !matched {
            a *= 0.2;
        }
        let (mut x, mut y, mut s) = (x0, y0, base);
        // Dots near the pointer swell, brighten and lean away from it.
        let (ox, oy) = (x - mx, y - my);
        let q2 = ox * ox + oy * oy;
        if q2 < 2500.0 {
            let dist = q2.sqrt().max(1.0);
            let f = 1.0 - dist / 50.0;
            s += f * f * base;
            a = (a + f * 0.7).min(1.0);
            x += ox / dist * f * 5.0;
            y += oy / dist * f * 5.0;
        }
        if sweeping && beam >= x0 && beam - x0 < 46.0 {
            let f = 1.0 - (beam - x0) / 46.0;
            if f > 0.35 {
                color = WHITE;
            }
            a = a.max(f);
        }
        if k < 1.0 {
            if old {
                x += dx * (1.0 - k);
                y += dy * (1.0 - k);
                color = WHITE;
            } else {
                s *= k;
            }
            a *= (k * 1.6).min(1.0);
        }
        if stamp.dot == Some(n) {
            a = 1.0;
            s = base + 5.0;
        }
        c.set_global_alpha(a);
        if old && k > 0.98 {
            c.set_stroke_style_str(color);
            c.set_line_width(1.0);
            c.stroke_rect(x - s / 2.0 + 0.5, y - s / 2.0 + 0.5, s - 1.0, s - 1.0);
        } else {
            c.set_fill_style_str(color);
            c.fill_rect(x - s / 2.0, y - s / 2.0, s, s);
            if a > 0.8 {
                c.set_global_alpha(a * 0.16);
                c.fill_rect(x - s, y - s, s * 2.0, s * 2.0);
            }
        }
    }
    c.set_global_alpha(1.0);
    moving
}

#[component]
pub fn MemoryMap() -> impl IntoView {
    let shared = ctx();
    let canvas = NodeRef::<leptos::html::Canvas>::new();
    let engine = StoredValue::new_local(Engine::default());
    let reduce = reduced_motion();

    let mode = RwSignal::new(Mode::Project);
    let hover = RwSignal::new(None::<Pick>);
    let focus = RwSignal::new(None::<Pick>);
    let dot = RwSignal::new(None::<usize>);
    let rewind = RwSignal::new(0u32);
    let hide_old = RwSignal::new(false);
    let scanning = RwSignal::new(true);
    let count = RwSignal::new(0usize);
    // Rises when new dots are in the engine, for what is worked out from them.
    let loaded = RwSignal::new(0u32);
    let failed = RwSignal::new(None::<api::Failure>);
    let counter = StoredValue::new_local(None::<IntervalHandle>);

    let stop_counter = move || {
        if let Some(handle) = counter.try_update_value(Option::take).flatten() {
            handle.clear();
        }
    };
    // The design's scan: the beam crosses the map while the number counts up.
    let start_scan = move || {
        stop_counter();
        let total = engine.with_value(|e| e.dots.len());
        if reduce || total == 0 {
            engine.update_value(|e| e.sweep = None);
            scanning.set(false);
            count.set(total);
            return;
        }
        let t0 = now();
        engine.update_value(|e| {
            e.sweep = Some(Sweep {
                t0,
                dur: SCAN_MS,
                hide: true,
                from: Mode::Project,
            })
        });
        scanning.set(true);
        count.set(0);
        dot.set(None);
        let handle = set_interval_with_handle(
            move || {
                let q = ((now() - t0) / SCAN_MS).min(1.0);
                count.set((total as f64 * q).round() as usize);
                if q >= 1.0 {
                    scanning.set(false);
                    stop_counter();
                }
            },
            Duration::from_millis(50),
        );
        counter.set_value(handle.ok());
    };
    let load = move || {
        leptos::task::spawn_local(async move {
            match api::get::<api::Map>("/api/map").await {
                Ok(map) => {
                    failed.set(None);
                    engine.set_value(Engine::new(map));
                    hover.set(None);
                    // A record's card can send the reader here to see where
                    // its project sits.
                    let wanted = shared.map_focus.get_untracked().and_then(|key| {
                        engine.with_value(|e| e.projects.iter().position(|p| *p == key))
                    });
                    shared.map_focus.set(None);
                    focus.set(wanted.map(|i| (Mode::Project, i)));
                    loaded.update(|n| *n += 1);
                    start_scan();
                }
                Err(failure) => failed.set(Some(failure)),
            }
        });
    };
    load();

    let alive = Arc::new(AtomicBool::new(true));
    on_cleanup({
        let alive = Arc::clone(&alive);
        move || {
            alive.store(false, Ordering::Relaxed);
            stop_counter();
        }
    });
    fn frame(
        alive: Arc<AtomicBool>,
        canvas: NodeRef<leptos::html::Canvas>,
        engine: StoredValue<Engine, LocalStorage>,
        read: impl Fn() -> Stamp + Copy + 'static,
        reduce: bool,
    ) {
        if !alive.load(Ordering::Relaxed) {
            return;
        }
        if let Some(cv) = canvas.get_untracked() {
            let dpr = window().device_pixel_ratio().max(1.0);
            if f64::from(cv.width()) != (W * dpr).round() {
                cv.set_width((W * dpr).round() as u32);
                cv.set_height((H * dpr).round() as u32);
                engine.update_value(|e| e.drawn = None);
            }
            let context = cv
                .get_context("2d")
                .ok()
                .flatten()
                .and_then(|c| c.dyn_into::<CanvasRenderingContext2d>().ok());
            if let Some(c) = context {
                engine.update_value(|e| {
                    let mut stamp = read();
                    stamp.mouse = (e.mx as i32, e.my as i32);
                    stamp.scale = (dpr * 100.0) as i32;
                    if e.sweep.is_none() && e.drawn.as_ref() == Some(&stamp) {
                        return;
                    }
                    let empty = e.dots.is_empty();
                    let moving = draw(&c, e, dpr, &stamp, reduce, empty);
                    e.drawn = (!moving).then_some(stamp);
                });
            }
        }
        request_animation_frame(move || frame(alive, canvas, engine, read, reduce));
    }
    let read = move || Stamp {
        mode: mode.get_untracked(),
        hover: hover.get_untracked(),
        focus: focus.get_untracked(),
        dot: dot.get_untracked(),
        rewind: rewind.get_untracked(),
        hide_old: hide_old.get_untracked(),
        mouse: (0, 0),
        scale: 0,
    };
    frame(Arc::clone(&alive), canvas, engine, read, reduce);

    let act = move || hover.get().or(focus.get());
    let counts = move || {
        loaded.track();
        engine.with_value(|e| e.counts(mode.get(), rewind.get(), hide_old.get()))
    };
    let entry = move |pick: Pick| -> (String, &'static str) {
        engine.with_value(|e| match pick.0 {
            Mode::Project => (
                fmt::project(e.projects.get(pick.1).map_or("", String::as_str)),
                project_color(pick.1),
            ),
            Mode::Kind => {
                let kind = e.kinds.get(pick.1).map_or("", String::as_str);
                (kind.to_string(), fmt::kind_color(kind))
            }
            Mode::Machine => (
                fmt::machine(
                    e.machines.get(pick.1).map_or("", String::as_str),
                    &shared.machine(),
                ),
                machine_color(pick.1),
            ),
        })
    };
    let has_data = move || {
        loaded.track();
        engine.with_value(|e| !e.dots.is_empty())
    };
    let out_of_date = move || {
        loaded.track();
        engine.with_value(|e| e.dots.iter().filter(|d| d.old).count())
    };

    // The line under the number: `(swatch, lead, lead color, text, mono)`.
    let sub = move || -> (&'static str, String, &'static str, String, bool) {
        const TEXT: &str = "#F2F2F3";
        const GREY: &str = "#85868C";
        loaded.track();
        if !has_data() {
            return (
                GREY,
                String::new(),
                TEXT,
                tr("Each record will show here as a dot once the first session is captured").into(),
                false,
            );
        }
        let status = shared.status.get().and_then(Result::ok);
        if scanning.get() {
            let (space, machine) = status.map(|s| (s.space, s.machine)).unwrap_or_default();
            return (
                TEXT,
                tr("Reading").into(),
                TEXT,
                format!("~/.quipu/{space}/log/{machine}/"),
                true,
            );
        }
        if let Some(n) = dot.get() {
            return engine.with_value(|e| {
                let Some(d) = e.dots.get(n) else {
                    return (GREY, String::new(), TEXT, String::new(), false);
                };
                (
                    e.color(d, mode.get()),
                    format!("#{}", d.id),
                    TEXT,
                    format!(
                        "{} · {} · {} · {}{}",
                        e.kinds.get(d.kind).map_or("", String::as_str),
                        fmt::project(e.projects.get(d.seg).map_or("", String::as_str)),
                        fmt::date(&iso(d.written)),
                        fmt::machine(
                            e.machines.get(d.machine).map_or("", String::as_str),
                            &shared.machine()
                        ),
                        if d.old { tr(" · out of date") } else { "" }
                    ),
                    true,
                )
            });
        }
        if let Some(pick) = act() {
            let (name, color) = entry(pick);
            let n = counts().0.get(pick.1).copied().unwrap_or(0);
            let rest = if pick.0 == Mode::Project {
                engine.with_value(|e| {
                    let own = e.dots.iter().filter(|d| d.seg == pick.1);
                    let week = own.clone().filter(|d| d.day < 7).count();
                    let newest = own.map(|d| d.written).fold(0.0, f64::max);
                    tf(
                        " · {week} this week · last written {when}",
                        &[("week", week.to_string()), ("when", fmt::ago(&iso(newest)))],
                    )
                })
            } else {
                tr(" in every project").to_string()
            };
            return (
                color,
                name,
                color,
                format!("{}{rest}", fmt::counted("{n} record|{n} records", n as u64)),
                false,
            );
        }
        if rewind.get() > 0 {
            let (_, visible, all) = counts();
            let then = now() / 1000.0 - f64::from(rewind.get()) * 86_400.0;
            return (
                TEXT,
                tf("As of {date}", &[("date", fmt::date(&iso(then)))]),
                TEXT,
                fmt::counted(
                    "{n} record was written since then|{n} records were written since then",
                    (all - visible) as u64,
                ),
                false,
            );
        }
        let (color, text) = match status {
            Some(s) => {
                let waiting = match s.capture.waiting {
                    0 => tr("nothing waiting").to_string(),
                    n => fmt::counted("{n} event waiting|{n} events waiting", n as u64),
                };
                if s.models.is_empty() {
                    (
                        "#FF8A3D",
                        tf(
                            "Capturing, not compressing · {waiting}",
                            &[("waiting", waiting)],
                        ),
                    )
                } else {
                    let color = if !s.problems.is_empty() {
                        "#FF6B6B"
                    } else if s.locked() > 0 {
                        // A model that cannot get in, as the header says.
                        "#FF8A3D"
                    } else {
                        "#3DDC6E"
                    };
                    let written = match s.compression.last_24h.records {
                        0 => tr("Nothing written in the last day").to_string(),
                        n => tf("{n} written in the last day", &[("n", fmt::count(n))]),
                    };
                    (color, format!("{written} · {waiting}"))
                }
            }
            None => (GREY, String::new()),
        };
        let left_out = engine.with_value(|e| e.left_out);
        let text = if left_out > 0 {
            format!(
                "{text} · {}",
                fmt::counted(
                    "the {n} oldest record has no room here|the {n} oldest records have no room here",
                    left_out as u64,
                )
            )
        } else {
            text
        };
        (color, String::new(), TEXT, text, false)
    };

    let on_move = move |ev: leptos::ev::MouseEvent| {
        let Some(cv) = canvas.get_untracked() else {
            return;
        };
        let r = cv.get_bounding_client_rect();
        let mx = (f64::from(ev.client_x()) - r.left()) * W / r.width();
        let my = (f64::from(ev.client_y()) - r.top()) * H / r.height();
        let (found_dot, found_seg) = engine
            .try_update_value(|e| {
                (e.mx, e.my) = (mx, my);
                if !(my > 44.0 && my < 154.0) || scanning.get_untracked() || e.dots.is_empty() {
                    return (None, None);
                }
                let seg = e.segs.iter().position(|&(x, w)| mx >= x && mx < x + w);
                // Outside the project coloring a dot is the only thing to
                // point at, so the nearest one counts across the whole gap.
                let mut best = if mode.get_untracked() == Mode::Project {
                    30.0
                } else {
                    e.pitch * e.pitch
                };
                let mut nearest = None;
                for (n, d) in e.dots.iter().enumerate() {
                    if d.k < 0.9 {
                        continue;
                    }
                    let q = (d.x - mx) * (d.x - mx) + (d.y - my) * (d.y - my);
                    if q < best {
                        best = q;
                        nearest = Some(n);
                    }
                }
                (nearest, seg)
            })
            .unwrap_or((None, None));
        // What the pointer selects follows what the dots are colored by:
        // a project's segment, or the kind or machine of the dot under it.
        let over = match mode.get_untracked() {
            Mode::Project => found_seg.map(|seg| (Mode::Project, seg)),
            by => found_dot.and_then(|n| {
                engine.with_value(|e| {
                    e.dots
                        .get(n)
                        .map(|d| (by, if by == Mode::Kind { d.kind } else { d.machine }))
                })
            }),
        };
        if dot.get_untracked() != found_dot {
            dot.set(found_dot);
        }
        if hover.get_untracked() != over {
            hover.set(over);
        }
    };
    let on_leave = move |_| {
        engine.update_value(|e| (e.mx, e.my) = (-999.0, -999.0));
        dot.set(None);
        hover.set(None);
    };
    let toggle =
        move |pick: Pick| focus.update(|f| *f = if *f == Some(pick) { None } else { Some(pick) });
    let on_click = move |_| {
        if let Some(pick) = hover.get_untracked() {
            toggle(pick);
        }
    };
    let set_mode = move |next: Mode| {
        let from = mode.get_untracked();
        if from == next {
            return;
        }
        if !reduce {
            engine.update_value(|e| {
                e.sweep = Some(Sweep {
                    t0: now(),
                    dur: RECOLOR_MS,
                    hide: false,
                    from,
                })
            });
        }
        mode.set(next);
        hover.set(None);
        focus.set(None);
    };
    let open_focus = move |_| {
        if let Some((Mode::Project, i)) = focus.get_untracked() {
            let key = engine.with_value(|e| e.projects.get(i).cloned());
            if let Some(key) = key.filter(|k| k != "@user") {
                shared.query.set(String::new());
                shared.project.set(Some(key));
                shared.go(Screen::Records);
            } else {
                shared.go(Screen::User);
            }
        }
    };

    view! {
        <section class="card" aria-label=tr("Memory map") style="padding: 20px 20px 0; display: flex; flex-direction: column">
            <div style="display: flex; align-items: flex-start; gap: 24px">
                <div style="flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 6px">
                    <div style="display: flex; align-items: baseline; gap: 8px">
                        <span style="font-size: 28px; line-height: 32px; font-weight: 600; letter-spacing: -0.02em; font-variant-numeric: tabular-nums">
                            {move || fmt::count(if scanning.get() { count.get() } else { counts().1 } as u64)}
                        </span>
                        <span class="t2">
                            {move || {
                                if !has_data() {
                                    return tr("records so far").to_string();
                                }
                                let projects = engine.with_value(|e| e.projects.iter().filter(|p| *p != "@user").count());
                                tn("records in {n} project|records in {n} projects", projects as u64)
                            }}
                        </span>
                    </div>
                    <div style="display: flex; align-items: center; gap: 8px; height: 20px; white-space: nowrap; overflow: hidden">
                        <span style=move || format!("width: 8px; height: 8px; border-radius: 2px; flex: none; background: {}", sub().0)></span>
                        <span style=move || {
                            let (_, _, color, _, mono) = sub();
                            format!(
                                "font-weight: 500; color: {color}{}",
                                if mono { "; font-family: 'Geist Mono', ui-monospace, monospace; font-size: 12px" } else { "" },
                            )
                        }>{move || sub().1}</span>
                        <span style=move || {
                            if sub().4 {
                                "overflow: hidden; text-overflow: ellipsis; font-family: 'Geist Mono', ui-monospace, monospace; font-size: 12px; color: #85868C"
                            } else {
                                "overflow: hidden; text-overflow: ellipsis; color: #9A9BA1"
                            }
                        }>{move || sub().3}</span>
                        <Show when=move || matches!(focus.get(), Some((Mode::Project, _))) && !scanning.get() && dot.get().is_none()>
                            <button
                                type="button"
                                on:click=open_focus
                                style=move || format!(
                                    "flex: none; margin-left: 4px; color: {}",
                                    focus.get().map_or(shared.accent(), |(_, i)| project_color(i)),
                                )
                            >{tr("Open records →")}</button>
                        </Show>
                    </div>
                </div>
                <button type="button" class="row t2" on:click=move |_| load() style="display: flex; align-items: center; gap: 8px; height: 30px; padding: 0 10px; border-radius: 8px">
                    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M21 12a9 9 0 1 1-2.6-6.4L21 8M21 3v5h-5"></path></svg>
                    {tr("Rescan")}
                </button>
            </div>
            {move || failed.get().map(|failure| view! { <span class="t2" role="alert" style="padding-top: 8px">{failure.sentence()}</span> })}
            <canvas
                node_ref=canvas
                on:mousemove=on_move
                on:mouseleave=on_leave
                on:click=on_click
                role="img"
                aria-label=tr("Every record drawn as a dot, grouped by project")
                style="display: block; width: 780px; max-width: 100%; aspect-ratio: 780 / 160; cursor: crosshair"
            ></canvas>
            <Show when=has_data>
                <div style="display: flex; flex-wrap: wrap; align-items: center; gap: 12px 16px; margin-top: 12px">
                    <div role="group" aria-label=tr("Color the dots by") style="display: flex; gap: 2px; padding: 2px; border-radius: 8px; background: #0E0F11">
                        {MODES
                            .iter()
                            .map(|&(m, label)| view! {
                                <button
                                    type="button"
                                    on:click=move |_| set_mode(m)
                                    aria-pressed=move || (mode.get() == m).to_string()
                                    style=move || format!(
                                        "height: 26px; padding: 0 12px; border-radius: 6px; transition: background .2s, color .2s; {}",
                                        if mode.get() == m { "background: #26272C; color: #F2F2F3; font-weight: 500" } else { "color: #9A9BA1" },
                                    )
                                >{tr(label)}</button>
                            })
                            .collect_view()}
                    </div>
                    <label class="t2" style="margin-left: auto; display: flex; align-items: center; gap: 10px">
                        {tr("Rewind")}
                        <input
                            type="range"
                            min="0"
                            max="30"
                            step="1"
                            prop:value=move || rewind.get().to_string()
                            on:input=move |ev| rewind.set(event_target_value(&ev).parse().unwrap_or(0))
                            aria-label=tr("Show memory as it was up to 30 days ago")
                            style="width: 220px; direction: rtl"
                        />
                        <span class="mono" style="width: 48px; text-align: right; font-size: 12px; color: #F2F2F3">
                            {move || match rewind.get() {
                                0 => tr("Today").to_string(),
                                days => fmt::date(&iso(now() / 1000.0 - f64::from(days) * 86_400.0)),
                            }}
                        </span>
                    </label>
                </div>
                <div style="display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 2px 16px; margin: 12px -10px 12px">
                    {move || {
                        let m = mode.get();
                        loaded.track();
                        // A kind no record has is not listed; the others stay
                        // when a filter empties them.
                        let present: Vec<usize> = engine.with_value(|e| {
                            let len = match m {
                                Mode::Project => e.projects.len(),
                                Mode::Kind => e.kinds.len(),
                                Mode::Machine => e.machines.len(),
                            };
                            (0..len)
                                .filter(|&i| m != Mode::Kind || e.dots.iter().any(|d| d.kind == i))
                                .collect()
                        });
                        present
                            .into_iter()
                            .map(|i| {
                                let pick = (m, i);
                                let (name, color) = entry(pick);
                                let on = move || act() == Some(pick);
                                view! {
                                    <button
                                        type="button"
                                        on:mouseenter=move |_| hover.set(Some(pick))
                                        on:mouseleave=move |_| hover.set(None)
                                        on:click=move |_| toggle(pick)
                                        aria-pressed=move || (focus.get() == Some(pick)).to_string()
                                        style=move || format!(
                                            "display: flex; align-items: center; gap: 10px; height: 28px; padding: 0 10px; border-radius: 8px; transition: background .2s cubic-bezier(.2,.7,.2,1); background: {}",
                                            if on() { "#232428" } else { "transparent" },
                                        )
                                    >
                                        <span style=move || format!(
                                            "width: 8px; height: 8px; border-radius: 2px; flex: none; transition: opacity .2s; background: {color}; opacity: {}",
                                            if act().is_some() && !on() { "0.35" } else { "1" },
                                        )></span>
                                        <span style=move || format!(
                                            "flex: 1; text-align: left; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; transition: color .2s; color: {}",
                                            if on() { "#F2F2F3" } else if act().is_some() { "#85868C" } else { "#C9CACE" },
                                        )>{name}</span>
                                        <span style=move || format!(
                                            "font-variant-numeric: tabular-nums; transition: color .2s; color: {}",
                                            if on() { "#F2F2F3" } else { "#85868C" },
                                        )>{move || fmt::count(counts().0.get(i).copied().unwrap_or(0) as u64)}</span>
                                    </button>
                                }
                            })
                            .collect_view()
                    }}
                </div>
                <Show when=move || out_of_date() != 0>
                    <div style="display: flex; align-items: center; gap: 12px; margin: 0 -20px; padding: 14px 20px; border-top: 1px solid #232428">
                        <span aria-hidden="true" style="width: 7px; height: 7px; border: 1px solid #9A9BA1; flex: none"></span>
                        <span style="flex: 1">
                            {move || {
                                let n = out_of_date() as u64;
                                if hide_old.get() {
                                    fmt::counted("{n} out-of-date record is hidden from this view. Nothing was deleted|{n} out-of-date records are hidden from this view. Nothing was deleted", n)
                                } else {
                                    fmt::counted("{n} record is out of date. It shows as a hollow dot and is kept for history|{n} records are out of date. They show as hollow dots and are kept for history", n)
                                }
                            }}
                        </span>
                        <button type="button" class="btn" on:click=move |_| hide_old.update(|h| *h = !*h)>
                            {move || if hide_old.get() { tr("Show them") } else { tr("Hide from view") }}
                        </button>
                    </div>
                </Show>
            </Show>
        </section>
    }
}
