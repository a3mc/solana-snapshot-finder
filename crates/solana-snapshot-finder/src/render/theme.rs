//! `Theme`: colors and glyphs of console output, with the ASCII fallback.

use console::Style;

/// Colors on or off; Unicode glyphs on a terminal, ASCII otherwise
/// (`docs/OUTPUT.md`, Console layout).
#[derive(Debug, Clone, Copy)]
pub struct Theme {
    color: bool,
    unicode: bool,
}

impl Theme {
    pub const fn new(color: bool, unicode: bool) -> Self {
        Self { color, unicode }
    }

    fn paint(self, style: Style, text: &str) -> String {
        if self.color {
            style.force_styling(true).apply_to(text).to_string()
        } else {
            text.to_owned()
        }
    }

    /// Section labels and table headers.
    pub fn bold(self, text: &str) -> String {
        self.paint(Style::new().bold(), text)
    }

    /// Numbers, slots, addresses, paths.
    pub fn value(self, text: &str) -> String {
        self.paint(Style::new().cyan(), text)
    }

    /// Separators and table borders.
    pub fn dim(self, text: &str) -> String {
        self.paint(Style::new().dim(), text)
    }

    pub fn ok(self, text: &str) -> String {
        self.paint(Style::new().green().bold(), text)
    }

    pub fn fail(self, text: &str) -> String {
        self.paint(Style::new().red().bold(), text)
    }

    pub fn warn(self, text: &str) -> String {
        self.paint(Style::new().yellow(), text)
    }

    /// `parts` joined by a dim ` · `.
    pub fn join(self, parts: &[String]) -> String {
        parts.join(&self.dim(if self.unicode { " · " } else { " - " }))
    }

    pub const fn ellipsis(self) -> &'static str {
        if self.unicode { "…" } else { "..." }
    }

    pub fn check(self) -> String {
        self.ok(if self.unicode { "[✓]" } else { "[ok]" })
    }

    pub fn cross(self) -> String {
        self.fail(if self.unicode { "[✗]" } else { "[x]" })
    }

    pub const fn unicode(self) -> bool {
        self.unicode
    }

    /// `abcd…xyz` for long identities and hashes.
    pub fn short(self, text: &str) -> String {
        if text.len() <= 9 || !text.is_ascii() {
            return text.to_owned();
        }
        format!(
            "{}{}{}",
            &text[..4],
            self.ellipsis(),
            &text[text.len() - 3..]
        )
    }
}
