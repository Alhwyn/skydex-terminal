use super::*;
use std::f64::consts::{PI, TAU};

pub(crate) const DURATION: Duration = Duration::from_millis(1200);
const FRAMES: u32 = 36;

pub(crate) fn next_frame(elapsed: Duration) -> Duration {
    let frame = (elapsed.as_nanos() * u128::from(FRAMES) / DURATION.as_nanos()) as u32;
    DURATION * (frame + 1).min(FRAMES) / FRAMES
}

fn smooth(t: f64) -> f64 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn scale(c: Color, gain: f64) -> Color {
    match c {
        Color::Rgb(r, g, b) => {
            let f = |v| (f64::from(v) * gain).round() as u8;
            Color::Rgb(f(r), f(g), f(b))
        }
        _ => c,
    }
}

pub(crate) fn draw(app: &mut App, b: &mut Buffer, elapsed: Duration) {
    let t = elapsed.as_secs_f64() / DURATION.as_secs_f64();
    if t >= 0.86 {
        app.draw(b);
        let gain = smooth((t - 0.86) / 0.14);
        for cell in &mut b.content {
            cell.fg = scale(cell.fg, gain);
            cell.bg = scale(cell.bg, gain);
        }
        return;
    }
    let fade = smooth(t / 0.10) * smooth((0.86 - t) / 0.15);
    galaxy(b, t, fade, app.p.red);
}

fn galaxy(b: &mut Buffer, t: f64, fade: f64, red: bool) {
    let r = b.area;
    let black = Color::Rgb(0, 0, 0);
    b.set_style(r, Style::default().fg(black).bg(black));
    if r.width < 12 || r.height < 8 {
        return;
    }
    let color =
        |c: Color, level: f64| scale(if red { Color::Rgb(242, 0, 0) } else { c }, level * fade);
    let ice = Color::Rgb(214, 239, 255);
    let white = Color::Rgb(255, 255, 255);
    // A cell is two dots wide and four high. Keep the disk's physical
    // proportions stable across wide and tall terminal windows.
    let w = (r.width.saturating_mul(2) / 3)
        .min((r.height - 4).saturating_mul(2))
        .clamp(8, 92);
    let h = w / 2;
    let disk = Rect::new(r.x + (r.width - w) / 2, r.y + (r.height - h - 3) / 2, w, h);
    // Replay a fixed star field each frame so projection alone moves stars.
    let mut seed = 0x5b1d30a7_u32;
    let mut random = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        f64::from(seed) / f64::from(u32::MAX)
    };
    for _ in 0..u32::from(w) * 2 {
        let (x, y) = (random(), random());
        let glow = 0.19 + 0.25 * random() + 0.08 * (TAU * t + random() * TAU).sin();
        dot(b, disk, x, y, color(ice, glow));
    }
    let (sin, cos) = (-0.36_f64).sin_cos();
    let mut star = |radius: f64, angle: f64, z: f64, c: Color| {
        let x = radius * angle.cos();
        let y = radius * angle.sin() * 0.64 + z;
        dot(
            b,
            disk,
            0.5 + 0.47 * (x * cos - y * sin),
            0.52 + 0.47 * (x * sin + y * cos),
            c,
        );
    };
    let area = u32::from(w).pow(2);
    let rotation = t * 1.55;
    // Two luminous logarithmic arms and two fainter trailing branches.
    for i in 0..area * 2 / 3 {
        let radius = 0.065 + 0.93 * random().powf(0.84);
        let branch = i % 8 >= 6;
        let spread = (random() + random() + random() - 1.5) * (0.22 + 0.13 * radius);
        let angle = rotation + PI * f64::from(i % 2) + if branch { 1.46 } else { 0. }
            - 2.65 * (radius + 0.14).ln()
            + spread;
        let brightness = (0.68 + random() * 0.32)
            * (1. - smooth((radius - 0.69) / 0.36) * 0.82)
            * if branch { 0.75 } else { 1. };
        let tint = if random() < 0.33 { CY } else { ice };
        star(
            radius,
            angle,
            (random() - 0.5) * 0.044,
            color(tint, brightness),
        );
    }
    for _ in 0..area / 9 {
        let radius = 0.23 * random().powf(1.5);
        star(
            radius,
            random() * TAU,
            (random() - 0.5) * 0.05,
            color(white, 1. - 0.7 * (radius / 0.23).powi(2)),
        );
    }
    let title = if r.width >= 31 {
        "S K Y D E X   T E R M I N A L"
    } else if r.width >= 15 {
        "SKYDEX TERMINAL"
    } else {
        "SKYDEX"
    };
    b.set_string(
        r.x + (r.width - title.len() as u16) / 2,
        disk.bottom() + 1 - h / 9,
        title,
        color(ice, 0.9),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(w: u16, h: u16, ms: u64, red: bool) -> Buffer {
        let mut app = App::default();
        app.p.red = red;
        let mut b = Buffer::empty(Rect::new(0, 0, w, h));
        draw(&mut app, &mut b, Duration::from_millis(ms));
        b
    }

    #[test]
    fn animation_is_repeatable_and_scales() {
        for (w, h) in [(12, 8), (64, 20), (80, 25), (160, 48), (271, 70)] {
            let b = frame(w, h, 250, false);
            assert_eq!(b, frame(w, h, 250, false));
            let symbols = |buf: &Buffer| buf.content.iter().map(|c| c.symbol()).collect::<String>();
            assert_ne!(symbols(&b), symbols(&frame(w, h, 680, false)));
            if w >= 31 {
                assert!(symbols(&b).contains("S K Y D E X   T E R M I N A L"))
            } else {
                assert!(symbols(&b).contains("SKYDEX"))
            }
            assert!(
                symbols(&b)
                    .chars()
                    .any(|c| ('\u{2801}'..='\u{28ff}').contains(&c))
            );
        }
        assert!(
            frame(8, 4, 500, false)
                .content
                .iter()
                .all(|c| c.symbol() == " ")
        );
    }

    #[test]
    fn night_mode_stays_red_through_dashboard_fade() {
        for ms in [0, 65, 600, 990, 1050, 1170, 1200] {
            for c in frame(104, 36, ms, true).content {
                assert!(matches!(c.fg, Color::Rgb(_, 0, 0)) && matches!(c.bg, Color::Rgb(_, 0, 0)));
            }
        }
    }

    #[test]
    fn animation_uses_absolute_deadlines() {
        assert_eq!(next_frame(Duration::ZERO), Duration::from_nanos(33_333_333));
        assert_eq!(
            next_frame(Duration::from_millis(284)),
            Duration::from_millis(300)
        );
        assert_eq!(next_frame(Duration::from_millis(1199)), DURATION);
        assert_eq!(next_frame(DURATION), DURATION);
    }
}
