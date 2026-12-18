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
/// The grid: one dot every 7 px, a field 14 to 22 rows high.
const PITCH: f64 = 7.0;
const ROWS_MIN: usize = 14;
const ROWS_MAX: usize = 22;
const X0: f64 = 8.0;
/// The width the dots may take.
const ROOM: f64 = W - 16.0;
/// The gaps before the grey block of the other projects and the archive.
const GAP_TAIL: f64 = 10.0;
const GAP_ARCH: f64 = 12.0;
/// How many records one dot may stand for, the smallest that fits first.
const PER_DOT: [usize; 9] = [1, 2, 3, 4, 5, 10, 20, 50, 100];
/// Projects with nothing new for longer than this go to the archive.
const ARCHIVE_DAYS: u32 = 30;
/// At most this many projects are pinned.
pub const MAX_PINS: usize = 4;
const SCAN_MS: f64 = 1900.0;
const RECOLOR_MS: f64 = 650.0;
const PROJECT_COLORS: [&str; 9] = [
    "#4C8DFF", "#3DDC6E", "#F2468E", "#9B6BFF", "#22C7D9", "#F5C518", "#A1A1AA", "#FF8A3D",
    "#FF4D5E",
];
const MACHINE_COLORS: [&str; 2] = ["#4C8DFF", "#FF8A3D"];
const WHITE: &str = "#FFFFFF";
/// The grey of the other projects, and of the archive.
const TAIL_GREY: &str = "#7A7C84";
const ARCH_GREY: &str = "#4A4C53";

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

/// Which projects get a color first.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Sort {
    Size,
    Recent,
}

/// One entry of a legend: the mode it belongs to and its place there.
type Pick = (Mode, usize);

struct Dot {
    x: f64,
    y: f64,
    seg: usize,
    kind: usize,
    machine: usize,
    /// Whole days since the newest record it stands for was written.
    day: u32,
    /// Unix seconds, of the first record it stands for.
    written: f64,
    /// Every record it stands for is out of date.
    old: bool,
    /// Its project has a color of its own; or is in the archive.
    top: bool,
    arch: bool,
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

/// One record, for the counts: they stay exact when a dot stands for many.
struct Rec {
    seg: usize,
    kind: usize,
    machine: usize,
    day: u32,
    written: f64,
    old: bool,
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
    recs: Vec<Rec>,
    /// `(x, width)` of each colored project's group.
    groups: Vec<(f64, f64)>,
    /// `(x, width)` of the grey block of the other projects, and of the archive.
    tail: Option<(f64, f64)>,
    arch: Option<(f64, f64)>,
    /// From the leftmost to the rightmost dot of each project.
    span: Vec<(f64, f64)>,
    /// Project keys in the order they are drawn: the colored ones, the other
    /// active ones, then the archive.
    projects: Vec<String>,
    /// How many are colored, and where the archive begins.
    top: usize,
    arch_at: usize,
    /// The palette place of each colored project.
    colors: Vec<usize>,
    /// Records per dot, rows, the field's height and the canvas's.
    per_dot: usize,
    fh: f64,
    h: f64,
    kinds: Vec<String>,
    machines: Vec<String>,
    /// Records left out because even the coarsest grid has no room for them.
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

fn machine_color(i: usize) -> &'static str {
    MACHINE_COLORS[i % MACHINE_COLORS.len()]
}

/// What one project holds, for the order of the map.
struct Stat {
    n: usize,
    /// Days since its newest record.
    days: u32,
}

impl Engine {
    /// Lays the records out as the design does. The pinned projects and the
    /// largest (or most recently written) active ones get a color and a
    /// group each; the other active projects share one grey block, and those
    /// with nothing new for 30 days the archive block after it. One dot
    /// stands for as few records as lets everything fit.
    fn new(map: api::Map, sort: Sort, pins: &[String], palette: &mut Vec<(String, usize)>) -> Engine {
        let today = now() / 1000.0;
        let day_of = |written: f64| ((today - written) / 86_400.0).max(0.0) as u32;
        let len = map.projects.len();
        let mut stats: Vec<Stat> = (0..len).map(|_| Stat { n: 0, days: u32::MAX }).collect();
        for d in &map.dots {
            if let Some(s) = stats.get_mut(d.0) {
                s.n += 1;
                s.days = s.days.min(day_of(d.3));
            }
        }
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
            .filter_map(|key| map.projects.iter().position(|p| p == key))
            .filter(|&i| stats[i].n > 0)
            .collect();
        let rest = (0..len).filter(|i| stats[*i].n > 0 && !pinned.contains(i));
        let (mut active, mut archived): (Vec<usize>, Vec<usize>) =
            rest.partition(|&i| stats[i].days <= ARCHIVE_DAYS);
        active.sort_by(by);
        archived.sort_by(by);
        let all = pinned.len() + active.len() + archived.len();
        let slots = if all <= 9 { 9 } else { 8 };
        let take = (slots as usize).saturating_sub(pinned.len()).min(active.len());
        let colored: Vec<usize> = pinned.iter().copied().chain(active[..take].iter().copied()).collect();
        let tail: Vec<usize> = active[take..].to_vec();
        let order: Vec<usize> = colored
            .iter()
            .chain(&tail)
            .chain(&archived)
            .copied()
            .collect();
        let (top, arch_at) = (colored.len(), colored.len() + tail.len());

        // A project keeps its color while it stays colored.
        let mut used = Vec::new();
        let mut colors = vec![usize::MAX; top];
        for (i, &p) in colored.iter().enumerate() {
            let key = &map.projects[p];
            if let Some(&(_, c)) = palette.iter().find(|(k, _)| k == key)
                && !used.contains(&c)
            {
                colors[i] = c;
                used.push(c);
            }
        }
        for (i, &p) in colored.iter().enumerate() {
            if colors[i] == usize::MAX {
                let c = (0..).find(|c| !used.contains(c)).unwrap_or(0);
                colors[i] = c;
                used.push(c);
                let key = map.projects[p].clone();
                palette.retain(|(k, _)| *k != key);
                palette.push((key, c));
            }
        }

        // The coarsest grid that is still fine enough: the fewest records
        // per dot, then the fewest rows.
        let fits = |k: usize, rows: usize| {
            let col = |n: usize| n.div_ceil(rows) as f64 * PITCH;
            let mut w: f64 = colored.iter().map(|&p| col(stats[p].n.div_ceil(k)) + 6.0).sum();
            let tail_n: usize = tail.iter().map(|&p| stats[p].n.div_ceil(k)).sum();
            let arch_n: usize = archived.iter().map(|&p| stats[p].n.div_ceil(k)).sum();
            if tail_n > 0 {
                w += GAP_TAIL - 6.0 + col(tail_n) + 6.0;
            }
            if arch_n > 0 {
                w += GAP_ARCH - 6.0 + col(arch_n);
            }
            w <= ROOM
        };
        let (per_dot, rows) = PER_DOT
            .iter()
            .find_map(|&k| (ROWS_MIN..=ROWS_MAX).find(|&r| fits(k, r)).map(|r| (k, r)))
            .unwrap_or((PER_DOT[PER_DOT.len() - 1], ROWS_MAX));

        // Each project's records, oldest first, by its place on the map.
        let mut seg_of = vec![usize::MAX; len];
        for (seg, &p) in order.iter().enumerate() {
            seg_of[p] = seg;
        }
        let mut own: Vec<Vec<usize>> = vec![Vec::new(); order.len()];
        for (n, d) in map.dots.iter().enumerate() {
            if let Some(&seg) = seg_of.get(d.0).filter(|s| **s != usize::MAX) {
                own[seg].push(n);
            }
        }
        let recs: Vec<Rec> = map
            .dots
            .iter()
            .filter_map(|d| {
                let seg = *seg_of.get(d.0).filter(|s| **s != usize::MAX)?;
                Some(Rec {
                    seg,
                    kind: d.1,
                    machine: d.2,
                    day: day_of(d.3),
                    written: d.3,
                    old: d.4 & 1 != 0,
                })
            })
            .collect();

        let mut dots = Vec::with_capacity(map.dots.len().div_ceil(per_dot));
        let mut groups = Vec::with_capacity(top);
        let mut span = Vec::with_capacity(order.len());
        let (mut tail_box, mut arch_box) = (None::<(f64, f64)>, None::<(f64, f64)>);
        let (mut x, mut bx, mut t) = (X0, X0, 0usize);
        let mut left_out = 0;
        for (seg, records) in own.iter().enumerate() {
            let is_top = seg < top;
            let is_arch = seg >= arch_at;
            if seg == top && !tail.is_empty() {
                x += GAP_TAIL - 6.0;
                bx = x;
                t = 0;
                tail_box = Some((bx, 0.0));
            }
            if seg == arch_at && !archived.is_empty() {
                if let Some(b) = tail_box.as_mut() {
                    b.1 = t.div_ceil(rows) as f64 * PITCH;
                    x = b.0 + b.1 + GAP_ARCH;
                } else {
                    x += GAP_ARCH - 6.0;
                }
                bx = x;
                t = 0;
                arch_box = Some((bx, 0.0));
            }
            let n = records.len();
            let nd = n.div_ceil(per_dot);
            let (mut x0, mut x1) = (f64::INFINITY, f64::NEG_INFINITY);
            for j in 0..nd {
                let chunk = &records[j * per_dot..((j + 1) * per_dot).min(n)];
                let first = &map.dots[chunk[0]];
                let newest = chunk.iter().map(|&r| map.dots[r].3).fold(0.0, f64::max);
                let pos = if is_top {
                    j
                } else {
                    t += 1;
                    t - 1
                };
                let (col, row) = (pos / rows, pos % rows);
                let dx = if is_top { x } else { bx } + col as f64 * PITCH + 3.5;
                if dx > W - 4.0 {
                    left_out += chunk.len();
                    continue;
                }
                let day = day_of(newest);
                let age = (j as f64 / nd.max(1) as f64).min(1.0);
                let mut rnd =
                    Rnd(u64::from_str_radix(&first.5, 16).unwrap_or(77) % 2_147_483_646 + 1);
                rnd.next();
                x0 = x0.min(dx - 3.5);
                x1 = x1.max(dx + 3.5);
                dots.push(Dot {
                    x: dx,
                    y: 9.0 + row as f64 * PITCH + 3.5,
                    seg,
                    kind: first.1,
                    machine: first.2,
                    day,
                    written: first.3,
                    old: chunk.iter().all(|&r| map.dots[r].4 & 1 != 0),
                    top: is_top,
                    arch: is_arch,
                    lit: !is_arch && (day < 7 || rnd.next() < 0.04 + 0.22 * age * age),
                    k: 1.0,
                    speed: 0.06 + rnd.next() * 0.14,
                    dx: rnd.next() * 44.0 - 12.0,
                    dy: -(18.0 + rnd.next() * 34.0),
                    id: first.5.clone(),
                });
            }
            span.push((x0, x1));
            if is_top {
                let w = nd.div_ceil(rows) as f64 * PITCH;
                groups.push((x, w));
                x += w + 6.0;
            }
        }
        let last = t.div_ceil(rows) as f64 * PITCH;
        if let Some(b) = arch_box.as_mut() {
            b.1 = last;
        } else if let Some(b) = tail_box.as_mut().filter(|b| b.1 == 0.0) {
            b.1 = last;
        }
        let fh = rows as f64 * PITCH + 18.0;
        Engine {
            dots,
            recs,
            groups,
            tail: tail_box,
            arch: arch_box,
            span,
            projects: order.iter().map(|&p| map.projects[p].clone()).collect(),
            top,
            arch_at,
            colors,
            per_dot,
            fh,
            h: fh + 32.0,
            kinds: map.kinds,
            machines: map.machines,
            left_out,
            mx: -999.0,
            my: -999.0,
            ..Engine::default()
        }
    }

    /// The color of a project: its own when it has one, else the grey of
    /// the other projects or of the archive.
    fn project_color(&self, seg: usize) -> &'static str {
        if seg < self.top {
            PROJECT_COLORS[self.colors.get(seg).copied().unwrap_or(seg) % PROJECT_COLORS.len()]
        } else if seg >= self.arch_at {
            ARCH_GREY
        } else {
            TAIL_GREY
        }
    }

    fn color(&self, dot: &Dot, mode: Mode) -> &'static str {
        match mode {
            Mode::Project if dot.top => self.project_color(dot.seg),
            // Neighbouring grey projects alternate two greys, so where one
            // ends and the next begins still shows.
            Mode::Project if dot.arch => {
                if dot.seg % 2 == 1 { "#3E4046" } else { "#4C4E55" }
            }
            Mode::Project => {
                if dot.seg % 2 == 1 { "#55575E" } else { TAIL_GREY }
            }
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

    /// How many records each entry of a legend has, and how many there are
    /// with and without the rewind: `(per entry, visible, all)`.
    fn counts(&self, mode: Mode, rewind: u32, hide_old: bool) -> (Vec<usize>, usize, usize) {
        let len = match mode {
            Mode::Project => self.projects.len(),
            Mode::Kind => self.kinds.len(),
            Mode::Machine => self.machines.len(),
        };
        let mut per = vec![0usize; len];
        let (mut visible, mut all) = (0, 0);
        for r in &self.recs {
            if r.old && hide_old {
                continue;
            }
            all += 1;
            if r.day < rewind {
                continue;
            }
            visible += 1;
            let at = match mode {
                Mode::Project => r.seg,
                Mode::Kind => r.kind,
                Mode::Machine => r.machine,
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

/// `text` cut with an ellipsis to fit `width`, or nothing when too little
/// of it would be left.
fn fit(c: &CanvasRenderingContext2d, text: &str, width: f64) -> String {
    let w = |t: &str| c.measure_text(t).map_or(0.0, |m| m.width());
    if w(text) <= width {
        return text.to_string();
    }
    let mut chars: Vec<char> = text.chars().collect();
    while chars.len() > 1 && w(&format!("{}…", chars.iter().collect::<String>())) > width {
        chars.pop();
    }
    if chars.len() > 2 {
        format!("{}…", chars.iter().collect::<String>())
    } else {
        String::new()
    }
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
    let (fh, h) = (e.fh.max(116.0), e.h.max(148.0));
    let _ = c.set_transform(dpr, 0.0, 0.0, dpr, 0.0, 0.0);
    c.clear_rect(0.0, 0.0, W, h);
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
    let by_project = stamp.mode == Mode::Project;

    shape(c, 0.5, 0.5, W - 1.0, fh, 10.0, 10.0);
    c.set_fill_style_str("#121316");
    c.fill();
    c.set_stroke_style_str("#232428");
    c.set_line_width(1.0);
    c.stroke();
    if empty {
        return false;
    }
    // The project pointed at: its index among the projects, if any.
    let act_p = match act {
        Some((Mode::Project, i)) => Some(i),
        _ => None,
    };
    if let Some(i) = act_p.filter(|&i| i < e.top && !hiding)
        && let Some(&(gx, gw)) = e.groups.get(i)
    {
        c.set_global_alpha(0.1);
        c.set_fill_style_str(if by_project { e.project_color(i) } else { WHITE });
        shape(c, gx - 3.0, 5.0, gw + 6.0, fh - 10.0, 6.0, 6.0);
        c.fill();
        c.set_global_alpha(1.0);
    }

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
        let (x0, y0, old, lit, dx, dy, seg, arch) = (d.x, d.y, d.old, d.lit, d.dx, d.dy, d.seg, d.arch);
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
        let (mut x, mut y, mut s) = (x0, y0, 4.0);
        // Dots near the pointer swell, brighten and lean away from it.
        let (ox, oy) = (x - mx, y - my);
        let q2 = ox * ox + oy * oy;
        if q2 < 2500.0 {
            let dist = q2.sqrt().max(1.0);
            let f = 1.0 - dist / 50.0;
            s += f * f * 4.0;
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
        // A grey project pointed at shows in white; the archive stays quiet.
        if by_project && act_p.is_some_and(|i| i >= e.top && i == seg) {
            color = WHITE;
        } else if by_project && arch {
            a *= 0.7;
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
            s = 9.0;
        }
        c.set_global_alpha(a);
        if old && k > 0.98 {
            c.set_stroke_style_str(color);
            c.set_line_width(1.0);
            c.stroke_rect(x - s / 2.0 + 0.5, y - s / 2.0 + 0.5, s - 1.0, s - 1.0);
        } else {
            c.set_fill_style_str(color);
            c.fill_rect(x - s / 2.0, y - s / 2.0, s, s);
        }
    }
    c.set_global_alpha(1.0);

    // The ruler under the field: a colored tick and a name per colored
    // project, one quiet tick for the others and one for the archive.
    c.save();
    if hiding {
        c.begin_path();
        c.rect(0.0, 0.0, beam.min(W), h);
        c.clip();
    }
    const FG: &str = "#F2F2F3";
    const T2: &str = "#9A9BA1";
    const T3: &str = "#85868C";
    c.set_font("500 11px 'Geist Mono', ui-monospace, monospace");
    c.set_text_baseline("alphabetic");
    let width = |t: &str| c.measure_text(t).map_or(0.0, |m| m.width());
    for (i, &(gx, gw)) in e.groups.iter().enumerate() {
        let on = act_p == Some(i);
        c.set_global_alpha(if act_p.is_some() && !on { 0.3 } else { 1.0 });
        c.set_fill_style_str(if by_project { e.project_color(i) } else { T3 });
        c.fill_rect(gx, fh + 8.0, gw, 2.0);
        let name = fmt::project(e.projects.get(i).map_or("", String::as_str));
        let nw = width(&name);
        if on {
            c.set_fill_style_str(FG);
            let _ = c.fill_text(&name, gx.min(W - 8.0 - nw), fh + 26.0);
        } else if act_p.is_none() && nw <= gw - 2.0 {
            c.set_fill_style_str(T2);
            let _ = c.fill_text(&name, gx, fh + 26.0);
        }
    }
    let block = |b: Option<(f64, f64)>, from: usize, to: usize, label: String, alpha: f64, room: f64| {
        let Some((bx, bw)) = b else {
            return;
        };
        let inside = act_p.filter(|&i| i >= from && i < to);
        c.set_global_alpha(if act_p.is_some() && inside.is_none() { 0.3 } else { alpha });
        c.set_fill_style_str(T3);
        c.fill_rect(bx, fh + 8.0, bw, 2.0);
        if let Some(i) = inside {
            let (s0, s1) = e.span.get(i).copied().unwrap_or((bx, bx));
            let name = fmt::project(e.projects.get(i).map_or("", String::as_str));
            let nw = width(&name);
            c.set_global_alpha(1.0);
            c.set_fill_style_str(FG);
            if s1 > s0 {
                c.fill_rect(s0, fh + 7.0, (s1 - s0).max(4.0), 3.0);
            }
            let _ = c.fill_text(&name, s0.min(W - 8.0 - nw).max(8.0), fh + 26.0);
        } else if act_p.is_none() {
            // Near the right edge the name moves left to stay whole.
            let start = bx.min(W - 8.0 - width(&label)).max(0.0);
            let label = fit(c, &label, room.min(W - 8.0 - start).max(0.0));
            c.set_global_alpha(alpha);
            c.set_fill_style_str(T3);
            if !label.is_empty() {
                let _ = c.fill_text(&label, start, fh + 26.0);
            }
        }
    };
    let (top, arch_at, all) = (e.top, e.arch_at, e.projects.len());
    let arch_label = tf("Archive, {n}", &[("n", (all - arch_at).to_string())]);
    // The archive's name takes the room it needs at the right; the other
    // projects' name gets what is left before it.
    let arch_from = e.arch.map_or(W, |(bx, _)| bx.min(W - 8.0 - width(&arch_label)));
    let tail_room = e.tail.map_or(0.0, |(bx, _)| arch_from - bx - 12.0);
    block(
        e.tail,
        top,
        arch_at,
        tn("{n} more project|{n} more projects", (arch_at - top) as u64),
        1.0,
        tail_room,
    );
    block(
        e.arch,
        arch_at,
        all,
        arch_label,
        0.7,
        W,
    );
    c.restore();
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
    // The order of the projects and the pinned ones, kept for this space.
    let space = shared
        .status
        .with_untracked(|s| s.as_ref().and_then(|s| s.as_ref().ok()).map(|s| s.space.clone()))
        .unwrap_or_default();
    let sort = RwSignal::new(if saved(&format!("quipu.map.sort.{space}")).as_deref() == Some("recent") {
        Sort::Recent
    } else {
        Sort::Size
    });
    let pins = RwSignal::new(
        saved(&format!("quipu.map.pins.{space}"))
            .map(|v| v.split('\n').filter(|p| !p.is_empty()).map(str::to_string).collect::<Vec<_>>())
            .unwrap_or_default(),
    );
    let raw = StoredValue::new_local(None::<api::Map>);
    let palette = StoredValue::new_local(Vec::<(String, usize)>::new());
    // Which list under the legend is open: the other projects or the archive.
    let list_open = RwSignal::new(None::<bool>);
    let list_q = RwSignal::new(String::new());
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
                    raw.set_value(Some(map.clone()));
                    let fresh = palette.try_update_value(|p| {
                        Engine::new(map, sort.get_untracked(), &pins.get_untracked(), p)
                    });
                    engine.set_value(fresh.unwrap_or_default());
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
            let h = engine.with_value(|e| e.h.max(148.0));
            if f64::from(cv.width()) != (W * dpr).round()
                || f64::from(cv.height()) != (h * dpr).round()
            {
                cv.set_width((W * dpr).round() as u32);
                let h = engine.with_value(|e| e.h.max(148.0));
                cv.set_height((h * dpr).round() as u32);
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
                e.project_color(pick.1),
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
        engine.with_value(|e| e.recs.iter().filter(|r| r.old).count())
    };
    let space_v = StoredValue::new(space.clone());
    // The map laid out again for a new order or new pins, without a scan;
    // the project in focus stays in focus.
    let rebuild = move || {
        let Some(map) = raw.get_value() else {
            return;
        };
        let key = focus.get_untracked().and_then(|(m, i)| {
            (m == Mode::Project)
                .then(|| engine.with_value(|e| e.projects.get(i).cloned()))
                .flatten()
        });
        let fresh = palette
            .try_update_value(|p| Engine::new(map, sort.get_untracked(), &pins.get_untracked(), p))
            .unwrap_or_default();
        engine.update_value(|e| {
            let (sweep, mx, my) = (e.sweep.take(), e.mx, e.my);
            *e = fresh;
            (e.sweep, e.mx, e.my) = (sweep, mx, my);
        });
        hover.set(None);
        dot.set(None);
        if let Some(key) = key {
            let at = engine.with_value(|e| e.projects.iter().position(|p| *p == key));
            focus.set(at.map(|i| (Mode::Project, i)));
        }
        loaded.update(|n| *n += 1);
    };
    let pin = move |key: String| {
        let mut now_pinned = pins.get_untracked();
        if let Some(at) = now_pinned.iter().position(|p| *p == key) {
            now_pinned.remove(at);
        } else if now_pinned.len() < MAX_PINS {
            now_pinned.push(key);
        } else {
            return;
        }
        store(&format!("quipu.map.pins.{}", space_v.get_value()), &now_pinned.join("\n"));
        pins.set(now_pinned);
        rebuild();
    };
    let set_sort = move |next: Sort| {
        if sort.get_untracked() == next {
            return;
        }
        store(
            &format!("quipu.map.sort.{}", space_v.get_value()),
            if next == Sort::Recent { "recent" } else { "size" },
        );
        sort.set(next);
        rebuild();
    };
    let open_project = move |seg: usize| {
        let key = engine.with_value(|e| e.projects.get(seg).cloned());
        if let Some(key) = key.filter(|k| k != "@user") {
            shared.query.set(String::new());
            shared.project.set(Some(key));
            shared.go(Screen::Records);
        } else {
            shared.go(Screen::User);
        }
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
        let h = engine.with_value(|e| e.h.max(148.0));
        let my = (f64::from(ev.client_y()) - r.top()) * h / r.height();
        let (found_dot, found_seg) = engine
            .try_update_value(|e| {
                (e.mx, e.my) = (mx, my);
                if !(my > 0.0 && my < e.h) || scanning.get_untracked() || e.dots.is_empty() {
                    return (None, None);
                }
                let group = e
                    .groups
                    .iter()
                    .position(|&(x, w)| mx >= x - 3.0 && mx < x + w + 3.0);
                // Outside the project coloring a dot is the only thing to
                // point at, so the nearest one counts across the whole gap.
                let mut best = if mode.get_untracked() == Mode::Project {
                    30.0
                } else {
                    PITCH * PITCH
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
                let seg = nearest.map(|n| e.dots[n].seg).or(group);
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
            open_project(i);
        }
    };
    // The list behind "N more projects" or "Archive": a search, and each
    // project with when it was last written, its records, a pin and a way
    // to its records.
    let project_list = move |range: std::ops::Range<usize>, is_arch: bool| {
        let rows = move || {
            loaded.track();
            let q = list_q.get().trim().to_lowercase();
            let per = counts().0;
            engine.with_value(|e| {
                range
                    .clone()
                    .filter_map(|i| {
                        let name = fmt::project(e.projects.get(i).map_or("", String::as_str));
                        if !q.is_empty() && !name.to_lowercase().contains(&q) {
                            return None;
                        }
                        let last = e
                            .recs
                            .iter()
                            .filter(|r| r.seg == i)
                            .map(|r| r.written)
                            .fold(0.0, f64::max);
                        Some((i, name, e.projects[i].clone(), fmt::ago(&iso(last)), per.get(i).copied().unwrap_or(0)))
                    })
                    .collect::<Vec<_>>()
            })
        };
        view! {
            <div style="display: flex; flex-direction: column; gap: 8px; margin: 4px 0 0; padding: 12px; border-radius: 10px; background: #0E0F11">
                <div style="display: flex; flex-wrap: wrap; align-items: center; gap: 12px">
                    <span style="flex: 1; min-width: 200px; display: flex; align-items: center; gap: 8px; height: 32px; padding: 0 10px; border-radius: 8px; border: 1px solid #303136; background: #17181B">
                        <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true" style="color: #85868C; flex: none"><circle cx="11" cy="11" r="7"></circle><path d="m20 20-3.5-3.5"></path></svg>
                        <input
                            prop:value=move || list_q.get()
                            on:input=move |ev| list_q.set(event_target_value(&ev))
                            placeholder=tr("Find a project")
                            aria-label=tr("Find a project")
                            spellcheck="false"
                            style="flex: 1; min-width: 0; background: none; border: 0; outline: 0; color: #F2F2F3; font: inherit"
                        />
                    </span>
                    <span class="t3" style="font-size: 12px">
                        {if is_arch { tr("Pinning one brings it back into colour") } else { tr("Pin one to give it a colour on the map") }}
                    </span>
                </div>
                {move || {
                    let rows = rows();
                    if rows.is_empty() {
                        return view! { <span class="t2" style="padding: 4px 0">{tr("No project matches")}</span> }.into_any();
                    }
                    view! {
                        <div style="display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 0 12px; max-height: 256px; overflow: auto">
                            {rows
                                .into_iter()
                                .map(|(i, name, key, last, n)| {
                                    let pick = (Mode::Project, i);
                                    let on = move || act() == Some(pick);
                                    let pin_label = tf("Pin {name} to give it a colour", &[("name", name.clone())]);
                                    let open_label = tf("Open {name}", &[("name", name.clone())]);
                                    view! {
                                        <div class="lg" style="position: relative; min-width: 0">
                                            <button
                                                type="button"
                                                on:mouseenter=move |_| hover.set(Some(pick))
                                                on:mouseleave=move |_| hover.set(None)
                                                on:click=move |_| toggle(pick)
                                                style=move || format!(
                                                    "display: grid; grid-template-columns: minmax(0, 1fr) auto 40px; gap: 12px; align-items: center; width: 100%; height: 32px; padding: 0 76px 0 10px; border-radius: 6px; transition: background .15s; background: {}",
                                                    if on() { "#232428" } else { "transparent" },
                                                )
                                            >
                                                <span style=move || format!(
                                                    "overflow: hidden; text-overflow: ellipsis; white-space: nowrap; text-align: left; color: {}",
                                                    if on() { "#F2F2F3" } else { "#C9CACE" },
                                                )>{name}</span>
                                                <span class="t3" style="font-size: 12px; white-space: nowrap">{last}</span>
                                                <span class="t3" style="font-size: 12px; text-align: right; font-variant-numeric: tabular-nums">{fmt::count(n as u64)}</span>
                                            </button>
                                            <span style="position: absolute; right: 4px; top: 2px; display: flex; gap: 2px">
                                                <button
                                                    type="button"
                                                    class="pin"
                                                    on:click=move |_| pin(key.clone())
                                                    disabled=move || { pins.with(Vec::len) >= MAX_PINS }
                                                    aria-label=pin_label.clone()
                                                    title=pin_label
                                                >{pin_icon()}</button>
                                                <button
                                                    type="button"
                                                    class="pin go"
                                                    on:click=move |_| open_project(i)
                                                    aria-label=open_label.clone()
                                                    title=open_label
                                                >
                                                    <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M7 17 17 7M8 7h9v9"></path></svg>
                                                </button>
                                            </span>
                                        </div>
                                    }
                                })
                                .collect_view()}
                        </div>
                    }
                    .into_any()
                }}
            </div>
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
                                    focus.get().map_or(shared.accent(), |(_, i)| engine.with_value(|e| e.project_color(i))),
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
                style=move || {
                    loaded.track();
                    format!(
                        "display: block; width: 780px; max-width: 100%; cursor: crosshair; margin-top: 4px; aspect-ratio: 780 / {}",
                        engine.with_value(|e| e.h.max(148.0))
                    )
                }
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
                    <span class="t3" style="font-size: 12px; white-space: nowrap">
                        {move || {
                            loaded.track();
                            match engine.with_value(|e| e.per_dot) {
                                0 | 1 => tr("One dot is one record").to_string(),
                                k => tf("One dot is {n} records", &[("n", k.to_string())]),
                            }
                        }}
                    </span>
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
                {move || (mode.get() == Mode::Project).then(|| {
                    let head = move || {
                        let n = pins.with(Vec::len);
                        let recent = sort.get() == Sort::Recent;
                        match (n, recent) {
                            (0, false) => tr("Colour goes to the largest projects. Pin one to keep its colour").to_string(),
                            (0, true) => tr("Colour goes to the most recently written projects. Pin one to keep its colour").to_string(),
                            (n, false) => tf("{n} pinned, then the largest projects", &[("n", n.to_string())]),
                            (n, true) => tf("{n} pinned, then the most recently written projects", &[("n", n.to_string())]),
                        }
                    };
                    view! {
                        <div style="display: flex; flex-wrap: wrap; align-items: center; gap: 12px; margin-top: 20px">
                            <span class="t3" style="font-size: 12px">{head}</span>
                            <span style="margin-left: auto; display: flex; align-items: center; gap: 8px">
                                <span class="t3" style="font-size: 12px">{tr("Order by")}</span>
                                <span role="group" aria-label=tr("Order projects by") style="display: flex; gap: 2px; padding: 2px; border-radius: 8px; background: #0E0F11">
                                    {[(Sort::Size, "Size"), (Sort::Recent, "Last record")]
                                        .into_iter()
                                        .map(|(v, label)| view! {
                                            <button
                                                type="button"
                                                on:click=move |_| set_sort(v)
                                                aria-pressed=move || (sort.get() == v).to_string()
                                                style=move || format!(
                                                    "height: 24px; padding: 0 10px; border-radius: 6px; font-size: 12px; transition: background .15s, color .15s; {}",
                                                    if sort.get() == v { "background: #26272C; color: #F2F2F3; font-weight: 500" } else { "color: #9A9BA1" },
                                                )
                                            >{tr(label)}</button>
                                        })
                                        .collect_view()}
                                </span>
                            </span>
                        </div>
                    }
                })}
                <div style="display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 4px 8px; margin: 8px -10px 0">
                    {move || {
                        let m = mode.get();
                        loaded.track();
                        // By project only the colored ones; the rest are in
                        // the rows below. A kind no record has is not listed.
                        let present: Vec<usize> = engine.with_value(|e| match m {
                            Mode::Project => (0..e.top).collect(),
                            Mode::Kind => (0..e.kinds.len())
                                .filter(|&i| e.recs.iter().any(|r| r.kind == i))
                                .collect(),
                            Mode::Machine => (0..e.machines.len()).collect(),
                        });
                        let most = move || {
                            let per = counts().0;
                            present_max(&per)
                        };
                        present
                            .into_iter()
                            .map(|i| {
                                let pick = (m, i);
                                let (name, color) = entry(pick);
                                let key = engine.with_value(|e| e.projects.get(i).cloned()).unwrap_or_default();
                                let on = move || act() == Some(pick);
                                let n = move || counts().0.get(i).copied().unwrap_or(0);
                                let pinned = {
                                    let key = key.clone();
                                    move || pins.with(|p| p.contains(&key))
                                };
                                let pin_label = {
                                    let (pinned, name) = (pinned.clone(), name.clone());
                                    move || if pinned() { tf("Unpin {name}", &[("name", name.clone())]) } else { tf("Pin {name}", &[("name", name.clone())]) }
                                };
                                let pin_button = (m == Mode::Project).then(|| {
                                    let (pinned, pinned2, key) = (pinned.clone(), pinned.clone(), key.clone());
                                    view! {
                                        <button
                                            type="button"
                                            class=move || if pinned() { "pin on" } else { "pin" }
                                            on:click=move |_| pin(key.clone())
                                            disabled=move || { !pinned2() && pins.with(Vec::len) >= MAX_PINS }
                                            aria-label=pin_label.clone()
                                            title=pin_label
                                            style="position: absolute; right: 48px; top: 6px"
                                        >{pin_icon()}</button>
                                    }
                                });
                                view! {
                                    <div class="lg" style="position: relative; min-width: 0">
                                        <button
                                            type="button"
                                            on:mouseenter=move |_| hover.set(Some(pick))
                                            on:mouseleave=move |_| hover.set(None)
                                            on:click=move |_| toggle(pick)
                                            aria-pressed=move || (focus.get() == Some(pick)).to_string()
                                            style=move || format!(
                                                "width: 100%; display: flex; flex-direction: column; gap: 8px; justify-content: center; height: 44px; padding: 0 10px; border-radius: 8px; transition: background .2s cubic-bezier(.2,.7,.2,1); background: {}",
                                                if on() { "#232428" } else { "transparent" },
                                            )
                                        >
                                            <span style="display: flex; align-items: center; gap: 10px; width: 100%; min-width: 0">
                                                <span style=move || format!(
                                                    "width: 8px; height: 8px; border-radius: 2px; flex: none; transition: opacity .2s; background: {color}; opacity: {}",
                                                    if act().is_some() && !on() { "0.35" } else { "1" },
                                                )></span>
                                                <span style=move || format!(
                                                    "flex: 1; text-align: left; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; min-width: 0; padding-right: 24px; transition: color .2s; color: {}",
                                                    if on() { "#F2F2F3" } else if act().is_some() { "#85868C" } else { "#C9CACE" },
                                                )>{name}</span>
                                                <span style=move || format!(
                                                    "font-variant-numeric: tabular-nums; transition: color .2s; color: {}",
                                                    if on() { "#F2F2F3" } else { "#85868C" },
                                                )>{move || fmt::count(n() as u64)}</span>
                                            </span>
                                            <span aria-hidden="true" style="display: block; height: 2px; margin-left: 20px; border-radius: 1px; background: rgba(255,255,255,.07)">
                                                <span style=move || format!(
                                                    "display: block; height: 100%; border-radius: 1px; transition: width .4s cubic-bezier(.2,.7,.2,1), opacity .2s; width: {:.1}%; background: {color}; opacity: {}",
                                                    (n() as f64 / most().max(1) as f64 * 100.0).max(2.0),
                                                    if act().is_some() && !on() { "0.3" } else { "0.85" },
                                                )></span>
                                            </span>
                                        </button>
                                        {pin_button}
                                    </div>
                                }
                            })
                            .collect_view()
                    }}
                </div>
                {move || {
                    loaded.track();
                    if mode.get() != Mode::Project {
                        return None;
                    }
                    let (top, arch_at, all) = engine.with_value(|e| (e.top, e.arch_at, e.projects.len()));
                    let mut rows = Vec::new();
                    if arch_at > top {
                        rows.push((
                            false,
                            tn("{n} more project|{n} more projects", (arch_at - top) as u64),
                            tr("Written to in the last 30 days").to_string(),
                            top..arch_at,
                        ));
                    }
                    if all > arch_at {
                        rows.push((
                            true,
                            tr("Archive").to_string(),
                            tn(
                                "{n} project with nothing new for over 30 days|{n} projects with nothing new for over 30 days",
                                (all - arch_at) as u64,
                            ),
                            arch_at..all,
                        ));
                    }
                    if rows.is_empty() {
                        return None;
                    }
                    Some(view! {
                        <div style="display: flex; flex-direction: column; gap: 2px; margin: 8px -10px 0">
                            {rows
                                .into_iter()
                                .map(|(is_arch, label, sub_text, range)| {
                                    let open = move || list_open.get() == Some(is_arch);
                                    let range2 = range.clone();
                                    let records = move || {
                                        let per = counts().0;
                                        per.get(range2.clone()).map_or(0, |s| s.iter().sum::<usize>())
                                    };
                                    view! {
                                        <button
                                            type="button"
                                            class="row"
                                            on:click=move |_| {
                                                list_q.set(String::new());
                                                list_open.set(if open() { None } else { Some(is_arch) });
                                            }
                                            aria-expanded=move || open().to_string()
                                            style=move || format!(
                                                "display: grid; grid-template-columns: 8px minmax(0, 1fr) auto 104px 48px; gap: 10px; align-items: center; height: 36px; padding: 0 10px; border-radius: 8px;{}",
                                                if open() { " background: #1C1D21" } else { "" },
                                            )
                                        >
                                            <span style=if is_arch {
                                                "width: 8px; height: 8px; border-radius: 2px; flex: none; box-sizing: border-box; border: 1px solid #5C5D63"
                                            } else {
                                                "width: 8px; height: 8px; border-radius: 2px; flex: none; background: #7A7C84"
                                            }></span>
                                            <span style="text-align: left; color: #C9CACE">{label}</span>
                                            <span class="t3" style="font-size: 12px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis">{sub_text}</span>
                                            <span class="t3" style="text-align: right; font-variant-numeric: tabular-nums">
                                                {move || fmt::counted("{n} record|{n} records", records() as u64)}
                                            </span>
                                            <span class="t2" style="text-align: right; font-size: 12px">
                                                {move || if open() { tr("Hide") } else { tr("Show") }}
                                            </span>
                                        </button>
                                        {move || open().then(|| project_list(range.clone(), is_arch))}
                                    }
                                })
                                .collect_view()}
                        </div>
                    })
                }}
                <div style="height: 12px"></div>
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

/// A value this page kept in the browser, by key.
fn saved(key: &str) -> Option<String> {
    window().local_storage().ok().flatten()?.get_item(key).ok().flatten()
}

fn store(key: &str, value: &str) {
    if let Some(storage) = window().local_storage().ok().flatten() {
        let _ = storage.set_item(key, value);
    }
}

/// The largest count of a legend, for the length of its bars.
fn present_max(per: &[usize]) -> usize {
    per.iter().copied().max().unwrap_or(0)
}

fn pin_icon() -> impl IntoView {
    view! {
        <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 17v5M9 10.8a2 2 0 0 1-1.1 1.8l-1.8.9A2 2 0 0 0 5 15.2v.8a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.8a2 2 0 0 0-1.1-1.8l-1.8-.9a2 2 0 0 1-1.1-1.8V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z"></path></svg>
    }
}
