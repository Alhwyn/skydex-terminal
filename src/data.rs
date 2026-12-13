use chrono::DateTime;
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use serde_json::Value as V;
use std::collections::HashMap;
pub const TOPICS: [&str; 6] = ["All", "Stars", "Compact", "Solar", "Galaxies", "Planets"];
#[derive(Clone, Serialize, Deserialize, Default)]
pub struct Report {
    pub id: String,
    pub slug: String,
    pub title: String,
    pub desc: String,
    pub by: String,
    pub at: i64,
    pub kind: String,
    pub cat: usize,
    pub coords: Option<(f64, f64)>,
    pub plot: Option<V>,
    pub link: String,
    pub count: usize,
}
pub type Catalog = HashMap<String, Report>;
pub fn clean(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}
fn txt(v: &V) -> String {
    clean(v.as_str().unwrap_or(""))
}
fn time(s: &str) -> i64 {
    DateTime::parse_from_rfc3339(s)
        .map(|t| t.timestamp())
        .unwrap_or(0)
}
fn finding(x: &V) -> Option<Report> {
    let slug = txt(&x["slug"]);
    if slug.is_empty()
        || !slug
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    {
        return None;
    }
    let cat = match x["topic"].as_str()? {
        "stars" => 1,
        "compact" => 2,
        "solar-system" => 3,
        "extragalactic" => 4,
        "exoplanets" => 5,
        _ => 0,
    };
    let at = time(x["postedAt"].as_str()?);
    if at == 0 {
        return None;
    }
    Some(Report {
        id: slug.clone(),
        title: txt(&x["name"]),
        by: txt(&x["discoverer"]),
        desc: txt(&x["shortDescription"]),
        at,
        cat,
        kind: "Finding".into(),
        coords: x["ra"].as_f64().zip(x["dec"].as_f64()),
        plot: x["plot"]["series"].is_array().then(|| x["plot"].clone()),
        link: format!("https://skydex.org/{slug}"),
        slug,
        count: x["followupCount"].as_u64().unwrap_or(0) as usize,
    })
}
fn note(slug: &str, cat: usize, id: &str, v: [String; 5]) -> Report {
    let [date, kind, by, title, desc] = v;
    Report {
        id: format!("{slug}#{id}"),
        slug: slug.into(),
        cat,
        title,
        desc,
        by,
        at: time(&date),
        kind: if kind == "correction" {
            "Correction"
        } else {
            "Follow-up"
        }
        .into(),
        link: format!("https://skydex.org/{slug}#followup-{id}"),
        ..Default::default()
    }
}
pub fn seed() -> Catalog {
    let v: V = serde_json::from_str(include_str!("../catalog.json")).unwrap();
    let rows: Vec<_> = v["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| finding(x).unwrap())
        .collect();
    let mut out = Catalog::new();
    for x in v["wire"].as_array().unwrap() {
        let parent = &rows[x[0].as_u64().unwrap() as usize];
        let url = txt(&x[6]);
        let id = url.split("#followup-").last().unwrap();
        let r = note(
            &parent.slug,
            parent.cat,
            id,
            [1, 2, 3, 4, 5].map(|i: usize| txt(&x[i])),
        );
        out.insert(r.id.clone(), r);
    }
    for r in rows {
        out.insert(r.id.clone(), r);
    }
    out
}
// Decode the public page's server-rendered data without evaluating any scripts.
pub fn list(page: &str, key: &str) -> Option<Vec<V>> {
    let mut s = String::new();
    for part in page.split("self.__next_f.push([1,").skip(1) {
        if let Some(Ok(chunk)) = serde_json::Deserializer::from_str(part)
            .into_iter::<String>()
            .next()
        {
            s.push_str(&chunk);
        }
    }
    let (_, tail) = s.split_once(key)?;
    serde_json::Deserializer::from_str(tail)
        .into_iter::<Vec<V>>()
        .next()?
        .ok()
}
pub fn index(page: &str) -> Option<Vec<Report>> {
    let rows = list(page, "\"findings\":")?;
    let records = rows.iter().filter_map(finding).collect::<Vec<_>>();
    (!records.is_empty() && records.len() == rows.len()).then_some(records)
}
pub fn news(page: &str, base: &Catalog) -> Option<Vec<Report>> {
    let mut out = vec![];
    for x in list(page, "\"recentFollowups\":")? {
        let slug = txt(&x["parentSlug"]);
        let id = txt(&x["id"]);
        if id.is_empty() || slug.is_empty() {
            return None;
        }
        out.push(note(
            &slug,
            base.get(&slug).map_or(0, |r| r.cat),
            &id,
            ["postedAt", "kind", "author", "title", "summary"].map(|k| txt(&x[k])),
        ));
    }
    let html = Html::parse_document(page);
    for a in html.select(&Selector::parse("article.skx-news-card").unwrap()) {
        let node = |s: &str| a.select(&Selector::parse(s).unwrap()).next();
        let text = |s: &str| {
            node(s)
                .map(|n| clean(&n.text().collect::<String>()))
                .unwrap_or_default()
        };
        let link = node(".skx-news-card-title")?.attr("href")?.to_owned();
        let at = time(&format!("{}T00:00:00Z", node("time")?.attr("datetime")?));
        out.push(Report {
            id: link.clone(),
            title: text(".skx-news-card-title"),
            by: text(".skx-news-outlet"),
            desc: text(".skx-news-card-summary"),
            at,
            kind: "Press".into(),
            link,
            ..Default::default()
        });
    }
    Some(out)
}
pub fn followups(x: &V, parent: &Report) -> Option<Vec<Report>> {
    let mut out = vec![];
    for f in x["followups"].as_array()? {
        if f["withdrawn"] == true {
            continue;
        }
        out.push(note(
            &parent.slug,
            parent.cat,
            f["id"].as_str()?,
            ["posted_at", "kind", "author", "title", "summary"].map(|k| txt(&f[k])),
        ))
    }
    Some(out)
}
