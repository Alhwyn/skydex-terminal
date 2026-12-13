use super::*;

pub(super) const COLORS: [Color; 6] = [CY, C[1], C[4], C[3], C[2], C[0]];
pub(super) const MARKS: [&str; 6] = ["●", "◆", "▲", "■", "✚", "○"];

// Clip before rasterizing so zooming into a long segment costs at most a screen.
pub(super) fn segment(
    b: &mut Buffer,
    g: Rect,
    (x, y): (f64, f64),
    (u, v): (f64, f64),
    color: Color,
) {
    let (dx, dy) = (u - x, v - y);
    let (mut start, mut end) = (0.0_f64, 1.0_f64);
    for (origin, delta) in [(x, dx), (y, dy)] {
        if !origin.is_finite() || !delta.is_finite() {
            return;
        }
        if delta == 0. {
            if !(0.0..=1.).contains(&origin) {
                return;
            }
            continue;
        }
        let a = -origin / delta;
        let z = (1. - origin) / delta;
        start = start.max(a.min(z));
        end = end.min(a.max(z));
    }
    if end < start {
        return;
    }
    let size = (dx.abs() * f64::from(g.width) * 2.).max(dy.abs() * f64::from(g.height) * 4.);
    let steps = ((end - start) * size).ceil().max(1.) as usize;
    for i in 0..=steps {
        let t = start + (end - start) * i as f64 / steps as f64;
        dot(b, g, x + t * dx, y + t * dy, color);
    }
}

pub(super) fn connected(s: &Value, p: &Value) -> bool {
    matches!(
        s["style"]
            .as_str()
            .unwrap_or_else(|| p["mode"].as_str().unwrap_or("")),
        "line" | "line+points"
    )
}

// Only tabulate series that share the same ordered cuts. Keep the source precision.
pub(super) fn comparison(series: &[Value], r: Rect) -> Option<Vec<String>> {
    if !(1..=3).contains(&series.len()) || r.height < 15 {
        return None;
    }
    let points = series[0]["points"].as_array()?;
    if !(2..=12).contains(&points.len()) {
        return None;
    }
    let mut rows = vec![vec!["X".to_owned()]];
    for pt in points {
        rows[0].push(pt[0].as_number()?.to_string())
    }
    for (i, s) in series.iter().enumerate() {
        let vals = s["points"].as_array()?;
        if vals.len() != points.len() {
            return None;
        }
        let mut row = vec![format!(
            "{} {}",
            MARKS[i],
            clean(s["label"].as_str().unwrap_or("Series"))
        )];
        for (pt, expected) in vals.iter().zip(points) {
            if pt[0] != expected[0] || !pt[2].is_null() {
                return None;
            }
            row.push(pt[1].as_number()?.to_string());
        }
        rows.push(row);
    }
    let label = rows.iter().map(|row| row[0].width()).max()?;
    let width = rows
        .iter()
        .flat_map(|row| &row[1..])
        .map(|v| v.width())
        .max()?
        + 2;
    if label + width * points.len() > r.width as usize {
        return None;
    }
    let width = width.max(((r.width as usize - label) / points.len()).min(13));
    Some(
        rows.into_iter()
            .map(|row| {
                let mut out = fit(&row[0], label);
                for v in &row[1..] {
                    out.push_str(&format!("{v:>width$}"))
                }
                out
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn lines_respect_style_and_clip() {
        let p = json!({"mode":"line"});
        assert!(connected(&Value::Null, &p));
        assert!(!connected(&json!({"style":"points"}), &p));
        let r = Rect::new(0, 0, 50, 8);
        let mut b = Buffer::empty(r);
        segment(&mut b, r, (-10., 0.5), (11., 0.5), CY);
        assert_eq!(b.content.iter().filter(|c| c.symbol() != " ").count(), 50);
    }
    #[test]
    fn table_requires_aligned_samples() {
        let r = Rect::new(0, 0, 110, 22);
        let mut s = vec![
            json!({"points":[[2,0.319],[3,0.287]]}),
            json!({"points":[[2,0.377],[3,0.348]]}),
        ];
        let rows = comparison(&s, r).unwrap();
        assert!(rows[1].contains("0.319") && rows[2].contains("0.377"));
        s[1]["points"][0][0] = json!(1);
        assert!(comparison(&s, r).is_none());
    }
}
