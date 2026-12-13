use super::*;

fn position(d: &Report) -> Option<(f64, f64)> {
    d.coords
        .filter(|(ra, dec)| (0.0..=360.).contains(ra) && (-90.0..=90.).contains(dec))
}

// Equatorial plate carrée, north up and east to the left.
fn project((ra, dec): (f64, f64)) -> (f64, f64) {
    (1. - ra / 360., (dec + 90.) / 180.)
}

pub(super) fn map(a: &App, b: &mut Buffer, r: Rect) {
    let g = axis(b, r, "360°  RA", "0°", "+90°", "−90°");
    let grid = Color::from_u32(0x565156);
    let mid = g.height / 2;
    put(b, r, mid, "  0°", DIM);
    for x in 0..g.width {
        if x % 2 == 0 {
            b[(g.x + x, g.y + mid)].set_char('┄').set_fg(grid);
        }
    }
    for i in 1..6 {
        if g.width < 54 && i % 2 == 1 {
            continue;
        }
        let x = g.x + ((g.width - 1) * i + 3) / 6;
        for y in 0..g.height {
            b[(x, g.y + y)]
                .set_char(if y == mid { '┼' } else { '┊' })
                .set_fg(grid);
        }
        b.set_string(x - 1, g.bottom() + 1, format!("{}°", 360 - 60 * i), DIM);
    }
    // Stable topic order for cells shared by several findings.
    for topic in 1..TOPICS.len() {
        if a.cat != 0 && a.cat != topic {
            continue;
        }
        for d in
            a.db.values()
                .filter(|d| d.kind == "Finding" && d.cat == topic)
        {
            if let Some(pos) = position(d) {
                let (x, y) = project(pos);
                dot(b, g, x, y, C[d.cat]);
            }
        }
    }
    if let Some(pos) = a.parent().and_then(position) {
        let (x, y) = project(pos);
        let u = g.x + (x * f64::from(2 * g.width - 1)).round() as u16 / 2;
        let v = g.y + ((1. - y) * f64::from(4 * g.height - 1)).round() as u16 / 4;
        // Three full rows vertically. Half-cell end caps allow even horizontal spans.
        let width = (3. * a.cell_aspect.unwrap_or(2.)).round().clamp(3., 12.) as i16;
        let radius = width / 2;
        let mut mark = |dx, dy, symbol| {
            if let (Some(x), Some(y)) = (u.checked_add_signed(dx), v.checked_add_signed(dy))
                && g.contains((x, y).into())
            {
                b[(x, y)].set_char(symbol).set_fg(CY);
            }
        };
        mark(0, -1, '┃');
        mark(0, 1, '┃');
        mark(0, 0, '╋');
        for d in 1..=radius {
            let half = d == radius && width % 2 == 0;
            mark(-d, 0, if half { '╺' } else { '━' });
            mark(d, 0, if half { '╸' } else { '━' });
        }
    }
}

pub(super) fn title(a: &App) -> String {
    let label = match a.parent().and_then(position) {
        Some((ra, dec)) => format!("✛ RA {ra:.4}°  Dec {dec:+.4}°"),
        None => "No selected position".into(),
    };
    format!("Sky map · {label} · {}", TOPICS[a.cat])
}

fn separation((a, b): (f64, f64), (c, d): (f64, f64)) -> f64 {
    let h = ((b - d).to_radians() / 2.).sin().powi(2)
        + b.to_radians().cos() * d.to_radians().cos() * ((a - c).to_radians() / 2.).sin().powi(2);
    2. * h.clamp(0., 1.).sqrt().asin().to_degrees()
}

fn nearest(a: &App) -> Vec<(f64, &Report)> {
    let Some((p, origin)) = a.parent().and_then(|p| Some((p, position(p)?))) else {
        return vec![];
    };
    let mut others: Vec<_> =
        a.db.values()
            .filter(|d| d.kind == "Finding" && d.id != p.id)
            .filter_map(|d| Some((separation(origin, position(d)?), d)))
            .collect();
    others.sort_by(|(x, d), (y, e)| x.total_cmp(y).then(d.id.cmp(&e.id)));
    others
}
impl App {
    pub(crate) fn select_neighbor(&mut self, row: usize) {
        if let Some(id) = nearest(self).get(row).map(|(_, d)| d.id.clone()) {
            if !self.rows.contains(&id) {
                self.reset()
            }
            if let Some(index) = self.rows.iter().position(|k| *k == id) {
                self.focus = 0;
                self.idx = index;
            }
        }
    }
}
pub(super) fn nearby(a: &App, b: &mut Buffer, r: Rect) {
    if a.parent().and_then(position).is_none() {
        put(b, r, 0, "No sky coordinates published", DIM);
        return;
    }
    for (i, (dist, d)) in nearest(a).iter().take(r.height as usize).enumerate() {
        put(
            b,
            r,
            i as u16,
            format!("{dist:7.3}°  {}", d.title),
            C[d.cat],
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cross_has_no_background_fill() {
        let mut a = App::default();
        a.rows.push("a".into());
        a.db.insert(
            "a".into(),
            Report {
                coords: Some((180., 0.)),
                ..Default::default()
            },
        );
        let r = Rect::new(0, 0, 80, 15);
        let mut b = Buffer::empty(r);
        b.set_style(r, Style::default().bg(BG));
        map(&a, &mut b, r);
        for (x, y, symbol) in [
            (42, 5, "┃"),
            (42, 7, "┃"),
            (39, 6, "╺"),
            (40, 6, "━"),
            (41, 6, "━"),
            (42, 6, "╋"),
            (43, 6, "━"),
            (44, 6, "━"),
            (45, 6, "╸"),
        ] {
            let c = &b[(x, y)];
            assert_eq!((c.symbol(), c.fg, c.bg), (symbol, CY, BG));
        }
        for (ratio, expected) in [(1., " ━╋━ "), (1.5, "━━╋━━"), (2., "━━╋━━")]
        {
            a.cell_aspect = Some(ratio);
            let mut b = Buffer::empty(r);
            map(&a, &mut b, r);
            let line = (40..=44)
                .filter(|&x| b[(x, 6)].fg == CY)
                .map(|x| b[(x, 6)].symbol())
                .collect::<String>();
            assert_eq!(line.trim(), expected.trim());
        }
        for (ra, dec, x, y) in [(360., 90., 5, 0), (0., -90., 79, 12)] {
            a.db.get_mut("a").unwrap().coords = Some((ra, dec));
            let mut b = Buffer::empty(r);
            map(&a, &mut b, r);
            assert_eq!(b[(x, y)].symbol(), "╋");
            assert_eq!(b[(4, y)].symbol(), "│");
        }
    }
    #[test]
    fn celestial_coordinates() {
        assert_eq!(project((360., 90.)), (0., 1.));
        assert_eq!(project((0., -90.)), (1., 0.));
        assert!((separation((359., 0.), (1., 0.)) - 2.).abs() < 1e-10);
        assert!(separation((0., 90.), (180., 90.)) < 1e-10);
        assert!(
            position(&Report {
                coords: Some((0., 91.)),
                ..Default::default()
            })
            .is_none()
        );
    }
}
