use std::ops::Range;

use crate::problem::Problem;

pub const DEFAULT_LINES: usize = 400;
const LONGEST_PART: usize = 60_000;

pub struct TextPart {
    pub content: String,
    pub first_line: usize,
    pub last_line: usize,
    pub total_lines: usize,
}

pub fn part(text: &str, from_line: Option<usize>, to_line: Option<usize>) -> TextPart {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let first_line = from_line.unwrap_or(1).max(1);
    let wanted_last = to_line.unwrap_or_else(|| first_line.saturating_add(DEFAULT_LINES - 1)).min(lines.len());
    let mut content = String::new();
    let mut last_line = first_line - 1;
    for line in lines.iter().take(wanted_last).skip(first_line - 1) {
        if !content.is_empty() && content.len() + line.len() > LONGEST_PART {
            break;
        }
        content.push_str(line);
        last_line += 1;
    }
    TextPart { content, first_line, last_line, total_lines: lines.len() }
}

pub fn find(text: &str, quote: &str, occurrence: Option<usize>) -> Result<Range<usize>, Problem> {
    if quote.is_empty() {
        return Err(Problem::new("old_text cannot be empty. To add text, quote the text next to it and repeat it in new_text."));
    }
    let mut matches = text.match_indices(quote).map(|(start, _)| start);
    let start = match occurrence {
        Some(0) => return Err(Problem::new("occurrence starts at 1")),
        Some(wanted) => matches.nth(wanted - 1),
        None => matches.next(),
    };
    let start = start.ok_or_else(|| Problem::new(format!("This text was not found, so nothing was changed. Read the text again and quote it exactly: {}", shortened(quote))))?;
    if occurrence.is_none() && matches.next().is_some() {
        return Err(Problem::new(format!("This text appears more than once, so nothing was changed. Quote more of it or send occurrence: {}", shortened(quote))));
    }
    Ok(start..start + quote.len())
}

fn shortened(quote: &str) -> String {
    const LONGEST_QUOTE: usize = 120;
    let start: String = quote.chars().take(LONGEST_QUOTE).collect();
    if start.len() < quote.len() { format!("{start}...") } else { start }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_follow_line_numbers() {
        let found = part("one\ntwo\nthree", Some(2), Some(9));
        assert_eq!((found.content.as_str(), found.first_line, found.last_line, found.total_lines), ("two\nthree", 2, 3, 3));
        assert_eq!(part("", None, None).content, "");
        assert_eq!(part("one", Some(5), None).content, "");
    }

    #[test]
    fn long_parts_stop_at_a_whole_line() {
        let text = "x".repeat(LONGEST_PART / 2 + 1) + "\n" + &"y".repeat(LONGEST_PART) + "\n";
        let found = part(&text, None, None);
        assert_eq!((found.last_line, found.total_lines), (1, 2));
    }

    #[test]
    fn quotes_must_be_clear() {
        assert_eq!(find("h\u{e9} two", "two", None).unwrap(), 4..7);
        assert!(find("a b a", "a", None).is_err());
        assert_eq!(find("a b a", "a", Some(2)).unwrap(), 4..5);
        assert!(find("a", "b", None).is_err() && find("a", "", None).is_err() && find("a", "a", Some(0)).is_err());
    }
}
