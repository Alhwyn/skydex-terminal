use crate::{Rect, Update, data::list, sync};
use image::{DynamicImage, ImageReader};
use ratatui_image::{
    Resize,
    picker::{Picker, ProtocolType},
    protocol::Protocol,
};
use reqwest::Client;
use rusqlite::{Connection, params};
use serde_json::Value as V;
use std::{io::Cursor, sync::mpsc::Sender, time::Duration};
use tokio::sync::watch;
#[derive(Default, Clone, PartialEq, Debug)]
pub struct Job {
    pub url: String,
    pub dimensions: Rect,
    pub red: bool,
    pub zoom: u8,
    pub x: i16,
    pub y: i16,
}
#[derive(Default)]
pub struct Viewer {
    pub inline_area: Option<Rect>,
    pub request: Option<Job>,
    pub last: Option<Job>,
    pub frame: Option<(Job, Option<Protocol>)>,
    pub index: usize,
    pub zoom: u8,
    pub x: i16,
    pub y: i16,
    pub full: bool,
    pub graph: bool,
}
impl Viewer {
    // Keep OSC image payloads out of Ratatui's character-width and diff passes.
    pub fn draw_inline(
        &self,
        out: &mut impl std::io::Write,
        shown: &mut Option<(Job, Rect)>,
    ) -> std::io::Result<()> {
        let (Some(area), Some((job, Some(Protocol::ITerm2(image))))) =
            (self.inline_area, self.frame.as_ref())
        else {
            *shown = None;
            return Ok(());
        };
        if shown
            .as_ref()
            .is_some_and(|(prev, rect)| prev == job && *rect == area)
        {
            return Ok(());
        }
        use crossterm::cursor::{MoveTo, RestorePosition, SavePosition};
        crossterm::queue!(out, SavePosition, MoveTo(area.x, area.y))?;
        out.write_all(image.data.as_bytes())?;
        crossterm::queue!(out, RestorePosition)?;
        out.flush()?;
        *shown = Some((job.clone(), area));
        Ok(())
    }
    pub fn reset(&mut self) {
        self.zoom = 0;
        self.x = 0;
        self.y = 0
    }
    pub fn action(&mut self, k: crate::K) -> bool {
        use crate::K::*;
        let step = 64;
        match k {
            Char('i' | 'I') if mode().is_some() => {
                self.full = !self.full;
                self.graph = false;
                self.reset()
            }
            Char('g' | 'G') => {
                self.graph = !self.graph;
                self.full = false;
                self.reset()
            }
            Esc | Char('q') if self.full || self.graph => {
                self.full = false;
                self.graph = false;
                self.reset()
            }
            Char('0') => self.reset(),
            Char('+' | '=') => self.zoom = (self.zoom + 1).min(5),
            Char('-') => {
                self.zoom = self.zoom.saturating_sub(1);
                if self.zoom == 0 {
                    self.reset()
                }
            }
            Char('[') | Left if !self.graph && mode().is_some() => {
                self.index = self.index.wrapping_sub(1);
                self.reset()
            }
            Char(']') | Right if !self.graph && mode().is_some() => {
                self.index = self.index.wrapping_add(1);
                self.reset()
            }
            Char('h') | Left if self.zoom > 0 => self.x = (self.x - step).max(-256),
            Char('l') | Right if self.zoom > 0 => self.x = (self.x + step).min(256),
            Char('k') | Up if self.zoom > 0 => self.y = (self.y - step).max(-256),
            Char('j') | Down if self.zoom > 0 => self.y = (self.y + step).min(256),
            _ => return false,
        }
        true
    }
}
pub fn figures(v: &V, follow: Option<&V>) -> Vec<(String, String)> {
    let mut assets = Vec::new();
    let mut add = |url: &V, label: &V| {
        if let Some(u) = url.as_str().filter(|s| allowed(s)) {
            let caption = label
                .as_str()
                .filter(|l| !l.starts_with('$'))
                .unwrap_or("Published figure");
            assets.push((u.into(), crate::clean(caption)))
        }
    };
    if let Some(f) = follow {
        for item in f["figures"].as_array().into_iter().flatten() {
            add(&item["url"], &item["caption"])
        }
    } else {
        let p = &v["_viewer"];
        add(&p["figureUrl"], &p["figureCaption"]);
        for item in p["cutoutFrames"].as_array().into_iter().flatten() {
            add(&item["url"], &item["label"])
        }
        add(&p["cutoutImage"], &p["cutoutImageLabel"]);
        if assets.is_empty()
            && let (Some(ra), Some(dec), Some(fov)) =
                (p["ra"].as_f64(), p["dec"].as_f64(), p["fovArcsec"].as_f64())
        {
            let survey = p["cutoutSurvey"]
                .as_str()
                .filter(|s| s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
                .unwrap_or("auto");
            assets.push((
                format!(
                    "https://skydex.org/api/cutout?ra={ra}&dec={dec}&fov={fov}&survey={survey}"
                ),
                format!("Archival sky plate · {fov}″ field"),
            ));
        }
    }
    assets
}
fn allowed(url: &str) -> bool {
    url.starts_with("https://skydex.org/api/cutout?")
        || url.starts_with("https://raw.githubusercontent.com/macrogrants/skydex/main/findings/")
}
pub fn mode() -> Option<ProtocolType> {
    detect(|key| std::env::var(key).unwrap_or_default())
}

fn detect(env: impl Fn(&str) -> String) -> Option<ProtocolType> {
    let term = env("TERM");
    let program = env("TERM_PROGRAM");
    if program == "Apple_Terminal"
        || !env("TMUX").is_empty()
        || term.starts_with("screen")
        || term.starts_with("tmux")
    {
        return None;
    }
    match env("SKYDEX_GRAPHICS").as_str() {
        "off" | "blocks" => None,
        "iterm2" => Some(ProtocolType::Iterm2),
        "kitty" => Some(ProtocolType::Kitty),
        "sixel" => Some(ProtocolType::Sixel),
        _ if matches!(program.as_str(), "iTerm.app" | "WezTerm") => Some(ProtocolType::Iterm2),
        _ if !env("KITTY_WINDOW_ID").is_empty()
            || term.contains("kitty")
            || program == "ghostty" =>
        {
            Some(ProtocolType::Kitty)
        }
        _ if term.contains("sixel") || program == "mintty" => Some(ProtocolType::Sixel),
        _ => None,
    }
}
#[allow(deprecated)] // Avoid querying stdin concurrently with crossterm.
fn pick(protocol: ProtocolType) -> Picker {
    let size = crossterm::terminal::window_size()
        .ok()
        .and_then(|s| {
            Some((
                s.width.checked_div(s.columns)?,
                s.height.checked_div(s.rows)?,
            ))
        })
        .filter(|(w, h)| *w > 0 && *h > 0)
        .unwrap_or((8, 16));
    let mut p = Picker::from_fontsize(size);
    p.set_protocol_type(protocol);
    p
}
// Let iTerm2 scale the full-resolution PNG to a rectangle specified in cells.
// The library defaults to pixel dimensions, which can overflow a small pane.
fn inline_image(img: DynamicImage, mut area: Rect, font: (u16, u16)) -> Option<Protocol> {
    use ratatui_image::protocol::iterm2::Iterm2;
    let ratio =
        f64::from(img.width()) * f64::from(font.1) / (f64::from(img.height()) * f64::from(font.0));
    area.width = area
        .width
        .min((f64::from(area.height) * ratio).round() as u16)
        .max(1);
    area.height = area
        .height
        .min((f64::from(area.width) / ratio).round() as u16)
        .max(1);
    let pixels = format!("width={}px;height={}px;", img.width(), img.height());
    let cells = format!(
        "width={};height={};preserveAspectRatio=1;",
        area.width, area.height
    );
    let mut proto = Iterm2::new(img, area, false).ok()?;
    let start = proto.data.find(&pixels)?;
    proto
        .data
        .replace_range(start..start + pixels.len(), &cells);
    Some(Protocol::ITerm2(proto))
}
fn render(bytes: Vec<u8>, j: Job, protocol: ProtocolType) -> Option<Protocol> {
    let mut img = if j.url.ends_with(".svg") {
        let mut opt = resvg::usvg::Options::default();
        opt.image_href_resolver.resolve_string = Box::new(|_, _| None);
        opt.fontdb_mut().load_system_fonts();
        let tree = resvg::usvg::Tree::from_data(&bytes, &opt).ok()?;
        let scale = (1800. / tree.size().width().max(tree.size().height())).min(3.);
        let size = tree.size().to_int_size().scale_by(scale)?;
        let mut p = resvg::tiny_skia::Pixmap::new(size.width(), size.height())?;
        resvg::render(
            &tree,
            resvg::tiny_skia::Transform::from_scale(scale, scale),
            &mut p.as_mut(),
        );
        DynamicImage::ImageRgba8(image::RgbaImage::from_raw(
            size.width(),
            size.height(),
            p.take(),
        )?)
    } else {
        let mut reader = ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .ok()?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(8192);
        limits.max_image_height = Some(8192);
        limits.max_alloc = Some(96 << 20);
        reader.limits(limits);
        reader.decode().ok()?
    };
    if j.zoom > 0 {
        let crop = |len: u32, offset: i16| {
            let size = (len >> j.zoom).max(1);
            ((len - size) * (offset + 256) as u32 / 512, size)
        };
        let (x, w) = crop(img.width(), j.x);
        let (y, h) = crop(img.height(), j.y);
        img = img.crop_imm(x, y, w, h);
    }
    if j.red {
        let mut buf = img.into_rgba8();
        for p in buf.pixels_mut() {
            let [r, g, b, a] = p.0;
            let lum = (54 * r as u32 + 183 * g as u32 + 19 * b as u32) * a as u32 / (256 * 255);
            p.0 = [lum.min(200) as u8, 0, 0, 255]
        }
        img = DynamicImage::ImageRgba8(buf);
    }
    let mut p = pick(protocol);
    if p.protocol_type() == ProtocolType::Iterm2 {
        return inline_image(img, j.dimensions, p.font_size());
    }
    p.set_background_color([0, 0, 0, 255]);
    p.new_protocol(
        img,
        j.dimensions,
        Resize::Scale(Some(image::imageops::FilterType::Lanczos3)),
    )
    .ok()
}
async fn image(c: &Client, db: &Connection, j: &Job, offline: bool) -> Option<Protocol> {
    let protocol = mode()?;
    if !allowed(&j.url) {
        return None;
    }
    let hit = db
        .query_row("SELECT data FROM figures WHERE url=?", [&j.url], |r| {
            r.get::<_, Vec<u8>>(0)
        })
        .ok();
    let bytes = if let Some(v) = hit {
        let _ = db.execute("UPDATE figures SET used=unixepoch() WHERE url=?", [&j.url]);
        v
    } else {
        if offline {
            return None;
        }
        let mut response = c.get(&j.url).send().await.ok()?.error_for_status().ok()?;
        let mut v = vec![];
        while let Some(part) = response.chunk().await.ok()? {
            if v.len() + part.len() > 12 << 20 {
                return None;
            }
            v.extend_from_slice(&part)
        }
        let _ = db.execute(
            "INSERT OR REPLACE INTO figures VALUES(?,?,unixepoch())",
            params![j.url, v],
        );
        let _=db.execute("DELETE FROM figures WHERE url IN (SELECT url FROM (SELECT url,sum(length(data)) OVER (ORDER BY used DESC,rowid DESC) AS bytes FROM figures) WHERE bytes>268435456)",[]);
        v
    };
    let job = j.clone();
    let result = tokio::task::spawn_blocking(move || render(bytes, job, protocol))
        .await
        .ok()
        .flatten();
    if result.is_none() {
        let _ = db.execute("DELETE FROM figures WHERE url=?", [&j.url]);
    }
    result
}
async fn load(c: &Client, db: &Connection, slug: String, offline: bool, tx: &Sender<Update>) {
    let key = format!("read/{slug}");
    let cached = sync::read(db, &key).and_then(|s| serde_json::from_str::<V>(&s).ok());
    if let Some(v) = &cached {
        let _ = tx.send(Update::Detail(slug.clone(), v.clone()));
    }
    let mut v = cached.unwrap_or_default();
    if !offline {
        let get = |path: String| async move {
            c.get(format!("https://skydex.org/{path}"))
                .send()
                .await
                .ok()?
                .error_for_status()
                .ok()?
                .text()
                .await
                .ok()
        };
        let (json, html) = tokio::join!(get(format!("{slug}.json")), get(slug.clone()));
        if let Some(mut fresh) = json
            .and_then(|s| serde_json::from_str::<V>(&s).ok())
            .filter(|d| d["id"] == slug)
        {
            for k in ["_viewer", "_notes"] {
                fresh[k] = v[k].take()
            }
            v = fresh
        }
        if let Some(s) = html
            && let Some(row) = list(&s, "\"findings\":")
                .and_then(|rows| rows.into_iter().find(|r| r["slug"] == slug))
        {
            if v.is_null() {
                v = serde_json::json!({"id":slug});
            }
            v["_viewer"] = row;
            v["_notes"] = V::Array(list(&s, "\"followups\":").unwrap_or_default());
        }
        if !v.is_null() {
            let _ = sync::write(db, &key, &v.to_string());
        }
    }
    let _ = tx.send(Update::Detail(slug, v));
}
pub fn worker(
    mut reads: watch::Receiver<Option<String>>,
    mut jobs: watch::Receiver<Option<Job>>,
    tx: Sender<Update>,
    offline: bool,
) {
    let db = sync::db();
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS figures(url TEXT PRIMARY KEY,data BLOB,used INTEGER)",
    )
    .unwrap();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(3)
        .build()
        .unwrap();
    runtime.block_on(async {
        let c = Client::builder()
            .timeout(Duration::from_secs(9))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap();
        let reports = async {
            while reads.changed().await.is_ok() {
                let slug = reads.borrow_and_update().clone();
                if let Some(slug) = slug {
                    tokio::select! {
                        _ = load(&c,&db,slug,offline,&tx) => {},
                        changed = reads.changed() => {
                            if changed.is_err(){break}
                            reads.mark_changed();
                        }
                    }
                }
            }
        };
        let images = async {
            while jobs.changed().await.is_ok() {
                let j = jobs.borrow_and_update().clone();
                if let Some(j) = j {
                    tokio::select! {
                        img = image(&c,&db,&j,offline) => {
                            let _=tx.send(Update::Frame(j,Box::new(img)));
                        },
                        changed = jobs.changed() => {
                            if changed.is_err(){break}
                            jobs.mark_changed();
                        }
                    }
                }
            }
        };
        tokio::join!(reports, images);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn assets_are_scoped_to_the_selected_report() {
        let v = json!({"_viewer":{"ra":90.0,"dec":-20.0,"fovArcsec":60}});
        let note = json!({"figures":[{"url":"https://example.com/bad"},{"url":"https://raw.githubusercontent.com/macrogrants/skydex/main/findings/a/img.png","caption":"Follow-up"}]});
        assert_eq!(figures(&v, Some(&note)).len(), 1);
        assert_eq!(figures(&v, Some(&note))[0].1, "Follow-up");
        assert_eq!(
            figures(&v, None)[0].0,
            "https://skydex.org/api/cutout?ra=90&dec=-20&fov=60&survey=auto"
        );
        assert!(figures(&v, Some(&V::Null)).is_empty());
    }
    #[test]
    fn no_character_image_fallback() {
        for (program, term, expected) in [
            ("Apple_Terminal", "xterm-256color", None),
            ("", "xterm-256color", None),
            ("iTerm.app", "tmux-256color", None),
            ("iTerm.app", "xterm-256color", Some(ProtocolType::Iterm2)),
            ("ghostty", "xterm-ghostty", Some(ProtocolType::Kitty)),
        ] {
            assert_eq!(
                detect(|key| match key {
                    "TERM_PROGRAM" => program,
                    "TERM" => term,
                    _ => "",
                }
                .into()),
                expected
            );
        }
    }
    #[test]
    fn inline_image_only_repaints_when_needed() {
        let area = Rect::new(2, 3, 12, 4);
        let protocol = inline_image(DynamicImage::new_rgb8(60, 40), area, (8, 16)).unwrap();
        let mut viewer = Viewer {
            inline_area: Some(area),
            frame: Some((Job::default(), Some(protocol))),
            ..Default::default()
        };
        let mut shown = None;
        let mut bytes = Vec::new();
        viewer.draw_inline(&mut bytes, &mut shown).unwrap();
        assert!(String::from_utf8_lossy(&bytes).contains("1337;File="));
        bytes.clear();
        viewer.draw_inline(&mut bytes, &mut shown).unwrap();
        assert!(bytes.is_empty());
        viewer.inline_area = None;
        viewer.draw_inline(&mut bytes, &mut shown).unwrap();
        assert!(shown.is_none());
        viewer.inline_area = Some(area);
        viewer.draw_inline(&mut bytes, &mut shown).unwrap();
        assert!(!bytes.is_empty());
    }
    #[test]
    fn iterm_preserves_pixels_and_fits_cells() {
        let img = DynamicImage::new_rgb8(1200, 600);
        let Some(Protocol::ITerm2(proto)) = inline_image(img, Rect::new(0, 0, 80, 30), (8, 16))
        else {
            panic!()
        };
        assert_eq!(proto.area, Rect::new(0, 0, 80, 20));
        assert!(
            proto
                .data
                .contains("width=80;height=20;preserveAspectRatio=1;")
        );
        assert!(proto.data.contains("iVBORw0KGgo"));
    }
    #[test]
    fn decode_and_zoom() {
        let mut j = Job {
            dimensions: Rect::new(0, 0, 30, 12),
            zoom: 1,
            red: true,
            ..Default::default()
        };
        assert!(render(vec![1, 2, 3], j.clone(), ProtocolType::Iterm2).is_none());
        for format in [
            image::ImageFormat::Png,
            image::ImageFormat::Jpeg,
            image::ImageFormat::WebP,
        ] {
            let mut data = Cursor::new(Vec::new());
            DynamicImage::new_rgb8(60, 40)
                .write_to(&mut data, format)
                .unwrap();
            assert!(matches!(
                render(data.into_inner(), j.clone(), ProtocolType::Iterm2),
                Some(Protocol::ITerm2(_))
            ));
        }
        j.url = "test.svg".into();
        assert!(render(br#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="20"><rect width="10" height="20" fill="red"/></svg>"#.to_vec(),j,ProtocolType::Iterm2).is_some());
    }
}
