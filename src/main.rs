mod data;
mod media;
mod sync;
mod ui;
use chrono::{DateTime, Utc};
use crossterm::event::{self, Event, KeyCode as K, KeyModifiers, MouseEventKind};
use data::*;
use ratatui::layout::Rect;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeSet,
    io,
    time::{Duration, Instant},
};
use sync::{Request, Update};
#[derive(Default, Serialize, Deserialize)]
struct Prefs {
    red: bool,
    saved: BTreeSet<String>,
    unread: BTreeSet<String>,
}
#[derive(Default, PartialEq, Clone, Copy)]
enum View {
    #[default]
    Main,
    Read,
    Plot,
    Help,
    Activity,
}
const FILTERS: [&str; 7] = [
    "Wire",
    "Finding",
    "Follow-up",
    "Correction",
    "Press",
    "Saved",
    "Unread",
];
#[derive(Default)]
struct App {
    db: Catalog,
    p: Prefs,
    rows: Vec<String>,
    idx: usize,
    offset: usize,
    cat: usize,
    filter: usize,
    sort: usize,
    query: String,
    typing: bool,
    view: View,
    scroll: u16,
    tab: usize,
    range: usize,
    authors: Vec<(String, usize)>,
    author: Option<String>,
    ai: usize,
    charts: bool,
    map: bool,
    last: i64,
    state: String,
    rect: [Rect; 6],
    detail: Option<(String, Value)>,
    pending: Option<Request>,
    viewer: media::Viewer,
    open_slug: Option<String>,
    reader_id: Option<String>,
    highlighted_update: Option<String>,
    browser_url: Option<String>,
    browser_error: bool,
    save: bool,
    focus: usize,
}
fn date(t: i64, fmt: &str) -> String {
    DateTime::<Utc>::from_timestamp(t, 0)
        .unwrap_or_default()
        .format(fmt)
        .to_string()
}
impl App {
    fn current(&self) -> Option<&Report> {
        if self.view == View::Read {
            return self.reader_id.as_ref().and_then(|id| self.db.get(id));
        }
        self.rows.get(self.idx).and_then(|s| self.db.get(s))
    }
    fn parent(&self) -> Option<&Report> {
        let r = self.current()?;
        self.db.get(&r.slug).or(Some(r))
    }
    fn rebuild(&mut self, keep: bool) {
        let id = self.rows.get(self.idx).cloned();
        let reading = keep && self.view == View::Read;
        let screen = self.idx.saturating_sub(self.offset);
        let q = self.query.to_lowercase();
        self.rows = self
            .db
            .values()
            .filter(|r| {
                (self.cat == 0 || r.cat == self.cat)
                    && match self.filter {
                        0 => true,
                        5 => self.p.saved.contains(&r.id),
                        6 => self.p.unread.contains(&r.id),
                        i => r.kind == FILTERS[i],
                    }
                    && self.author.as_ref().is_none_or(|a| a == &r.by)
                    && (!self.charts || r.plot.is_some())
                    && (q.is_empty()
                        || [&r.title, &r.desc, &r.by, &r.slug]
                            .iter()
                            .any(|s| s.to_lowercase().contains(&q)))
            })
            .map(|r| r.id.clone())
            .collect();
        self.rows.sort_unstable_by(|a, b| {
            let (x, y) = (&self.db[a], &self.db[b]);
            match self.sort {
                1 => y.count.cmp(&x.count),
                2 => x.title.cmp(&y.title),
                _ => y.at.cmp(&x.at),
            }
            .then(a.cmp(b))
        });
        if reading
            && let Some(id) = &id
            && self.db.contains_key(id)
            && !self.rows.contains(id)
        {
            self.rows.insert(self.idx.min(self.rows.len()), id.clone())
        }
        self.idx = if keep {
            id.and_then(|k| self.rows.iter().position(|s| s == &k))
                .unwrap_or(0)
        } else {
            0
        };
        self.offset = if keep {
            self.idx.saturating_sub(screen)
        } else {
            0
        };
    }
    fn reset(&mut self) {
        self.author = None;
        self.filter = 0;
        self.cat = 0;
        self.sort = 0;
        self.query.clear();
        self.charts = false;
        self.focus = 0;
        self.rebuild(false)
    }
    fn apply(&mut self, u: Update) {
        match u {
            Update::Frame(job, frame) => {
                if self.viewer.last.as_ref() == Some(&job) {
                    self.viewer.frame = Some((job, *frame))
                }
            }
            Update::BrowserError => self.browser_error = true,
            Update::Fail(msg) => self.state = msg,
            Update::Checked(t) => {
                self.last = t;
                self.state = "Online".into()
            }
            Update::Detail(s, d) => {
                if self.parent().is_some_and(|r| r.slug == s) {
                    self.detail = Some((s, d))
                }
            }
            Update::Sync(db, t) => {
                self.p
                    .unread
                    .extend(db.keys().filter(|id| !self.db.contains_key(*id)).cloned());
                self.p.unread.retain(|k| db.contains_key(k));
                self.db = db;
                self.authors.clear();
                self.save = true;
                self.rebuild(true);
                self.apply(Update::Checked(t));
            }
        }
    }
    fn read(&mut self) {
        let Some(row) = self.current() else { return };
        let id = row.id.clone();
        if row.kind == "Follow-up" && self.db.get(&row.slug).is_some_and(|r| r.kind == "Finding") {
            let parent = row.slug.clone();
            self.read_report(parent);
            self.highlighted_update = Some(id);
        } else {
            self.read_report(id);
        }
    }
    fn selected_update(&self) -> Option<&Report> {
        let update = self.db.get(self.highlighted_update.as_ref()?)?;
        (update.slug == self.current()?.id).then_some(update)
    }
    fn read_report(&mut self, id: String) {
        let Some(r) = self.db.get(&id) else { return };
        self.p.unread.remove(&id);
        self.save = true;
        self.viewer = Default::default();
        self.view = View::Read;
        self.scroll = 0;
        self.tab = 0;
        self.open_slug = (!r.slug.is_empty()).then(|| r.slug.clone());
        self.reader_id = Some(id);
        self.highlighted_update = None;
    }
    fn shift(&mut self, delta: isize) {
        if self.view == View::Read && self.tab == 3 {
            self.scroll = (self.scroll as usize)
                .saturating_add_signed(delta)
                .min(self.related().len().saturating_sub(1)) as u16;
            return;
        }
        if self.view == View::Read || self.view == View::Help {
            self.scroll = (self.scroll as usize)
                .saturating_add_signed(delta)
                .min(65535) as u16;
            return;
        }
        if self.focus == 1 {
            self.cat = self.cat.saturating_add_signed(delta).min(5);
            self.rebuild(false)
        } else if self.focus == 2 {
            self.ai = self
                .ai
                .saturating_add_signed(delta)
                .min(self.authors.len().saturating_sub(1))
        } else {
            self.idx = self
                .idx
                .saturating_add_signed(delta)
                .min(self.rows.len().saturating_sub(1))
        }
    }
    fn skydex_url(&self) -> String {
        let report = if self.view == View::Read && self.tab == 3 {
            self.related().get(self.scroll as usize).copied()
        } else {
            self.current()
        };
        match report {
            Some(r) if r.link.starts_with("https://skydex.org/") => r.link.clone(),
            Some(r) if r.kind == "Press" => "https://skydex.org/news".into(),
            _ => "https://skydex.org/".into(),
        }
    }
    fn key(&mut self, k: K) -> bool {
        self.browser_error = false;
        if self.typing {
            match k {
                K::Char(c) => self.query.push(c),
                K::Backspace => {
                    self.query.pop();
                }
                K::Esc => {
                    self.query.clear();
                    self.typing = false
                }
                K::Enter => self.typing = false,
                _ => {}
            }
            self.rebuild(false);
            return false;
        }
        if matches!(k, K::Char('o' | 'O')) {
            self.browser_url = Some(self.skydex_url());
            return false;
        }
        if self.view == View::Read {
            if (matches!(k, K::Char('i' | 'I' | 'g' | 'G' | '[' | ']'))
                || self.viewer.full
                || self.viewer.graph)
                && self.viewer.action(k)
            {
                return false;
            }
            if self.tab != 0 && matches!(k, K::Esc | K::Char('q')) {
                self.tab = 0;
                self.scroll = 0;
                return false;
            }
            if matches!(k, K::Char('6' | '1')) {
                self.tab = if k == K::Char('6') && self.tab != 5 {
                    5
                } else {
                    0
                };
                self.scroll = 0;
                return false;
            }
            if k == K::Enter {
                if self.tab == 3 {
                    self.open_related()
                } else if let Some(update) = self.selected_update() {
                    self.read_report(update.id.clone())
                } else if !self.related().is_empty() {
                    self.tab = 3;
                    self.scroll = 0
                }
                return false;
            }
            if matches!(k, K::Left | K::Right) {
                self.viewer.action(k);
                return false;
            }
        }
        if matches!(k, K::Char('q') | K::Esc) {
            if self.view != View::Main {
                self.view = View::Main;
                self.scroll = 0;
                self.map = false;
                if matches!(self.filter, 5 | 6) {
                    self.rebuild(true)
                }
            } else if k == K::Esc {
                self.reset()
            } else {
                return true;
            }
            return false;
        }
        match k {
            K::Char('d' | 'D') => {
                self.p.red = !self.p.red;
                self.save = true
            }
            K::Char('?') => {
                self.view = View::Help;
                self.scroll = 0
            }
            K::Char('r') => self.pending = Some(Request::Refresh),
            K::Down | K::Char('j') => self.shift(1),
            K::Up | K::Char('k') => self.shift(-1),
            K::PageDown => self.shift(10),
            K::PageUp => self.shift(-10),
            K::Home => self.shift(-100000),
            K::End => self.shift(100000),
            K::Char('w') => {
                if let Some(id) = self.current().map(|r| r.id.clone()) {
                    if !self.p.saved.remove(&id) {
                        self.p.saved.insert(id);
                    }
                    self.save = true;
                    if self.filter == 5 && self.view == View::Main {
                        self.rebuild(true)
                    }
                }
            }
            K::Char('g' | 'm') => {
                self.map = k == K::Char('m');
                self.view = View::Plot;
                self.focus = 0
            }
            K::Char('t') => self.range = (self.range + 1) % 4,
            _ if self.view != View::Main => {}
            K::Tab | K::BackTab => self.focus = (self.focus + if k == K::Tab { 1 } else { 2 }) % 3,
            K::Char('a') => self.focus = if self.focus == 2 { 0 } else { 2 },
            K::Char('/') => {
                self.typing = true;
                self.focus = 0
            }
            K::Char('b') => {
                self.filter = 5;
                self.focus = 0;
                self.rebuild(false)
            }
            K::Char('n') => {
                self.reset();
                self.filter = 6;
                self.rebuild(false)
            }
            K::Char('f') | K::Right | K::Left => {
                self.filter = (self.filter + if k == K::Left { 6 } else { 1 }) % 7;
                self.focus = 0;
                self.rebuild(false)
            }
            K::Char('s') => {
                self.sort = (self.sort + 1) % 3;
                self.rebuild(false)
            }
            K::Char('c') => {
                self.charts = !self.charts;
                self.rebuild(false)
            }
            K::Char('x') => self.view = View::Activity,
            K::Enter => match self.focus {
                1 => self.focus = 0,
                2 => {
                    self.author = self.authors.get(self.ai).map(|x| x.0.clone());
                    self.focus = 0;
                    self.rebuild(false)
                }
                _ => self.read(),
            },
            _ => {}
        }
        false
    }
    fn mouse(&mut self, m: event::MouseEvent) {
        match m.kind {
            MouseEventKind::ScrollDown => self.shift(3),
            MouseEventKind::ScrollUp => self.shift(-3),
            MouseEventKind::Down(_) if self.view == View::Main => {
                let Some(i) = self
                    .rect
                    .iter()
                    .position(|r| r.contains((m.column, m.row).into()))
                else {
                    return;
                };
                let y = (m.row - self.rect[i].y) as usize;
                match i {
                    0 => {
                        self.focus = 0;
                        self.map = true;
                        self.view = View::Plot
                    }
                    1 if (1..=6).contains(&y) => {
                        self.cat = y - 1;
                        self.rebuild(false)
                    }
                    2 if self.parent().is_none_or(|p| p.plot.is_none()) => self.select_neighbor(y),
                    2 => {
                        self.map = false;
                        self.view = View::Plot
                    }
                    3 => self.read(),
                    4 if y > 0 => {
                        self.focus = 0;
                        let n = self.offset + y - 1;
                        if n == self.idx {
                            self.read()
                        } else if n < self.rows.len() {
                            self.idx = n
                        }
                    }
                    5 if y > 0 => {
                        self.focus = 2;
                        self.ai = (self
                            .ai
                            .saturating_sub((self.rect[5].height as usize).saturating_sub(2))
                            + y
                            - 1)
                        .min(self.authors.len().saturating_sub(1));
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
}
fn main() -> io::Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.iter().any(|x| {
        !matches!(
            x.as_str(),
            "--red" | "--offline" | "--normal" | "--no-intro"
        )
    }) {
        println!("skydex [--red | --normal] [--offline] [--no-intro]   ? for controls");
        return Ok(());
    }
    let db = sync::db();
    let offline = args.iter().any(|x| x == "--offline");
    let mut a = App {
        db: sync::load(&db),
        last: sync::read(&db, "last")
            .and_then(|s| s.parse().ok())
            .unwrap_or(0),
        state: if offline { "Offline" } else { "Syncing" }.into(),
        p: sync::read(&db, "prefs")
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default(),
        ..Default::default()
    };
    for arg in &args {
        if matches!(arg.as_str(), "--red" | "--normal") {
            a.p.red = arg == "--red";
            a.save = true
        }
    }
    a.rebuild(false);
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    let (send, recv) = std::sync::mpsc::channel();
    let (reads, read_rx) = tokio::sync::watch::channel(None);
    let (jobs, job_rx) = tokio::sync::watch::channel(None);
    let browser_tx = send.clone();
    let media_tx = send.clone();
    std::thread::spawn(move || media::worker(read_rx, job_rx, media_tx, offline));
    std::thread::spawn(move || sync::worker(db, rx, send, offline));
    let (save, writes) = std::sync::mpsc::channel::<String>();
    let writer = std::thread::spawn(move || {
        let db = sync::db();
        for prefs in writes {
            sync::write(&db, "prefs", &prefs)?;
        }
        Ok::<_, rusqlite::Error>(())
    });
    // Color conveys the selection and night mode must not fall back to bright white.
    crossterm::style::force_color_output(true);
    let indexed = std::env::var("TERM_PROGRAM").as_deref() == Ok("Apple_Terminal");
    let mut terminal = ratatui::init();
    let panic_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |event| {
        let _ = crossterm::execute!(io::stdout(), event::DisableMouseCapture);
        panic_hook(event);
    }));
    let res = (|| -> io::Result<()> {
        crossterm::execute!(io::stdout(), event::EnableMouseCapture)?;
        let mut last = Instant::now();
        let mut intro = (!args.iter().any(|arg| arg == "--no-intro")).then(Instant::now);
        let mut next = Duration::ZERO;
        let mut dirty = true;
        let mut shown = None;
        'run: loop {
            while let Ok(u) = recv.try_recv() {
                a.apply(u);
                dirty = true
            }
            if let Some(url) = a.browser_url.take() {
                let tx = browser_tx.clone();
                std::thread::spawn(move || {
                    use std::process::{Command, Stdio};
                    let launcher = if cfg!(target_os = "macos") {
                        "/usr/bin/open"
                    } else {
                        "xdg-open"
                    };
                    let result = Command::new(launcher)
                        .arg(url)
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .status();
                    if !result.is_ok_and(|s| s.success()) {
                        let _ = tx.send(Update::BrowserError);
                    }
                });
            }
            if a.save {
                let _ = save.send(serde_json::to_string(&a.p)?);
                a.save = false
            }
            if let Some(r) = a.pending.take() {
                let _ = tx.send(r);
            }
            if intro.is_some_and(|start| start.elapsed() >= ui::intro::DURATION) {
                intro = None;
                dirty = true;
            }
            if let Some(start) = intro {
                let elapsed = start.elapsed();
                if elapsed >= next {
                    terminal.draw(|f| {
                        ui::intro::draw(&mut a, f.buffer_mut(), elapsed);
                        if indexed {
                            ui::indexed_colors(f.buffer_mut())
                        }
                    })?;
                    next = ui::intro::next_frame(start.elapsed());
                }
            } else if dirty || last.elapsed() >= Duration::from_secs(1) {
                if a.view != View::Read {
                    a.open_slug = None;
                }
                reads.send_if_modified(|s| {
                    if *s != a.open_slug {
                        *s = a.open_slug.clone();
                        true
                    } else {
                        false
                    }
                });
                a.viewer.request = None;
                a.viewer.inline_area = None;
                terminal.draw(|f| {
                    a.draw(f.buffer_mut());
                    if indexed {
                        ui::indexed_colors(f.buffer_mut());
                    }
                })?;
                a.viewer.draw_inline(&mut io::stdout().lock(), &mut shown)?;
                if a.viewer.request != a.viewer.last {
                    a.viewer.last = a.viewer.request.take();
                    let _ = jobs.send(a.viewer.last.clone());
                }
                dirty = false;
                last = Instant::now()
            }
            let waiting = a.view == View::Read
                && (a
                    .open_slug
                    .as_ref()
                    .is_some_and(|slug| a.detail.as_ref().is_none_or(|(s, _)| s != slug))
                    || a.viewer.last.as_ref().is_some_and(|job| {
                        a.viewer.frame.as_ref().is_none_or(|(key, _)| job != key)
                    }));
            let timeout = match intro {
                Some(start) => next.saturating_sub(start.elapsed()),
                None => Duration::from_millis(if waiting { 10 } else { 100 }),
            };
            if !event::poll(timeout)? {
                continue;
            }
            // Collapse queued scroll and resize bursts into a single frame.
            for _ in 0..32 {
                match event::read()? {
                    Event::Key(k) if k.kind != event::KeyEventKind::Release => {
                        if k.modifiers.contains(KeyModifiers::CONTROL) && k.code == K::Char('c')
                            || (intro.take().is_none() && a.key(k.code))
                        {
                            break 'run;
                        }
                        dirty = true;
                    }
                    Event::Mouse(m) if !matches!(m.kind, MouseEventKind::Moved) => {
                        if intro.take().is_none() {
                            a.mouse(m);
                        }
                        dirty = true;
                    }
                    Event::Resize(..) => {
                        shown = None;
                        dirty = true;
                    }
                    _ => {}
                }
                if !event::poll(Duration::ZERO)? {
                    break;
                }
            }
        }
        Ok(())
    })();
    let _ = tx.send(Request::Stop);
    let _ = crossterm::execute!(io::stdout(), event::DisableMouseCapture);
    ratatui::restore();
    drop(save);
    if !matches!(writer.join(), Ok(Ok(()))) {
        return Err(io::Error::other("Could not save preferences"));
    }
    res
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::buffer::Buffer;
    fn app() -> App {
        let mut a = App {
            db: seed(),
            ..Default::default()
        };
        a.rebuild(false);
        a
    }
    #[test]
    fn sync_preserves_row_and_reader() {
        let mut a = app();
        a.idx = 12;
        a.offset = 7;
        let id = a.current().unwrap().id.clone();
        let mut d = a.db.clone();
        d.insert(
            "new".into(),
            Report {
                id: "new".into(),
                at: i64::MAX,
                ..Default::default()
            },
        );
        a.apply(Update::Sync(d.clone(), 1));
        assert_eq!(a.current().unwrap().id, id);
        assert_eq!(a.idx - a.offset, 5);
        a.key(K::Char('n'));
        assert_eq!(a.rows.len(), 1);
        a.read();
        a.apply(Update::Sync(d, 2));
        assert_eq!(a.current().unwrap().id, "new");
        assert!(a.p.unread.is_empty());
    }
    #[test]
    fn all_sizes_and_plots() {
        let mut a = app();
        a.key(K::Char('c'));
        assert_eq!(a.rows.len(), 42);
        for (w, h) in [(45, 12), (64, 20), (80, 24), (130, 43), (166, 58)] {
            for i in 0..a.rows.len() {
                a.idx = i;
                a.draw(&mut Buffer::empty(Rect::new(0, 0, w, h)));
            }
        }
    }
    #[test]
    fn red_only() {
        use ratatui::style::Color;
        let mut a = app();
        a.key(K::Char('d'));
        for v in [
            View::Main,
            View::Plot,
            View::Help,
            View::Read,
            View::Activity,
        ] {
            a.view = v;
            let mut b = Buffer::empty(Rect::new(0, 0, 112, 38));
            a.draw(&mut b);
            for c in b.content {
                assert!(matches!(c.fg, Color::Rgb(_, 0, 0)) && matches!(c.bg, Color::Rgb(_, 0, 0)))
            }
        }
    }
    #[test]
    fn followup_survives_refresh_and_returns_to_filtered_feed() {
        let mut a = app();
        a.filter = 2;
        a.rebuild(false);
        let update = a.current().unwrap().clone();
        assert_eq!(update.kind, "Follow-up");
        assert!(!a.rows.contains(&update.slug));
        a.key(K::Enter);
        a.apply(Update::Sync(a.db.clone(), 1));
        assert_eq!(a.current().unwrap().id, update.slug);
        assert_eq!(a.selected_update().unwrap().id, update.id);
        for (w, h) in [(80, 24), (125, 40), (271, 70)] {
            let mut b = Buffer::empty(Rect::new(0, 0, w, h));
            a.draw(&mut b);
            let text: String = b.content.iter().map(|c| c.symbol()).collect();
            assert!(text.contains("SELECTED FOLLOW-UP"));
        }
        a.key(K::Enter);
        assert_eq!(a.current().unwrap().id, update.id);
        a.key(K::Esc);
        assert_eq!(a.filter, 2);
        assert_eq!(a.current().unwrap().id, update.id);
    }
    #[test]
    fn previewing_parent_keeps_followup_unread_until_opened() {
        let mut a = app();
        let id = a
            .rows
            .iter()
            .find(|id| a.db[*id].kind == "Follow-up")
            .unwrap()
            .clone();
        let parent = a.db[&id].slug.clone();
        a.p.unread.insert(id.clone());
        a.key(K::Char('n'));
        a.key(K::Enter);
        assert_eq!(a.current().unwrap().id, parent);
        assert!(a.p.unread.contains(&id));
        a.apply(Update::Sync(a.db.clone(), 1));
        a.key(K::Esc);
        assert_eq!(a.current().unwrap().id, id);
        assert_eq!(a.p.unread.len(), 1);

        a.key(K::Enter);
        a.key(K::Enter);
        assert_eq!(a.current().unwrap().id, id);
        assert!(a.p.unread.is_empty());
        assert!(a.save);
        a.key(K::Esc);
        assert!(a.rows.is_empty());
    }

    #[test]
    fn open_selected_skydex_link() {
        let mut a = app();
        a.idx = a
            .rows
            .iter()
            .position(|id| a.db[id].kind == "Follow-up")
            .unwrap();
        let link = a.current().unwrap().link.clone();
        a.key(K::Char('o'));
        assert_eq!(a.browser_url.take(), Some(link.clone()));
        let parent = a.parent().unwrap().clone();
        a.read();
        assert_eq!(a.current().unwrap().id, parent.id);
        assert_eq!(a.selected_update().unwrap().link, link);
        a.key(K::Char('o'));
        assert_eq!(a.browser_url.take(), Some(parent.link));
        a.key(K::Enter);
        a.key(K::Char('o'));
        assert_eq!(a.browser_url.take(), Some(link));
        a.key(K::Enter);
        let related = a.related()[0].link.clone();
        a.key(K::Char('o'));
        assert_eq!(a.browser_url.take(), Some(related));
        a.typing = true;
        a.key(K::Char('o'));
        assert_eq!(a.query, "o");
        assert!(a.browser_url.is_none());
    }
    #[test]
    fn find_save_and_read() {
        let mut a = app();
        for c in "/gaia-blackout-420".chars() {
            a.key(K::Char(c));
        }
        a.key(K::Enter);
        a.key(K::Char('w'));
        a.reset();
        a.key(K::Char('b'));
        assert_eq!(a.rows.len(), 1);
        a.read();
        assert_eq!(a.parent().unwrap().slug, "gaia-blackout-420");
    }
    #[test]
    fn cache_and_malformed_pages() {
        let db = rusqlite::Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE cache(k TEXT PRIMARY KEY,v TEXT NOT NULL)")
            .unwrap();
        sync::write(&db, "data", "invalid").unwrap();
        assert_eq!(sync::load(&db).len(), 1086);
        assert!(index("not html").is_none());
        assert!(news("oops", &Catalog::new()).is_none());
    }

    #[test]
    fn sky_and_integrated_reader() {
        let mut a = app();
        a.key(K::Char('c'));
        let key = a.rows[0].clone();
        a.db.get_mut(&key).unwrap().coords = None;
        let mut missing = Buffer::empty(Rect::new(0, 0, 120, 40));
        a.draw(&mut missing);
        assert!(
            !missing
                .content
                .iter()
                .any(|c| c.symbol() == "+" && c.fg == ui::CY)
        );
        a.idx = a
            .rows
            .iter()
            .position(|id| a.db[id].coords.is_some())
            .unwrap();
        for (w, h) in [(64, 20), (80, 24), (124, 36), (271, 70)] {
            let mut b = Buffer::empty(Rect::new(0, 0, w, h));
            a.draw(&mut b);
            assert!(
                b.content
                    .iter()
                    .any(|c| c.symbol() == "+" && c.fg == ui::CY)
            );
            assert!(a.viewer.request.is_none());
            a.read();
            let slug = a.parent().unwrap().slug.clone();
            a.apply(Update::Detail(
                slug,
                serde_json::json!({"_viewer":{"ra":12,"dec":20,"fovArcsec":60}}),
            ));
            a.draw(&mut b);
            if media::mode().is_some() {
                let preview = a.viewer.request.as_ref().unwrap().dimensions;
                assert!(preview.width > 0 && preview.width < w / 2);
                a.key(K::Char('i'));
                a.draw(&mut b);
                assert!(a.viewer.request.is_some());
                a.key(K::Esc);
            } else {
                assert!(a.viewer.request.is_none());
                a.key(K::Char('i'));
                assert!(!a.viewer.full);
            }
            a.key(K::Right);
            assert_eq!(a.tab, 0);
            for key in ['i', '+', 'g', '+', 'g', '6', '6'] {
                a.key(K::Char(key));
                a.draw(&mut b);
            }
            a.key(K::Esc);
            a.viewer.request = None;
        }
    }
}
