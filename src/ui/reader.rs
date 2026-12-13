use super::*;
mod table;
use ratatui::text::Span;
use ratatui_image::Image;
type Lines = Vec<Line<'static>>;
fn heading(lines: &mut Lines, label: &str) {
    if !lines.is_empty() {
        lines.push(Line::default())
    }
    lines.push(Line::styled(label.to_uppercase(), CY));
}
fn value(lines: &mut Lines, k: &str, v: &Value) {
    if let Some(s) = v.as_str().filter(|s| !s.is_empty()) {
        lines.push(Line::from(vec![
            Span::styled(format!("{:<18} ", clean(k).replace('_', " ")), C[1]),
            Span::styled(clean(s), FG),
        ]))
    }
}
fn field(lines: &mut Lines, k: &str, v: &Value) {
    if let Some(s) = v.as_str().filter(|s| !s.is_empty()) {
        heading(lines, k);
        lines.push(Line::from(clean(s)))
    }
}
fn column(lines: Lines, r: Rect, b: &mut Buffer, scroll: u16) -> u16 {
    let p = Paragraph::new(lines).wrap(Wrap { trim: true });
    let limit = p
        .line_count(r.width)
        .saturating_sub(r.height as usize)
        .min(65535) as u16;
    p.scroll((scroll.min(limit), 0)).render(r, b);
    limit
}
fn render_image(
    view: &mut media::Viewer,
    b: &mut Buffer,
    r: Rect,
    assets: &[(String, String)],
    red: bool,
    original: bool,
) {
    if assets.is_empty() {
        put(b, r, 0, "No published image available", DIM);
        return;
    }
    view.index = if view.index == usize::MAX {
        assets.len() - 1
    } else {
        view.index % assets.len()
    };
    let (url, label) = &assets[view.index];
    let caption = format!(
        "{} {}/{}  {}",
        if original { "Parent" } else { "Figure" },
        view.index + 1,
        assets.len(),
        label
    );
    let cap = if view.full { (r.height / 4).min(5) } else { 2 };
    let dst = Rect {
        height: r.height - cap,
        ..r
    };
    let j = media::Job {
        url: url.clone(),
        dimensions: Rect::new(0, 0, dst.width, dst.height),
        red,
        zoom: view.zoom,
        x: view.x,
        y: view.y,
    };
    view.request = Some(j.clone());
    match view.frame.as_ref().filter(|(key, _)| *key == j) {
        Some((_, Some(proto))) => {
            let size = proto.area();
            let target = Rect {
                x: dst.x + dst.width.saturating_sub(size.width) / 2,
                y: dst.y + dst.height.saturating_sub(size.height) / 2,
                ..size
            }
            .intersection(dst);
            match proto {
                ratatui_image::protocol::Protocol::ITerm2(_) => {
                    view.inline_area = Some(target);
                    for y in target.top()..target.bottom() {
                        for x in target.left()..target.right() {
                            b[(x, y)].set_skip(true);
                        }
                    }
                }
                p => Image::new(p).render(target, b),
            }
        }
        Some((_, None)) => put(b, dst, 0, "Image unavailable · see source", DIM),
        None => put(b, dst, 0, "Loading image…", DIM),
    }
    Paragraph::new(caption)
        .wrap(Wrap { trim: true })
        .style(DIM)
        .render(
            Rect {
                y: dst.bottom(),
                height: cap,
                ..r
            },
            b,
        );
}
// Count the whole thread, including an open follow-up but excluding the finding.
fn thread_status(
    current: &Report,
    parent: &Report,
    related: &[&Report],
    highlighted: bool,
) -> String {
    if parent.slug.is_empty() {
        return String::new();
    }
    let mut notes = 0;
    let mut corrections = 0;
    for r in related.iter().copied().chain(std::iter::once(current)) {
        match r.kind.as_str() {
            "Follow-up" => notes += 1,
            "Correction" => corrections += 1,
            _ => {}
        }
    }
    let mut status = if parent.count > notes + corrections {
        format!(
            " · {} update{} · o Skydex",
            parent.count,
            if parent.count == 1 { "" } else { "s" }
        )
    } else {
        let mut counts = format!(" · {notes} follow-up{}", if notes == 1 { "" } else { "s" });
        if corrections > 0 {
            counts.push_str(&format!(
                " · {corrections} correction{}",
                if corrections == 1 { "" } else { "s" }
            ))
        }
        counts
    };
    if !related.is_empty() {
        status.push_str(if highlighted {
            " · Enter follow-up"
        } else {
            " · Enter related"
        })
    }
    status
}

impl App {
    pub(crate) fn related(&self) -> Vec<&Report> {
        let mut v: Vec<_> = self
            .db
            .values()
            .filter(|f| {
                self.current()
                    .is_some_and(|r| !r.slug.is_empty() && f.slug == r.slug && f.id != r.id)
            })
            .collect();
        v.sort_by_key(|r| std::cmp::Reverse(r.at));
        v
    }
    pub(crate) fn open_related(&mut self) {
        if let Some(r) = self.related().get(self.scroll as usize) {
            self.read_report(r.id.clone());
        }
    }
    pub(super) fn report(&mut self, b: &mut Buffer, area: Rect) {
        let Some(d) = self.current() else {
            put(b, area, 0, "Record no longer indexed · Esc", DIM);
            return;
        };
        let p = self.parent().unwrap();
        let v = self
            .detail
            .as_ref()
            .filter(|(slug, _)| slug == &p.slug)
            .map(|(_, v)| v)
            .unwrap_or(&Value::Null);
        let id = d.id.split_once('#').map(|(_, s)| s);
        let find = |key: &str| {
            v[key]
                .as_array()
                .and_then(|rows| rows.iter().find(|r| r["id"].as_str() == id))
        };
        let follow = find("followups");
        let source = if id.is_some() {
            follow.unwrap_or(&Value::Null)
        } else {
            v
        };
        if self.tab == 5 {
            let r = panel(b, area, "Raw JSON · 6 return", true);
            let mut raw = v.clone();
            if let Some(obj) = raw.as_object_mut() {
                obj.remove("_viewer");
                obj.remove("_notes");
            }
            let raw = if raw.is_null() {
                serde_json::to_string_pretty(d)
            } else {
                serde_json::to_string_pretty(&raw)
            }
            .unwrap_or_default();
            let lines = raw.lines().map(|s| Line::from(s.to_owned())).collect();
            self.scroll = self.scroll.min(column(lines, r, b, self.scroll));
            return;
        }
        let related = self.related();
        if self.tab == 3 {
            let r = panel(b, area, "Related reports · Enter opens · Esc back", true);
            let start = start_row(self.scroll, r.height);
            for (i, f) in related
                .iter()
                .enumerate()
                .skip(start)
                .take(r.height as usize)
            {
                row(
                    b,
                    r,
                    (i - start) as u16,
                    &format!("{} {:11} {}", date(f.at, "%F"), f.kind, f.title),
                    FG,
                    i == self.scroll as usize,
                )
            }
            return;
        }
        let mut assets = media::figures(v, follow);
        let borrowed = id.is_some() && (assets.is_empty() || follow.is_none());
        if borrowed {
            assets = media::figures(v, None)
        }
        let own_plot = id
            .and_then(|_| find("_notes"))
            .map(|f| &f["plot"])
            .filter(|s| s["series"].is_array());
        let graph_data = own_plot
            .or_else(|| {
                v["_viewer"]["plot"]["series"]
                    .is_array()
                    .then_some(&v["_viewer"]["plot"])
            })
            .or(p.plot.as_ref());
        let graph_title = if graph_data.is_none() {
            "Sky position · index"
        } else if id.is_some() && own_plot.is_none() {
            "Parent measurements"
        } else {
            "Measurements"
        };
        if self.viewer.full {
            let r = panel(
                b,
                area,
                "Image · [ ] browse · + − zoom · hjkl pan · 0 reset",
                true,
            );
            render_image(&mut self.viewer, b, r, &assets, self.p.red, borrowed);
            return;
        }
        if self.viewer.graph {
            let r = panel(
                b,
                area,
                &format!("{graph_title} · + − zoom · arrows pan · 0 reset"),
                true,
            );
            if let Some(q) = graph_data {
                graph(q, b, r, Some(&self.viewer))
            } else {
                plot(self, b, r)
            }
            return;
        }
        let mut summary = Lines::new();
        let mut evidence = Lines::new();
        let mut refs = Lines::new();
        heading(
            &mut summary,
            if id.is_some() { "Update" } else { "Summary" },
        );
        summary.push(Line::from(d.desc.clone()));
        if id.is_some() {
            field(
                &mut summary,
                "Original finding",
                &Value::String(p.title.clone()),
            );
        } else {
            field(&mut summary, "Claim", &v["claim"]);
            value(&mut summary, "Survey", &v["survey"]);
            value(&mut summary, "Status", &v["status"]);
        }
        if let Some((ra, dec)) = p.coords {
            summary.push(Line::styled(format!("RA {ra:.6}°   Dec {dec:+.6}°"), C[2]))
        }
        if let Some(ledger) = v["ledger"].as_array().filter(|l| !l.is_empty()) {
            heading(
                &mut summary,
                if id.is_some() {
                    "Parent measurements"
                } else {
                    "Measurements"
                },
            );
            for x in ledger {
                value(&mut summary, x["key"].as_str().unwrap_or(""), &x["value"])
            }
        }
        let count = if area.width >= 166 {
            3
        } else if area.width >= 99 {
            2
        } else {
            1
        };
        let evidence_width = usize::from((area.width / count).saturating_sub(4).min(90));
        for x in source["evidence"].as_array().into_iter().flatten() {
            if let Some(text) = x["value"].as_str().filter(|s| !s.is_empty()) {
                heading(&mut evidence, x["label"].as_str().unwrap_or("Evidence"));
                table::append(&mut evidence, text, evidence_width);
            }
        }
        for s in source["sections"].as_array().into_iter().flatten() {
            heading(&mut evidence, s["heading"].as_str().unwrap_or("Evidence"));
            for text in s["lines"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                table::append(&mut evidence, text, evidence_width)
            }
        }
        if evidence.is_empty() {
            evidence.push(Line::from(if d.slug.is_empty() {
                "Press summary · full article linked below"
            } else if self
                .detail
                .as_ref()
                .is_some_and(|(slug, _)| slug == &d.slug)
            {
                "No additional evidence available"
            } else {
                "Loading published details…"
            }))
        }
        let selected = self.selected_update();
        let status = thread_status(d, p, &related, selected.is_some());
        if let Some(update) = selected {
            let target = if count == 3 { &mut refs } else { &mut summary };
            let mut selected = vec![
                Line::styled("SELECTED FOLLOW-UP · Enter to read", CY),
                Line::styled(update.title.clone(), C[1]),
                Line::styled(format!("{} · {}", date(update.at, "%F"), update.by), DIM),
                Line::default(),
            ];
            selected.append(target);
            *target = selected;
        }
        if !related.is_empty() {
            if selected.is_none() {
                heading(&mut refs, "Related · Enter to select")
            } else if related.len() > 1 {
                heading(&mut refs, "Other updates")
            }
            for f in related {
                if selected.is_some_and(|item| item.id == f.id) {
                    continue;
                }
                refs.push(Line::styled(
                    format!("{} · {}", date(f.at, "%F"), f.kind),
                    if f.kind == "Correction" { C[3] } else { C[4] },
                ));
                refs.push(Line::from(f.title.clone()));
            }
        }
        field(&mut refs, "Catalog checks", &source["known_check"]);
        heading(&mut refs, "Sources");
        refs.push(Line::from(d.link.clone()));
        if !p.slug.is_empty() {
            refs.push(Line::from(format!("{}.json", p.link)))
        }
        for (_, label) in &assets {
            refs.push(Line::styled(label.clone(), DIM))
        }
        refs.push(Line::styled("Skydex contributors · CC BY 4.0", DIM));
        let header = Rect { height: 3, ..area };
        let h = panel(
            b,
            header,
            &format!(
                "{}{status} · {} UTC · {}",
                d.kind,
                date(d.at, "%F %R"),
                d.by
            ),
            false,
        );
        put(
            b,
            h,
            0,
            &d.title,
            if d.kind == "Correction" { C[3] } else { CY },
        );
        summary.insert(0, Line::from(format!("{} · {}", d.title, d.by)));
        let height = if p.slug.is_empty() {
            0
        } else {
            (area.height * 43 / 100).max(9).min(area.height - 9)
        };
        let left = if assets.is_empty() || media::mode().is_none() {
            0
        } else if graph_data.is_some() {
            area.width * 40 / 100
        } else {
            area.width / 2
        };
        let visuals = Rect {
            y: header.bottom(),
            height,
            ..area
        };
        let text = Rect {
            y: visuals.bottom(),
            height: area.height - 3 - height,
            ..area
        };
        let columns = match count {
            3 => vec![
                ("Research", summary),
                ("Evidence", evidence),
                ("Context", refs),
            ],
            2 => {
                summary.extend(refs);
                vec![("Report", summary), ("Evidence", evidence)]
            }
            _ => {
                summary.extend(evidence);
                summary.extend(refs);
                vec![("Report", summary)]
            }
        };
        let mut max = 0;
        for (i, (name, lines)) in columns.into_iter().enumerate() {
            let x = i as u16 * text.width / count;
            let width = (i as u16 + 1) * text.width / count - x;
            let col = panel(b, Rect { x, width, ..text }, name, false);
            let extra = col.width.saturating_sub(92) / 2;
            max = max.max(column(
                lines,
                Rect {
                    x: col.x + extra + 1,
                    width: col.width - 2 * extra - 2,
                    ..col
                },
                b,
                self.scroll,
            ));
        }
        if height > 0 {
            let chart = panel(
                b,
                Rect {
                    x: left,
                    width: area.width - left,
                    ..visuals
                },
                graph_title,
                false,
            );
            if let Some(q) = graph_data {
                graph(q, b, chart, None)
            } else {
                plot(self, b, chart)
            }
            if left > 0 {
                let im = panel(
                    b,
                    Rect {
                        width: left,
                        ..visuals
                    },
                    if borrowed {
                        "Parent image"
                    } else {
                        "Image · i"
                    },
                    false,
                );
                render_image(&mut self.viewer, b, im, &assets, self.p.red, borrowed);
            }
        }
        self.scroll = self.scroll.min(max);
    }
}
fn start_row(selected: u16, height: u16) -> usize {
    selected.saturating_sub(height.saturating_sub(1)) as usize
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn thread_counts_keep_corrections_separate() {
        let mut finding = Report {
            slug: "star".into(),
            kind: "Finding".into(),
            ..Default::default()
        };
        let follow = Report {
            kind: "Follow-up".into(),
            ..Default::default()
        };
        let correction = Report {
            kind: "Correction".into(),
            ..Default::default()
        };
        assert_eq!(
            thread_status(&finding, &finding, &[], false),
            " · 0 follow-ups"
        );
        assert_eq!(
            thread_status(&finding, &finding, &[&follow], false),
            " · 1 follow-up · Enter related"
        );
        assert_eq!(
            thread_status(&follow, &finding, &[&finding, &correction], false),
            " · 1 follow-up · 1 correction · Enter related"
        );
        assert_eq!(
            thread_status(&finding, &finding, &[&follow, &follow], false),
            " · 2 follow-ups · Enter related"
        );
        finding.count = 2;
        assert_eq!(
            thread_status(&finding, &finding, &[], false),
            " · 2 updates · o Skydex"
        );
        assert!(thread_status(&Report::default(), &Report::default(), &[], false).is_empty());
    }
}
