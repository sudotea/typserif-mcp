use std::io::{self, IsTerminal};

const LOGO: &str = include_str!("logo.txt");
const LOGO_WIDTH: usize = 25;
const TITLE_LINE: usize = 5;
const DETAIL_LABEL_WIDTH: usize = 14;

const BOLD: &str = "1";
const DIM: &str = "2";
const GREEN: &str = "32";
const YELLOW: &str = "33";
const ACCENT: &str = "38;5;105";

pub struct Terminal {
    styled: bool,
}

impl Terminal {
    pub fn detect() -> Self {
        let is_set = |name: &str| std::env::var_os(name).is_some_and(|value| !value.is_empty());
        let understands_styles = if cfg!(windows) {
            is_set("WT_SESSION") || is_set("TERM")
        } else {
            std::env::var("TERM").is_ok_and(|kind| !kind.is_empty() && kind != "dumb")
        };
        Self { styled: io::stdout().is_terminal() && understands_styles && !is_set("NO_COLOR") }
    }

    fn style(&self, code: &str, text: &str) -> String {
        if self.styled { format!("\x1b[{code}m{text}\x1b[0m") } else { text.to_string() }
    }

    pub fn bold(&self, text: &str) -> String {
        self.style(BOLD, text)
    }

    pub fn dim(&self, text: &str) -> String {
        self.style(DIM, text)
    }

    pub fn accent(&self, text: &str) -> String {
        self.style(ACCENT, text)
    }

    pub fn banner(&self, subtitle: &str) {
        if !io::stdout().is_terminal() {
            return;
        }
        println!();
        for (number, line) in LOGO.lines().enumerate() {
            let beside = match number.checked_sub(TITLE_LINE) {
                Some(0) => self.bold("Typserif MCP"),
                Some(1) => self.dim(concat!("Version ", env!("CARGO_PKG_VERSION"))),
                Some(2) => subtitle.to_string(),
                _ => String::new(),
            };
            let row = format!("{}{beside}", self.accent(&format!("{line:<LOGO_WIDTH$}")));
            println!("  {}", row.trim_end());
        }
    }

    pub fn step(&self, number: usize, text: &str) {
        println!("\n  {}  {}", self.accent(&number.to_string()), self.bold(text));
    }

    pub fn success(&self, text: &str) {
        println!("\n  {}  {}", self.style(GREEN, "\u{2713}"), self.bold(text));
    }

    pub fn warning(&self, text: &str) {
        println!("\n  {}  {text}", self.style(YELLOW, "!"));
    }

    pub fn detail(&self, label: &str, value: &str) {
        println!("     {}{value}", self.dim(&format!("{label:<DETAIL_LABEL_WIDTH$}")));
    }
}

#[cfg(test)]
mod tests {
    use super::{Terminal, LOGO, LOGO_WIDTH};

    #[test]
    fn plain_output_has_no_escape_codes() {
        let plain = Terminal { styled: false };
        assert_eq!(plain.bold("text"), "text");
        let styled = Terminal { styled: true };
        assert_eq!(styled.bold("text"), "\x1b[1mtext\x1b[0m");
    }

    #[test]
    fn the_logo_fits_beside_the_title() {
        assert!(LOGO.lines().all(|line| line.chars().count() < LOGO_WIDTH));
    }
}
