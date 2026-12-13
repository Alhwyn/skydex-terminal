use super::*;

fn cells(line: &str) -> Option<Vec<String>> {
    let inner = line.trim().strip_prefix('|')?.strip_suffix('|')?;
    let mut cols = vec![];
    let mut cell = String::new();
    let mut code = false;
    let mut chars = inner.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\\' if chars.peek() == Some(&'|') => {
                cell.push('|');
                chars.next();
            }
            '`' => code = !code,
            '|' if !code => {
                cols.push(clean(cell.trim()));
                cell.clear()
            }
            _ => cell.push(ch),
        }
    }
    cols.push(clean(cell.trim()));
    (cols.len() >= 2 && !code).then_some(cols)
}

fn wrap(s: &str, width: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in s.split_whitespace() {
        let last = lines.last_mut().unwrap();
        if !last.is_empty() {
            if last.width() + 1 + word.width() > width {
                lines.push(String::new())
            } else {
                last.push(' ')
            }
        }
        for c in word.chars() {
            let last = lines.last_mut().unwrap();
            if last.width() + unicode_width::UnicodeWidthChar::width(c).unwrap_or(0) > width {
                lines.push(c.to_string());
            } else {
                last.push(c)
            }
        }
    }
    lines
}

fn render(out: &mut Lines, rows: &[Vec<String>], width: usize) {
    let n = rows[0].len();
    let mut widths: Vec<_> = (0..n)
        .map(|i| rows.iter().map(|row| row[i].width()).max().unwrap().max(2))
        .collect();
    let space = width.saturating_sub(3 * n + 1);
    if widths.iter().map(|w| (*w).min(9)).sum::<usize>() > space {
        for row in &rows[1..] {
            out.push(Line::styled("─".repeat(width), DIM));
            for (label, value) in rows[0].iter().zip(row) {
                out.push(Line::from(vec![
                    Span::styled(format!("{label}  "), CY),
                    Span::styled(value.clone(), FG),
                ]))
            }
        }
        return;
    }
    let mut cap = space;
    while widths.iter().map(|w| (*w).min(cap)).sum::<usize>() > space {
        cap -= 1
    }
    for w in &mut widths {
        *w = (*w).min(cap)
    }
    for (i, row) in rows.iter().enumerate() {
        let columns: Vec<_> = row.iter().zip(&widths).map(|(s, w)| wrap(s, *w)).collect();
        let height = columns.iter().map(Vec::len).max().unwrap();
        for y in 0..height {
            let mut spans = vec![Span::styled("│ ", DIM)];
            for (j, col) in columns.iter().enumerate() {
                let value = col.get(y).map_or("", String::as_str);
                spans.push(Span::styled(
                    fit(value, widths[j]),
                    if i == 0 {
                        CY
                    } else if j == 0 {
                        C[1]
                    } else {
                        FG
                    },
                ));
                spans.push(Span::styled(if j + 1 == n { " │" } else { " │ " }, DIM));
            }
            out.push(Line::from(spans));
        }
        if i == 0 {
            let rule = widths
                .iter()
                .map(|w| "─".repeat(w + 2))
                .collect::<Vec<_>>()
                .join("┼");
            out.push(Line::styled(format!("├{rule}┤"), DIM));
        }
    }
}

pub(super) fn append(out: &mut Lines, text: &str, width: usize) {
    let lines: Vec<_> = text.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        if let Some(header) = cells(lines[i])
            && let Some(sep) = lines.get(i + 1).and_then(|s| cells(s))
            && sep.len() == header.len()
            && sep.iter().all(|s| {
                let d = s.trim_matches(':');
                !d.is_empty() && d.chars().all(|c| c == '-')
            })
        {
            let mut rows = vec![header];
            while let Some(row) = lines
                .get(i + 1 + rows.len())
                .and_then(|s| cells(s))
                .filter(|r| r.len() == sep.len())
            {
                rows.push(row)
            }
            if rows.len() > 1 {
                render(out, &rows, width);
                i += rows.len() + 1;
                continue;
            }
        }
        out.push(Line::from(clean(lines[i])));
        i += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn evidence_keeps_values_and_prose() {
        let mut lines = vec![];
        append(
            &mut lines,
            "Measured\n| quantity | value |\n|---|---:|\n| Period | 1.3843979 ± 0.0000004 d |\n| Eclipse | 24 ± 1 min (primary), 25.6 ± 0.7 min (secondary) |\nInferred",
            42,
        );
        assert!(lines.iter().all(|l| l.width() <= 42));
        let text = lines
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            text.contains("1.3843979 ± 0.0000004 d")
                && text.contains("(secondary)")
                && text.ends_with("Inferred")
        );
        assert!(!text.contains("|---"));
        assert_eq!(cells(r"| `|dr|` | a\|b | |").unwrap(), ["|dr|", "a|b", ""]);
    }
}
