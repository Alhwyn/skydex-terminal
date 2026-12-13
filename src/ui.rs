use super::*;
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
const CY: Color = Color::from_u32(0x81cde9);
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
    let pad = if r.width < 55 { 5 } else { 8 };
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
    cell.set_char(char::from_u32(0x2800 | old.saturating_sub(0x2800) | bit).unwrap_or('·'))
        .set_fg(c);
}
// Trailing 2-hour counts with a one-hour triangular weighting on either side of the peak.
fn activity(a: &App, b: &mut Buffer, r: Rect) {
    let hrs = [72, 48, 24, 100][a.range] as f64;
    let now = if a.last == 0 || a.state != "Online" {
        a.db.values().map(|r| r.at).max().unwrap_or(0)
    } else {
        Utc::now().timestamp()
    };
    let n = (r.width * 2) as usize;
    let mut bins = vec![[0.; 6]; n];
    for d in a.db.values().filter(|d| d.kind == "Finding") {
        let age = (now - d.at) as f64 / 3600.;
        let i = (1. - age / hrs) * (n - 1) as f64;
        for (j, v) in bins
            .iter_mut()
            .enumerate()
            .take(i.ceil() as usize + 1)
            .skip((i - 2. * n as f64 / hrs) as usize)
        {
            let t = (i - j as f64) * hrs / (n - 1) as f64;
            let w = (1. - (t - 1.).abs()).max(0.);
            v[0] += w;
            if d.cat > 0 {
                v[d.cat] += w
            }
        }
    }
    let max = bins.iter().map(|v| v[0]).fold(1., f64::max).ceil();
    let g = axis(
        b,
        r,
        &format!("{hrs}h ago"),
        if a.state == "Online" {
            "now"
        } else {
            "last post"
        },
        &max.to_string(),
        "0",
    );
    for k in 0..6 {
        if a.cat != 0 && k != a.cat {
            continue;
        }
        let mut last = 0.;
        for (i, v) in bins.iter().enumerate() {
            let y = v[k] / max;
            let steps = if i == 0 {
                1
            } else {
                (((y - last) as f64).abs() * g.height as f64 * 4.).ceil() as usize + 1
            };
            for s in 1..=steps {
                let t = s as f64 / steps as f64;
                dot(
                    b,
                    g,
                    (i as f64 - 1. + t) / (n - 1) as f64,
                    last + (y - last) * t,
                    C[k],
                )
            }
            last = y;
        }
    }
}
fn num(x: f64) -> String {
    if x.abs() >= 10000. || x.abs() < 0.01 && x != 0. {
        format!("{x:.0e}")
    } else {
        format!("{x:.2}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .into()
    }
}
fn plot(a: &App, b: &mut Buffer, r: Rect) {
    let parent = a.parent();
    if let Some(p) = parent.and_then(|x| x.plot.as_ref()).filter(|_| !a.map) {
        let Some(series) = p["series"].as_array() else {
            return;
        };
        let log = |x: f64, key: &str| if p[key] == true { x.log10() } else { x };
        let mut pts = Vec::new();
        for (i, s) in series.iter().enumerate() {
            for pair in s["points"].as_array().into_iter().flatten() {
                if let (Some(x), Some(y)) = (pair[0].as_f64(), pair[1].as_f64()) {
                    let (x, y) = (log(x, "x_log"), log(y, "y_log"));
                    if x.is_finite() && y.is_finite() {
                        pts.push((x, y, i))
                    }
                }
            }
        }
        if pts.is_empty() {
            put(b, r, 0, "No measurements", DIM);
            return;
        }
        let (mut l, mut h, mut lo, mut hi) = (
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
        );
        for &(x, y, _) in &pts {
            l = l.min(x);
            h = h.max(x);
            lo = lo.min(y);
            hi = hi.max(y)
        }
        let gaia = parent.unwrap().slug == "gaia-blackout-420";
        if gaia {
            lo = 0.;
            hi = 125.
        }
        let inverse = |x: f64, k: &str| num(if p[k] == true { 10f64.powf(x) } else { x });
        let legend = if a.view == View::Plot {
            (series.len() as u16).min(r.height / 3)
        } else {
            0
        };
        let g = axis(
            b,
            Rect {
                y: r.y + 1,
                height: r.height - 1 - legend,
                ..r
            },
            &format!(
                "{}  {}",
                inverse(l, "x_log"),
                clean(p["x_label"].as_str().unwrap_or(""))
            ),
            &inverse(h, "x_log"),
            &inverse(hi, "y_log"),
            &inverse(lo, "y_log"),
        );
        put(
            b,
            r,
            0,
            format!(
                "{} pts · {}",
                pts.len(),
                clean(p["y_label"].as_str().unwrap_or(""))
            ),
            CY,
        );
        for (x, y, i) in pts {
            dot(
                b,
                g,
                (x - l) / (h - l).max(f64::EPSILON),
                (y - lo) / (hi - lo).max(f64::EPSILON),
                C[i % 6],
            )
        }
        for (i, s) in series.iter().take(legend as usize).enumerate() {
            put(
                b,
                r,
                r.height - legend + i as u16,
                clean(s["label"].as_str().unwrap_or("Series")),
                C[i % 6],
            );
        }
    } else {
        let g = axis(b, r, "360°  Right ascension", "0°", "+90°", "-90°");
        for d in a.db.values().filter(|d| a.cat == 0 || d.cat == a.cat) {
            if let Some((x, y)) = d.coords {
                dot(b, g, 1. - x / 360., (y + 90.) / 180., C[d.cat])
            }
        }
        if let Some((x, y)) = parent.and_then(|p| p.coords) {
            let u = ((1. - x / 360.).clamp(0., 1.) * (g.width - 1) as f64) as u16;
            let v = (((90. - y) / 180.).clamp(0., 1.) * (g.height - 1) as f64) as u16;
            b[(g.x + u, g.y + v)].set_char('✛').set_fg(CY);
        }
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
            if self.typing {
                put(b, tail, 0, format!(" / {}▏", self.query), C[1])
            } else {
                put(
                    b,
                    tail,
                    0,
                    if self.view == View::Main {
                        " / search   ↵ read   f feed   w save   g plot   d red   ? keys   q quit"
                    } else {
                        " Esc back   ↑↓ scroll   ←→ report tabs   d red   ? help"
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
                    let r = panel(b, area, "Findings per hour · smoothed · t range", true);
                    activity(self, b, r)
                }
                _ => self.reader(b, area),
            }
        }
        if self.p.red {
            for cell in b.content.iter_mut() {
                let red = |c| {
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
        let x = self.parent();
        let chart = !self.map && x.is_some_and(|d| d.plot.is_some());
        format!(
            "{} · {}",
            if chart { "Measurements" } else { "Sky map" },
            x.map_or("", |d| &d.title)
        )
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
            &format!(
                "Findings / h · {}h · smoothed",
                [72, 48, 24, 100][self.range]
            ),
            false,
        );
        activity(self, b, self.rect[0]);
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
        let sel = panel(b, boxes[2], &self.plot_title(), false);
        self.rect[2] = sel;
        if sel.height >= 5 {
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
    fn reader(&mut self, b: &mut Buffer, area: Rect) {
        let help = self.view == View::Help;
        let r = panel(
            b,
            area,
            if help {
                "Keyboard · Skydex Terminal"
            } else {
                ["1 Overview", "2 Evidence", "3 Follow-ups", "4 Sources"][self.tab]
            },
            true,
        );
        let mut body = String::new();
        if help {
            body.push_str("NAVIGATION\n  ↑↓ / j k     Move or scroll     PgUp / PgDn   Jump ten\n  Tab          Focus wire, topics, authors     Enter   Open\n  /            Search titles, IDs, authors, summaries\n  Esc          Back or clear filters     q   Back or quit\n\nRESEARCH\n  f or ← →     Cycle findings, follow-ups, corrections, press, saved, unread\n  s            Sort by time, follow-up count or name\n  w / b        Toggle bookmark / list bookmarks\n  n            Unread reports     a   Authors     c   Charts only\n  g / m        Expand measurements / sky map (RA, Dec)\n  x / t        Expand activity / change time range\n  ← →          Switch tabs inside a report\n\nSYSTEM\n  d            Red night mode     r   Refresh now\n  Data         skydex.org · CC BY 4.0 · reformatted\n  Times        UTC publication times. Press dates have day precision.\n  Rates        Triangular average over the previous two hours.\n  Charts       Published central values without error bars.")
        } else if let Some(d) = self.current() {
            body = format!(
                "{}\n{} · {} · {} UTC\n\n{}\n\n",
                d.title,
                d.kind,
                d.by,
                date(d.at, "%Y-%m-%d %H:%M"),
                d.desc
            );
            let p = self.parent().unwrap();
            if d.id != p.id {
                body += &format!("On {}\n", p.title)
            }
            let v = self
                .detail
                .as_ref()
                .filter(|(s, _)| s == &p.slug)
                .map(|(_, v)| v);
            if self.tab == 2 {
                let mut follow: Vec<_> = self
                    .db
                    .values()
                    .filter(|f| f.slug == p.slug && f.id != p.id && !p.slug.is_empty())
                    .collect();
                follow.sort_by_key(|f| std::cmp::Reverse(f.at));
                if follow.is_empty() {
                    body += "No indexed follow-ups."
                }
                for f in follow {
                    body += &format!(
                        "{} · {} · {}\n{}\n{}\n\n",
                        date(f.at, "%F"),
                        f.kind,
                        f.by,
                        f.title,
                        f.desc
                    )
                }
            } else if self.tab == 3 {
                body += &format!(
                    "{}\n\nSkydex · CC BY 4.0 · reformatted\nhttps://creativecommons.org/licenses/by/4.0/",
                    d.link
                );
                if !p.slug.is_empty() {
                    body += &format!("\nhttps://skydex.org/{}.json", p.slug)
                }
            } else if p.slug.is_empty() {
                body += &d.link
            } else {
                if self.tab == 0 {
                    if let Some((ra, dec)) = p.coords {
                        body += &format!("RA {ra:.6}°   Dec {dec:+.6}°\n")
                    }
                    body += &format!("{} follow-ups\n\n", p.count)
                }
                match v {
                    None => body += "Loading details…",
                    Some(Value::Null) => body += "Full details unavailable offline.",
                    Some(v) => {
                        if self.tab == 0 {
                            for key in ["status", "survey", "claim", "known_check"] {
                                if let Some(s) = v[key].as_str() {
                                    body += &format!("{key}  {s}\n\n")
                                }
                            }
                            for line in v["ledger"].as_array().into_iter().flatten() {
                                body += &format!(
                                    "{}  {}\n",
                                    line["key"].as_str().unwrap_or(""),
                                    line["value"].as_str().unwrap_or("")
                                )
                            }
                        } else {
                            let source = v["followups"]
                                .as_array()
                                .and_then(|a| a.iter().find(|x| x["links"]["web"] == d.link))
                                .unwrap_or(v);
                            for section in source["sections"].as_array().into_iter().flatten() {
                                body += &format!("{}\n", section["heading"].as_str().unwrap_or(""));
                                for t in section["lines"].as_array().into_iter().flatten() {
                                    body += t.as_str().unwrap_or("");
                                    body += "\n"
                                }
                                body += "\n"
                            }
                            body += &d.link
                        }
                    }
                }
            }
        }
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
