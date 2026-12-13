use crate::data::*;
use reqwest::{
    Client,
    header::{ETAG, IF_NONE_MATCH},
};
use rusqlite::Connection;
use serde_json::Value;
use std::{collections::HashMap, sync::mpsc::Sender, time::Duration};
use tokio::sync::mpsc::UnboundedReceiver;
pub enum Request {
    Refresh,
    Read(String),

    Stop,
}
pub enum Update {
    Sync(Catalog, i64),
    Checked(i64),
    Fail(String),
    Detail(String, Value),
}
pub fn db() -> Connection {
    let path = std::env::var_os("SKYDEX_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            directories::ProjectDirs::from("org", "skydex", "skydex-terminal")
                .unwrap()
                .data_local_dir()
                .into()
        });
    std::fs::create_dir_all(&path).expect("create Skydex data directory");
    let db = Connection::open(path.join("terminal.sqlite")).expect("open cache");
    db.execute_batch("CREATE TABLE IF NOT EXISTS cache(k TEXT PRIMARY KEY,v TEXT NOT NULL);")
        .unwrap();
    db
}
pub fn read(db: &Connection, key: &str) -> Option<String> {
    db.query_row("SELECT v FROM cache WHERE k=?", [key], |r| r.get(0))
        .ok()
}
pub fn write(db: &Connection, k: &str, v: &str) -> rusqlite::Result<usize> {
    db.execute("INSERT OR REPLACE INTO cache VALUES(?,?)", [k, v])
}
pub fn load(db: &Connection) -> Catalog {
    read(db, "data")
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(seed)
}
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
async fn page(c: &Client, path: &str, etag: &str) -> Result<Option<(String, String)>> {
    let mut req = c.get(format!("https://skydex.org/{path}"));
    if !etag.is_empty() {
        req = req.header(IF_NONE_MATCH, etag);
    }
    let response = req.send().await?.error_for_status()?;
    if response.status() == 304 {
        return Ok(None);
    }
    let tag = response
        .headers()
        .get(ETAG)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_owned();
    Ok(Some((tag, response.text().await?)))
}
async fn refresh(c: &Client, db: &mut Connection, base: &mut Catalog) -> Result<Update> {
    let tag = read(db, "index-tag").unwrap_or_default();
    let nt = read(db, "news-tag").unwrap_or_default();
    let (main, news_page) = tokio::try_join!(page(c, "", &tag), page(c, "news", &nt))?;
    let now = chrono::Utc::now().timestamp();
    if main.is_none() && news_page.is_none() {
        write(db, "last", &now.to_string())?;
        return Ok(Update::Checked(now));
    }
    let mut next = base.clone();
    let tx = db.transaction()?;
    if let Some((tag, html)) = main {
        let records = index(&html).ok_or("index format")?;
        if records.len() * 2 < base.values().filter(|r| r.kind == "Finding").count() {
            return Err("incomplete index".into());
        }
        next.retain(|_, r| r.kind != "Finding");
        for mut r in records {
            if r.plot.is_none() {
                r.plot = base.get(&r.id).and_then(|old| old.plot.clone())
            }
            next.insert(r.id.clone(), r);
        }
        write(&tx, "index-tag", &tag)?;
    }
    if let Some((tag, html)) = news_page {
        for r in news(&html, &next).ok_or("news format")? {
            next.insert(r.id.clone(), r);
        }
        write(&tx, "news-tag", &tag)?;
    }
    let ids: std::collections::HashSet<_> = next
        .values()
        .filter(|r| r.kind == "Finding")
        .map(|r| r.id.clone())
        .collect();
    next.retain(|_, r| r.slug.is_empty() || ids.contains(&r.slug));
    write(&tx, "last", &now.to_string())?;
    write(&tx, "data", &serde_json::to_string(&next)?)?;
    tx.commit()?;
    *base = next;
    Ok(Update::Sync(base.clone(), now))
}
async fn detail(c: &Client, slug: &str) -> Result<Value> {
    let (_, body) = page(c, &format!("{slug}.json"), "").await?.ok_or("empty")?;
    let v: Value = serde_json::from_str(&body)?;
    if v["id"] != slug {
        return Err("wrong id".into());
    }
    Ok(v)
}
pub fn worker(db: Connection, rx: UnboundedReceiver<Request>, tx: Sender<Update>, offline: bool) {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(run(db, rx, tx, offline));
}
async fn run(
    mut db: Connection,
    mut rx: UnboundedReceiver<Request>,
    tx: Sender<Update>,
    offline: bool,
) {
    let mut base = load(&db);
    let c = Client::builder()
        .timeout(Duration::from_secs(9))
        .user_agent("skydex-terminal/0.1")
        .build()
        .unwrap();
    let mut due = tokio::time::Instant::now();
    let mut retry = 15;
    let mut queue = Vec::new();
    enum Task {
        Command(Option<Request>),
        Poll,
        Backfill,
    }
    loop {
        let task = tokio::select! {
        biased;
        msg=rx.recv()=>Task::Command(msg),
        _=tokio::time::sleep_until(due),if !offline=>Task::Poll,
        _=tokio::time::sleep(Duration::from_millis(350)),if !queue.is_empty()=>Task::Backfill,
        };
        match task {
            Task::Command(None | Some(Request::Stop)) => break,
            Task::Command(Some(Request::Refresh)) => due = tokio::time::Instant::now(),
            Task::Command(Some(Request::Read(slug))) => {
                let key = format!("read/{slug}");
                let cached = read(&db, &key).and_then(|s| serde_json::from_str::<Value>(&s).ok());
                if let Some(v) = cached.as_ref() {
                    let _ = tx.send(Update::Detail(slug.clone(), v.clone()));
                }
                if !offline
                    && base.contains_key(&slug)
                    && let Ok(v) = detail(&c, &slug).await
                {
                    let _ = write(&db, &key, &v.to_string());
                    let _ = tx.send(Update::Detail(slug, v));
                } else if cached.is_none() {
                    let _ = tx.send(Update::Detail(slug, Value::Null));
                }
            }
            Task::Poll => {
                let (update, secs) = match refresh(&c, &mut db, &mut base).await {
                    Ok(u) => {
                        retry = 15;
                        let mut counts = HashMap::new();
                        for r in base.values().filter(|r| r.id != r.slug) {
                            *counts.entry(&r.slug).or_insert(0) += 1;
                        }
                        queue = base
                            .values()
                            .filter(|r| {
                                r.kind == "Finding" && r.count != *counts.get(&r.slug).unwrap_or(&0)
                            })
                            .map(|r| r.slug.clone())
                            .collect();
                        (u, 60)
                    }
                    Err(e) => {
                        let wait = retry;
                        retry = (retry * 2).min(300);
                        (
                            Update::Fail(format!(
                                "{} · retry {wait}s",
                                if e.is::<reqwest::Error>() {
                                    "Offline"
                                } else {
                                    "Sync error"
                                }
                            )),
                            wait,
                        )
                    }
                };
                due = tokio::time::Instant::now() + Duration::from_secs(secs);
                if tx.send(update).is_err() {
                    break;
                }
            }
            Task::Backfill => {
                let slug = queue.pop().unwrap();
                if let Ok(v) = detail(&c, &slug).await
                    && let Some(rows) = followups(&v, &base[&slug])
                {
                    base.retain(|_, r| r.slug != slug || r.id == slug);
                    for r in rows {
                        base.insert(r.id.clone(), r);
                    }
                    if write(&db, "data", &serde_json::to_string(&base).unwrap()).is_err() {
                        let _ = tx.send(Update::Fail("Cache write failed".into()));
                        continue;
                    }
                    let _ = tx.send(Update::Sync(
                        base.clone(),
                        read(&db, "last").and_then(|s| s.parse().ok()).unwrap_or(0),
                    ));
                }
            }
        }
    }
}
