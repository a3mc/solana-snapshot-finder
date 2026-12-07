//! Bordered table with a bold header; cells may hold ANSI colors.

use console::{Alignment, measure_text_width, pad_str};

use super::theme::Theme;

/// Rows under `headers`; `right[i]` right-aligns column `i`.
pub fn table<const N: usize>(
    headers: [&str; N],
    right: [bool; N],
    rows: &[[String; N]],
    theme: Theme,
) -> Vec<String> {
    let mut widths = headers.map(measure_text_width);
    for row in rows {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(measure_text_width(cell));
        }
    }
    let (h, v, top, mid, bottom) = if theme.unicode() {
        ("─", "│", ["┌", "┬", "┐"], ["├", "┼", "┤"], ["└", "┴", "┘"])
    } else {
        ("-", "|", ["+"; 3], ["+"; 3], ["+"; 3])
    };
    let rule = |corners: [&str; 3]| {
        let parts: Vec<String> = widths.iter().map(|w| h.repeat(w + 2)).collect();
        format!(
            " {}",
            theme.dim(&format!(
                "{}{}{}",
                corners[0],
                parts.join(corners[1]),
                corners[2]
            ))
        )
    };
    let border = theme.dim(v);
    let line = |cells: &[String; N]| {
        let parts: Vec<String> = cells
            .iter()
            .zip(widths)
            .zip(right)
            .map(|((cell, width), right)| {
                let align = if right {
                    Alignment::Right
                } else {
                    Alignment::Left
                };
                format!(" {} ", pad_str(cell, width, align, None))
            })
            .collect();
        format!(" {border}{}{border}", parts.join(&border))
    };
    let mut out = vec![
        rule(top),
        line(&headers.map(|header| theme.bold(header))),
        rule(mid),
    ];
    out.extend(rows.iter().map(line));
    out.push(rule(bottom));
    out
}
