use super::*;
mod chart;
pub(crate) mod intro;
mod reader;
mod sky;
use ratatui::{
    buffer::Buffer,
    style::{Color, Style},
    text::Line,
    widgets::{Block, Paragraph, Widget, Wrap},
};
use unicode_width::UnicodeWidthStr;
const BG: Color = Color::from_u32(0x1d1d1d);
const FG: Color = Color::from_u32(0xd4c7b7);
const DIM: Color = Color::from_u32(0xa49888);
pub(crate) const CY: Color = Color::from_u32(0x81cde9);
const C: [Color; 6] = [
    Color::from_u32(0xd89a25),
    Color::from_u32(0xffab55),
    Color::from_u32(0xa3bfde),
    Color::from_u32(0xdd6764),
    Color::from_u32(0xa4ba39),
    CY,
];
fn panel(b: &mut Buffer, r: Rect, s: &str, focus: bool) -> Rect {
    let c = if focus { CY } else { DIM };
    let w = Block::bordered()
        .border_type(ratatui::widgets::BorderType::Rounded)
        .border_style(c)
        .title(Line::styled(format!(" {s} "), if focus { CY } else { FG }));
    let body = w.inner(r);
    w.render(r, b);
    body
}
fn put(b: &mut Buffer, r: Rect, y: u16, s: impl AsRef<str>, c: Color) {
    if y < r.height {
        b.set_stringn(r.x, r.y + y, s, r.width as usize, c);
    }
}
fn row(b: &mut Buffer, r: Rect, y: u16, s: &str, c: Color, on: bool) {
    if y >= r.height {
        return;
    }
    if on {
        b.set_style(Rect::new(r.x, r.y + y, r.width, 1), Style::default().bg(CY));
    }
    put(b, r, y, s, if on { BG } else { c })
}
fn fit(s: &str, w: usize) -> String {
    let mut out = String::new();
    let mut len = 0;
    for c in s.chars() {
        let cw = unicode_width::UnicodeWidthChar::width(c).unwrap_or(0);
        if len + cw > w {
            break;
        }
        out.push(c);
        len += cw
    }
    out + " ".repeat(w - len).as_str()
}
fn axis(b: &mut Buffer, r: Rect, left: &str, right: &str, hi: &str, lo: &str) -> Rect {
    let pad = (hi.width().max(lo.width()) as u16 + 1)
        .max(5)
        .min(r.width / 2);
    let g = Rect::new(r.x + pad, r.y, r.width - pad, r.height - 2);
    put(b, r, 0, format!("{hi:>w$}", w = pad as usize - 1), DIM);
    put(
        b,
        r,
        g.height - 1,
        format!("{lo:>w$}", w = pad as usize - 1),
        DIM,
    );
    for j in 0..g.height {
        b[(g.x - 1, g.y + j)].set_char('│').set_fg(DIM);
    }
    put(
        b,
        r,
        g.height,
        format!(
            "{}└{}",
            " ".repeat((pad - 1) as usize),
            "─".repeat(g.width as usize)
        ),
        DIM,
    );
    let n = (r.width as usize).saturating_sub(right.width());
    put(b, r, g.height + 1, format!("{}{right}", fit(left, n)), DIM);
    g
}
fn dot(b: &mut Buffer, g: Rect, x: f64, y: f64, c: Color) {
    if !(0.0..=1.).contains(&x) || !(0.0..=1.).contains(&y) {
        return;
    }
    let u = (x * (2 * g.width - 1) as f64).round() as u16;
    let v = ((1. - y) * (4 * g.height - 1) as f64).round() as u16;
    let cell = &mut b[(g.x + u / 2, g.y + v / 4)];
    let bit = [1, 2, 4, 64, 8, 16, 32, 128][(u % 2 * 4 + v % 4) as usize];
    let old = cell.symbol().chars().next().unwrap_or(' ') as u32;
    cell.set_char(
        char::from_u32(
            0x2800
                | if (0x2800..=0x28ff).contains(&old) {
                    old - 0x2800
                } else {
                    0
                }
                | bit,
        )
        .unwrap_or('·'),
    )
    .set_fg(c);
}
fn activity(a: &App, b: &mut Buffer, r: Rect) {
    let hours = [72, 48, 24, 100][a.range];
    let end = if a.last == 0 || a.state != "Online" {
        a.db.values().map(|r| r.at).max().unwrap_or(0)
    } else {
        Utc::now().timestamp()
    };
    let mut bins = vec![[0usize; 2]; hours];
    for item in
        a.db.values()
            .filter(|x| x.kind != "Press" && (a.cat == 0 || a.cat == x.cat))
    {
        let age = end - item.at;
        if age >= 0
            && let Some(bucket) = bins.get_mut((age / 3600) as usize)
        {
            bucket[usize::from(item.kind != "Finding")] += 1
        }
    }
    let peak = bins.iter().flatten().max().copied().unwrap_or(0).max(1);
    let mid = r.height / 2;
    let height = mid.min(r.height - mid - 1);
    let label = format!(
        " ▲ Findings {}   ▼ Follow-ups incl. corrections {}   ·   peak {peak}/h ",
        bins.iter().map(|v| v[0]).sum::<usize>(),
        bins.iter().map(|v| v[1]).sum::<usize>()
    );
    let pad = (r.width as usize).saturating_sub(label.width()) / 2;
    put(
        b,
        r,
        mid,
        format!(
            "{}{}{}",
            "─".repeat(pad),
            label,
            "─".repeat(r.width as usize)
        ),
        DIM,
    );
    let palette = [
        [0x678574, 0x88cca2, 0xd3cf70, 0xf4a459, 0xee7563],
        [0x646492, 0x8470d1, 0xba71cd, 0xde72a3, 0xf59575],
    ];
    for (i, bucket) in bins.iter().rev().enumerate() {
        let width = 2 * r.width as usize;
        let x = i * width / hours;
        let next = (i + 1) * width / hours;
        for (k, &count) in bucket.iter().enumerate() {
            let size = (count * height as usize * 4).div_ceil(peak);
            for z in 0..size {
                let level = z * 5 / (height as usize * 4);
                let c = if a.p.red {
                    C[[4, 3, 2, 0, 5][level]]
                } else {
                    Color::from_u32(palette[k][level])
                };
                let yy = if k == 0 {
                    mid * 4 - 1 - z as u16
                } else {
                    (mid + 1) * 4 + z as u16
                };
                for xx in x..next.max(x + 1) {
                    dot(
                        b,
                        r,
                        xx as f64 / (width - 1) as f64,
                        1. - yy as f64 / (r.height * 4 - 1) as f64,
                        c,
                    )
                }
            }
        }
    }
}
fn num(x: f64) -> String {
    if x.abs() >= 1e5 || x.abs() < 0.001 && x != 0. {
        format!("{x:.3e}")
    } else {
        format!("{x:.5}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string()
    }
}
fn graph(p: &Value, b: &mut Buffer, r: Rect, viewer: Option<&media::Viewer>) {
    let Some(series) = p["series"].as_array() else {
        return;
    };
    let log = |x: f64, key: &str| if p[key] == true { x.log10() } else { x };
    let inv = |x: f64, key: &str| num(if p[key] == true { 10f64.powf(x) } else { x });
    let mut pts = Vec::new();
    let (mut xmin, mut xmax, mut ymin, mut ymax) = (
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
    );
    let mut segments = Vec::new();
    for (i, s) in series.iter().enumerate() {
        let connect = chart::connected(s, p);
        let mut last = None;
        for pair in s["points"].as_array().into_iter().flatten() {
            let (Some(x), Some(y)) = (pair[0].as_f64(), pair[1].as_f64()) else {
                last = None;
                continue;
            };
            let error = pair[2].as_f64().filter(|v| *v >= 0.).unwrap_or(0.);
            let (low, high) = (log(y - error, "y_log"), log(y + error, "y_log"));
            let (x, y) = (log(x, "x_log"), log(y, "y_log"));
            if !x.is_finite() || !y.is_finite() {
                last = None;
                continue;
            }
            if connect && let Some(prev) = last {
                segments.push((prev, (x, y), i))
            }
            last = Some((x, y));
            xmin = xmin.min(x);
            xmax = xmax.max(x);
            ymin = ymin.min(if low.is_finite() { low } else { y });
            ymax = ymax.max(high);
            pts.push((x, y, low, high, i));
        }
    }
    if pts.is_empty() {
        put(b, r, 0, "No valid samples", DIM);
        return;
    }
    let window = |lo: f64, hi: f64, offset: i16| {
        let pad = if hi == lo { 1. } else { (hi - lo) * 0.02 };
        let len = hi - lo + 2. * pad;
        let span = len / (1u32 << viewer.map_or(0, |v| v.zoom)) as f64;
        let start = lo - pad + (len - span) * (offset + 256) as f64 / 512.;
        (start, start + span)
    };
    let (l, h) = window(xmin, xmax, viewer.map_or(0, |v| v.x));
    let inverted = p["invert_y"] == true;
    let (mut lo, mut hi) = window(
        ymin,
        ymax,
        viewer.map_or(0, |v| if inverted { v.y } else { -v.y }),
    );
    // Round the overview outwards to 1, 2 or 5 times a power of ten.
    // Keep zoom windows exact so panning and the logarithmic transform agree.
    let mut intervals = 2;
    if r.height >= 15 && viewer.is_none_or(|v| v.zoom == 0) && p["y_log"] != true && ymax > ymin {
        let raw = (hi - lo) / 6.;
        let unit = 10f64.powf(raw.log10().floor());
        if let Some(step) = [1., 2., 5., 10.]
            .into_iter()
            .map(|k| k * unit)
            .find(|v| *v >= raw && v.is_finite() && *v > 0.)
        {
            let bottom = (lo / step).floor();
            let top = (hi / step).ceil();
            if (2.0..=9.0).contains(&(top - bottom)) {
                lo = bottom * step;
                hi = top * step;
                intervals = (top - bottom) as u16;
            }
        }
    }
    let norm = |v: f64| {
        if inverted {
            (hi - v) / (hi - lo)
        } else {
            (v - lo) / (hi - lo)
        }
    };
    let table = if viewer.is_none_or(|v| v.zoom == 0) && p["x_log"] != true && p["y_log"] != true {
        chart::comparison(series, r)
    } else {
        None
    };
    let limit = table.as_ref().map_or_else(
        || (r.height.saturating_sub(6) / 3).min(series.len() as u16),
        |rows| rows.len() as u16,
    );
    let axis_label = |s: &str, key: &str| {
        format!(
            "{}{}",
            clean(p[s].as_str().unwrap_or("")),
            if p[key] == true { " · log" } else { "" }
        )
    };
    let sparse = pts.len() <= usize::from(r.width / 3) && r.height >= 10;
    let g = axis(
        b,
        Rect {
            y: r.y + 1,
            height: r.height - 1 - limit,
            ..r
        },
        &format!("{}  {}", inv(l, "x_log"), axis_label("x_label", "x_log")),
        &inv(h, "x_log"),
        &inv(if inverted { lo } else { hi }, "y_log"),
        &inv(if inverted { hi } else { lo }, "y_log"),
    );
    let mut show_x_label = false;
    if sparse {
        let mut ticks = pts.iter().map(|pt| pt.0).collect::<Vec<_>>();
        ticks.sort_by(f64::total_cmp);
        ticks.dedup();
        let mut next = g.x;
        let mut labels = Vec::new();
        for x in ticks {
            if x < l || x > h {
                continue;
            }
            let col = g.x + ((x - l) / (h - l) * f64::from(g.width - 1)).round() as u16;
            let value = inv(x, "x_log");
            let start = col.saturating_sub(value.len() as u16 / 2);
            if start < next || start + value.len() as u16 > g.right() {
                labels.clear();
                break;
            }
            next = start + value.len() as u16 + 2;
            labels.push((start, col, value));
        }
        if labels.len() >= 2 && r.width > axis_label("x_label", "x_log").width() as u16 + 40 {
            show_x_label = true;
            put(b, r, g.height + 2, " ".repeat(r.width as usize), DIM);
            for (start, col, value) in labels {
                b[(col, g.bottom())].set_char('┬').set_fg(DIM);
                b.set_string(start, g.bottom() + 1, value, FG);
            }
        }
    }
    let errors = pts.iter().any(|v| v.2 != v.3);
    let mut label = format!(
        "{} pts{} · {}",
        pts.len(),
        if errors { " ± yerr" } else { "" },
        axis_label("y_label", "y_log")
    );
    let xlab = axis_label("x_label", "x_log");
    if show_x_label {
        label.push_str(&format!("   /   {xlab}"))
    }
    if let Some(v) = p["y_ref"].as_f64() {
        label.push_str(&format!("   ·   ref {}", num(v)))
    }
    put(b, r, 0, label, CY);
    if g.height >= 5 {
        if intervals * 2 > g.height {
            intervals = 2
        }
        for k in 1..intervals {
            let fraction = f64::from(k) / f64::from(intervals);
            let value = lo + fraction * (hi - lo);
            let m = ((1. - norm(value)) * f64::from(4 * g.height - 1)).round() as u16 / 4;
            let value = if value.abs() < (hi - lo) * 1e-12 {
                0.
            } else {
                value
            };
            let tick = inv(value, "y_log");
            let pad = g.x - r.x - 1;
            if tick.width() <= pad as usize {
                put(
                    b,
                    Rect::new(r.x, g.y + m, pad, 1),
                    0,
                    format!("{tick:>width$}", width = pad as usize),
                    DIM,
                );
                b[(g.x - 1, g.y + m)].set_char('┤').set_fg(DIM);
            }
        }
    }
    if let Some(v) = p["y_ref"].as_f64() {
        for i in 0..g.width / 2 {
            dot(
                b,
                g,
                4. * i as f64 / f64::from(2 * g.width - 1),
                norm(log(v, "y_log")),
                DIM,
            )
        }
    }
    let scale = |(x, y): (f64, f64)| ((x - l) / (h - l), norm(y));
    for (a, z, i) in segments {
        chart::segment(b, g, scale(a), scale(z), chart::COLORS[i % 6]);
    }
    let mut markers = Vec::new();
    for (x, y, low, high, i) in pts {
        let x = (x - l) / (h - l);
        let c = chart::COLORS[i % 6];
        if low != high && low.is_finite() && high.is_finite() {
            let (u, v) = (norm(low), norm(high));
            let n = g.height as f64 * 4.;
            let start = (u.min(v) * n).ceil().max(0.) as i32;
            let end = (u.max(v) * n).floor().min(n) as i32;
            for j in start..=end {
                dot(b, g, x, j as f64 / n, DIM)
            }
        }
        let y = norm(y);
        if sparse && (0.0..=1.).contains(&x) && (0.0..=1.).contains(&y) {
            let u = g.x + (x * f64::from(2 * g.width - 1)).round() as u16 / 2;
            let v = g.y + ((1. - y) * f64::from(4 * g.height - 1)).round() as u16 / 4;
            markers.push((u, v, i, c));
        } else {
            dot(b, g, x, y, c)
        }
    }
    for (x, y, i, c) in markers {
        b[(x, y)].set_symbol(chart::MARKS[i % 6]).set_fg(c);
    }
    if let Some(rows) = table {
        for (i, row) in rows.iter().enumerate() {
            put(
                b,
                r,
                r.height - limit + i as u16,
                row,
                if i == 0 { DIM } else { chart::COLORS[i - 1] },
            );
        }
        return;
    }
    for (i, s) in series.iter().take(limit as usize).enumerate() {
        put(
            b,
            r,
            r.height - limit + i as u16,
            format!(
                "{} {}",
                chart::MARKS[i % 6],
                clean(s["label"].as_str().unwrap_or("Series"))
            ),
            chart::COLORS[i % 6],
        )
    }
}
fn plot(a: &App, b: &mut Buffer, r: Rect) {
    let parent = a.parent();
    if let Some(p) = parent.and_then(|x| x.plot.as_ref()).filter(|_| !a.map) {
        graph(p, b, r, None);
    } else {
        sky::map(a, b, r);
    }
}
impl App {
    pub fn draw(&mut self, b: &mut Buffer) {
        let full = b.area;
        b.set_style(full, Style::default().fg(FG).bg(BG));
        let (w, h) = (full.width, full.height);
        if w < 64 || h < 20 {
            put(b, full, 0, "Skydex · resize to 64 × 20 or larger", CY)
        } else {
            let head = Rect::new(0, 0, w, 1);
            let tail = Rect::new(0, h - 1, w, 1);
            let area = Rect::new(0, 1, w, h - 2);
            let last = if self.last > 0 {
                date(self.last, "%H:%M:%S")
            } else {
                "snapshot".into()
            };
            put(
                b,
                head,
                0,
                format!(
                    " skydex  {}  {} new  {}  {} UTC   last sync {}   60s",
                    if self.p.red { "RED" } else { "◈" },
                    self.p.unread.len(),
                    self.state,
                    date(Utc::now().timestamp(), "%H:%M:%S"),
                    last
                ),
                CY,
            );
            if self.browser_error {
                put(
                    b,
                    tail,
                    0,
                    " Browser failed to open · see Sources for the link",
                    C[3],
                )
            } else if self.typing {
                put(b, tail, 0, format!(" / {}▏", self.query), C[1])
            } else {
                put(
                    b,
                    tail,
                    0,
                    if self.view == View::Main {
                        " / search   ↵ read   o Skydex   f feed   w save   m map   d red   ? keys   q quit"
                    } else if media::mode().is_none() {
                        " Esc back  o Skydex  ↑↓ scroll  g graph  6 raw  d red  ·  Images require iTerm2 or another graphics terminal"
                    } else {
                        " Esc back  o Skydex  ↑↓ scroll  i image  g graph  [ ] frames  + − zoom  6 raw  d red"
                    },
                    DIM,
                )
            }
            match self.view {
                View::Main => self.dashboard(b, area),
                View::Plot => {
                    let t = self.plot_title();
                    let r = panel(b, area, &t, true);
                    plot(self, b, r)
                }
                View::Activity => {
                    let r = panel(b, area, "Publications · hourly counts · t range", true);
                    activity(self, b, r)
                }
                View::Read => self.report(b, area),
                View::Help => self.help(b, area),
            }
        }
        if self.p.red {
            for cell in b.content.iter_mut() {
                let red = |c| {
                    if c == Color::from_u32(0x565156) {
                        return Color::Rgb(55, 0, 0);
                    }
                    if let Color::Rgb(_, 0, 0) = c {
                        return c;
                    }
                    if c == BG || c == Color::Reset {
                        Color::Rgb(0, 0, 0)
                    } else if c == CY {
                        Color::Rgb(229, 0, 0)
                    } else if c == DIM {
                        Color::Rgb(131, 0, 0)
                    } else if let Some(i) = C.iter().position(|v| *v == c) {
                        Color::Rgb([212, 173, 145, 116, 91, 229][i], 0, 0)
                    } else {
                        Color::Rgb(186, 0, 0)
                    }
                };
                cell.fg = red(cell.fg);
                cell.bg = red(cell.bg);
            }
        }
    }
    fn plot_title(&self) -> String {
        if let Some(p) = self.parent().filter(|p| !self.map && p.plot.is_some()) {
            format!("Measurements · {}", p.title)
        } else {
            sky::title(self)
        }
    }
    fn dashboard(&mut self, b: &mut Buffer, r: Rect) {
        let (w, h) = (r.width, r.height);
        let top = (h * 39 / 100).max(9);
        let side = (w / 6).clamp(17, 27);
        let lower = h - top;
        let left = w * 44 / 100;
        let y = r.y + top;
        let mut boxes = [
            Rect::new(0, 1, w - side, top),
            Rect::new(w - side, 1, side, top),
            Rect::new(0, y, left, lower / 2),
            Rect::new(0, y + lower / 2, left, lower - lower / 2),
            Rect::new(left, y, w - left, lower),
            Rect::default(),
        ];
        if lower >= 19 {
            let n = lower / 3;
            boxes[3].height = n;
            boxes[2].height = lower - n;
            boxes[3].y = y + lower - n;
            boxes[5] = Rect::new(left, y + lower - n, w - left, n);
            boxes[4].height -= n;
        } else if self.focus == 2 {
            boxes[5] = boxes[4];
            boxes[4] = Rect::default()
        }
        let totals = self.db.values().filter(|r| r.kind == "Finding").count();
        self.rect[0] = panel(
            b,
            boxes[0],
            &format!("{} · m expand", sky::title(self)),
            false,
        );
        sky::map(self, b, self.rect[0]);
        let legend = panel(b, boxes[1], "Index", self.focus == 1);
        self.rect[1] = legend;
        let l = legend.width as usize - 5;
        put(b, legend, 0, format!("{:<l$}Total", "Topic"), CY);
        for (k, name) in TOPICS.iter().enumerate() {
            let sum = if k == 0 {
                totals
            } else {
                self.db
                    .values()
                    .filter(|d| d.kind == "Finding" && d.cat == k)
                    .count()
            };
            row(
                b,
                legend,
                k as u16 + 1,
                &format!("{name:<l$}{sum:>5}"),
                C[k],
                self.cat == k,
            );
        }
        for (i, k) in ["Follow-up", "Correction", "Press"].iter().enumerate() {
            let n = self.db.values().filter(|r| r.kind == *k).count();
            put(b, legend, i as u16 + 8, format!("{k:<l$}{n:>5}"), DIM)
        }
        let chart = self.parent().is_some_and(|p| p.plot.is_some());
        let title = if chart {
            self.plot_title()
        } else {
            "Nearest findings · angular separation".into()
        };
        let sel = panel(b, boxes[2], &title, false);
        self.rect[2] = sel;
        if !chart {
            sky::nearby(self, b, sel)
        } else if sel.height >= 5 {
            plot(self, b, sel)
        } else {
            put(b, sel, 0, "g  expand plot", CY)
        }
        let meta = panel(b, boxes[3], "Report", false);
        self.rect[3] = meta;
        if let Some(d) = self.current() {
            put(b, meta, 0, &d.title, CY);
            put(
                b,
                meta,
                1,
                format!("{} · {}", date(d.at, "%b %d"), d.by),
                C[1],
            );
            if meta.height > 2 {
                Paragraph::new(d.desc.as_str())
                    .wrap(Wrap { trim: true })
                    .render(
                        Rect {
                            y: meta.y + 2,
                            height: meta.height - 2,
                            ..meta
                        },
                        b,
                    )
            }
        }
        self.rect[4] = Rect::default();
        self.rect[5] = Rect::default();
        if boxes[4].height > 0 {
            let suffix = if self.charts {
                " · charts".into()
            } else if !self.query.is_empty() {
                format!(" /{}", self.query)
            } else if let Some(by) = &self.author {
                format!(" · {by}")
            } else {
                String::new()
            };
            let t = panel(
                b,
                boxes[4],
                &format!(
                    "{} · {}{} · {}",
                    FILTERS[self.filter],
                    self.rows.len(),
                    suffix,
                    ["latest", "reviews", "name"][self.sort]
                ),
                self.focus == 0,
            );
            self.rect[4] = t;
            let len = t.height as usize - 1;
            self.offset = self
                .offset
                .min(self.idx)
                .max((self.idx + 1).saturating_sub(len));
            let n = t.width as usize - 18;
            put(b, t, 0, format!("  UTC   Type      {:<n$}", "Report"), CY);
            for (j, id) in self.rows.iter().skip(self.offset).take(len).enumerate() {
                let d = &self.db[id];
                let sym = if self.p.saved.contains(id) {
                    "★"
                } else if self.p.unread.contains(id) {
                    "●"
                } else {
                    " "
                };
                let (ty, c) = match d.kind.as_str() {
                    "Follow-up" => ("Follow-up", C[2]),
                    "Correction" => ("Correct", C[3]),
                    "Press" => ("Press", C[4]),
                    _ => (TOPICS[d.cat], FG),
                };
                row(
                    b,
                    t,
                    j as u16 + 1,
                    &format!("{sym} {} {ty:<9} {}", date(d.at, "%H:%M"), fit(&d.title, n)),
                    c,
                    self.idx == j + self.offset,
                );
            }
            if self.rows.is_empty() {
                put(b, t, 1, "No matches · Esc resets", C[1]);
            }
        }
        if boxes[5].height > 0 {
            let ar = panel(b, boxes[5], "Authors · a", self.focus == 2);
            self.rect[5] = ar;
            if self.authors.is_empty() {
                let mut counts = std::collections::HashMap::new();
                for x in self.db.values().filter(|x| x.kind == "Finding") {
                    *counts.entry(x.by.clone()).or_insert(0usize) += 1
                }
                self.authors = counts.into_iter().collect();
                self.authors
                    .sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)))
            }
            let n = ar.width as usize - 10;
            put(b, ar, 0, format!("{:<n$}  Findings", "Contributor"), CY);
            let start = self.ai.saturating_sub(ar.height as usize - 2);
            for (j, (name, count)) in self
                .authors
                .iter()
                .enumerate()
                .skip(start)
                .take(ar.height as usize - 1)
            {
                row(
                    b,
                    ar,
                    (j - start + 1) as u16,
                    &format!("{}{count:>10}", fit(name, n)),
                    FG,
                    self.focus == 2 && j == self.ai,
                )
            }
        }
    }
    fn help(&mut self, b: &mut Buffer, area: Rect) {
        let r = panel(b, area, "Keyboard · Skydex Terminal", true);
        let mut body = String::new();
        body.push_str("NAVIGATION\n  ↑↓ / j k     Move or scroll     PgUp / PgDn   Jump ten\n  Tab          Focus wire, topics, authors     Enter   Open\n  o            Open the selected Skydex page in your browser\n  /            Search titles, IDs, authors, summaries\n  Esc          Back or clear filters     q   Back or quit\n\nRESEARCH\n  f or ← →     Cycle findings, follow-ups, corrections, press, saved, unread\n  s            Sort by time, follow-up count or name\n  w / b        Toggle bookmark / list bookmarks\n  n            Unread reports     a   Authors     c   Charts only\n  g / m        Expand measurements / sky map (RA, Dec)\n  x / t        Expand activity / change time range\n  i / g        Fullscreen image or graph     [ ]  Figures\n  + - 0        Zoom/reset     h j k l   Pan     6   Raw JSON\n  Enter        Open related report list\n\nSYSTEM\n  d            Red night mode     r   Refresh now\n  Data         skydex.org · CC BY 4.0 · reformatted\n  Times        UTC publication times. Press dates have day precision.\n  Rates        Hourly counts, newest interval at right.\n  Charts       Vertical bars show published Y errors when available.")
;
        let body = body
            .chars()
            .filter(|c| !c.is_control() || *c == '\n')
            .collect::<String>();
        let p = Paragraph::new(body).wrap(Wrap { trim: false });
        self.scroll = self
            .scroll
            .min(p.line_count(r.width).saturating_sub(r.height as usize) as u16);
        p.scroll((self.scroll, 0)).render(r, b);
    }
}

// Some terminals only implement the 256-color palette.
pub fn indexed_colors(b: &mut Buffer) {
    fn convert(c: Color) -> Color {
        match c {
            BG => Color::Indexed(234),
            Color::Rgb(0, 0, 0) => Color::Indexed(16),
            Color::Rgb(r, 0, 0) => Color::Indexed(
                16 + 36
                    * match r {
                        0..=99 => 1,
                        100..=140 => 2,
                        141..=180 => 3,
                        181..=218 => 4,
                        _ => 5,
                    },
            ),
            Color::Rgb(r, g, b) => {
                let level = |v: u8| {
                    if v < 48 {
                        0
                    } else {
                        ((v as u16 - 35) / 40).min(5) as u8
                    }
                };
                Color::Indexed(16 + 36 * level(r) + 6 * level(g) + level(b))
            }
            _ => c,
        }
    }
    for c in &mut b.content {
        c.fg = convert(c.fg);
        c.bg = convert(c.bg)
    }
}
