//! Structured, width-aware keyboard help content.

use ratatui::text::{Line, Span};

use crate::ui::theme::Theme;

enum HelpRow {
    Key(&'static str, &'static str),
    Note(&'static str),
}

struct HelpSection {
    title: &'static str,
    rows: &'static [HelpRow],
}

const SECTIONS: &[HelpSection] = &[
    HelpSection {
        title: "General",
        rows: &[
            HelpRow::Key("?", "Close help"),
            HelpRow::Key("q / Ctrl+C", "Quit or cancel pending action"),
            HelpRow::Key("r", "Refresh"),
            HelpRow::Key("1-4", "Switch tab"),
            HelpRow::Key("Tab", "Next tab"),
            HelpRow::Key("Shift+Tab", "Previous tab"),
            HelpRow::Key("Up/Down", "Select row (also k / j)"),
            HelpRow::Key("PgUp/PgDn", "Scroll details or modal"),
            HelpRow::Key("h", "Review mutation hold"),
            HelpRow::Key("v", "Reveal sensitive values"),
        ],
    },
    HelpSection {
        title: "Devices",
        rows: &[
            HelpRow::Key("t", "Toggle tree / list"),
            HelpRow::Key("Enter / i", "Toggle details"),
            HelpRow::Key("a / b", "Temporary allow / block"),
            HelpRow::Key("Shift+A/B", "Permanent-policy warning (read-only)"),
            HelpRow::Key("Left/Right", "Tree: parent / child or fold / unfold"),
            HelpRow::Key("Space", "Tree: toggle fold"),
            HelpRow::Key("f", "Filter, sort, order and columns"),
            HelpRow::Key("o", "Toggle external / internal order"),
            HelpRow::Key("c", "Cycle Auto / Compact / Wide columns"),
            HelpRow::Note("Place column: E external, I internal, R root hub, ? unknown."),
        ],
    },
    HelpSection {
        title: "Search",
        rows: &[
            HelpRow::Key("/", "Open inline live search"),
            HelpRow::Key("Enter", "Apply search"),
            HelpRow::Key("Esc", "Cancel or clear search"),
            HelpRow::Key("Backspace", "Edit query"),
            HelpRow::Key("Ctrl+U", "Clear query"),
            HelpRow::Note(
                "Ctrl+C during the temporary TTY Polkit prompt cancels authentication and returns to the TUI.",
            ),
        ],
    },
    HelpSection {
        title: "Events and Rules",
        rows: &[
            HelpRow::Key("f", "Open column filter modal"),
            HelpRow::Key("x", "Remove session rule (Rules only)"),
            HelpRow::Note(
                "Events filter Kind, Target, Device and Rule. Rules filter Target, Persistence, Provenance and Parse.",
            ),
        ],
    },
    HelpSection {
        title: "Filter modals",
        rows: &[
            HelpRow::Key("Up/Down", "Select field"),
            HelpRow::Key("Left/Right", "Change value"),
            HelpRow::Key("Enter", "Apply filters"),
            HelpRow::Key("Esc", "Cancel"),
            HelpRow::Key("c", "Clear all values"),
        ],
    },
    HelpSection {
        title: "Modals and pending operations",
        rows: &[
            HelpRow::Key("Tab/arrows", "Move focus"),
            HelpRow::Key("Enter", "Activate focused action"),
            HelpRow::Key("Esc / q", "Cancel offer or close modal"),
            HelpRow::Key("Wait", "Default for pending Polkit or hold"),
            HelpRow::Key("Quit", "Quit anyway: close and reconcile next start"),
            HelpRow::Note(
                "A dispatched mutation cannot be reverted by closing; USBGuard state is reconciled on the next start.",
            ),
        ],
    },
    HelpSection {
        title: "Safety notes",
        rows: &[
            HelpRow::Note("Blocking a hub can disconnect downstream devices."),
            HelpRow::Note("Actions apply only to the selected USB device and are never recursive."),
            HelpRow::Note("Interfaces share device authorization and have no independent action."),
            HelpRow::Note(
                "Permanent device actions are disabled because persistence cannot be verified; Shift+A/B only shows the manual command.",
            ),
            HelpRow::Note(
                "Device metadata is read-only; serials, hashes and raw rules are masked until v.",
            ),
            HelpRow::Note("Colors honor NO_COLOR; no key action depends on color."),
            HelpRow::Note(
                "Polkit uses an external agent or a temporary pkttyagent for this process on TTY/SSH.",
            ),
            HelpRow::Note(
                "All mutations flow through the engine, guard, preflight and reconciliation.",
            ),
        ],
    },
];

pub fn key_column_width(content_width: usize) -> usize {
    if content_width >= 76 {
        16
    } else if content_width >= 52 {
        12
    } else {
        10
    }
}

pub fn help_lines(width: usize, theme: Theme) -> Vec<Line<'static>> {
    let layout = HelpLayout::new(width, theme);
    let mut lines = Vec::new();
    for (section_index, section) in SECTIONS.iter().enumerate() {
        if section_index > 0 {
            lines.push(Line::default());
        }
        lines.push(layout.section_line(section.title));
        for row in section.rows {
            match row {
                HelpRow::Key(key, description) => layout.push_key_row(&mut lines, key, description),
                HelpRow::Note(note) => layout.push_note(&mut lines, note),
            }
        }
    }
    lines
}

pub fn max_scroll(width: u16, height: u16, theme: Theme) -> u16 {
    if width == 0 || height == 0 {
        return 0;
    }
    let content_width = usize::from(width.saturating_sub(2));
    let visible_height = usize::from(height.saturating_sub(4));
    help_lines(content_width, theme)
        .len()
        .saturating_sub(visible_height)
        .min(usize::from(u16::MAX)) as u16
}

struct HelpLayout {
    width: usize,
    key_width: usize,
    desc_width: usize,
    note_width: usize,
    theme: Theme,
}

impl HelpLayout {
    fn new(width: usize, theme: Theme) -> Self {
        let key_width = key_column_width(width);
        Self {
            width,
            key_width,
            desc_width: width.saturating_sub(key_width + 4).max(8),
            note_width: width.saturating_sub(4).max(8),
            theme,
        }
    }

    fn section_line(&self, title: &str) -> Line<'static> {
        let title_width = title.chars().count();
        let rule_width = self.width.saturating_sub(title_width + 1);
        let mut spans = vec![Span::styled(title.to_owned(), self.theme.help_section())];
        if rule_width > 0 {
            spans.push(Span::raw(" "));
            spans.push(Span::styled("─".repeat(rule_width), self.theme.muted()));
        }
        Line::from(spans)
    }

    fn push_key_row(&self, lines: &mut Vec<Line<'static>>, key: &str, description: &str) {
        let key_lines = wrap_key(key, self.key_width);
        let desc_lines = wrap_text(description, self.desc_width);
        let row_height = key_lines.len().max(desc_lines.len());
        for index in 0..row_height {
            let key_part = key_lines.get(index).map(String::as_str).unwrap_or("");
            let desc_part = desc_lines.get(index).map(String::as_str).unwrap_or("");
            let padded_key = pad_key(key_part, self.key_width);
            let mut spans = vec![Span::raw("  ")];
            if key_part.is_empty() {
                spans.push(Span::raw(padded_key));
            } else {
                spans.push(Span::styled(padded_key, self.theme.help_key()));
            }
            spans.push(Span::raw("  "));
            spans.push(Span::raw(desc_part.to_owned()));
            lines.push(Line::from(spans));
        }
    }

    fn push_note(&self, lines: &mut Vec<Line<'static>>, note: &str) {
        for (index, part) in wrap_text(note, self.note_width).into_iter().enumerate() {
            let prefix = if index == 0 { "  - " } else { "    " };
            lines.push(Line::from(vec![
                Span::styled(prefix, self.theme.muted()),
                Span::styled(part, self.theme.muted()),
            ]));
        }
    }
}

fn pad_key(key: &str, width: usize) -> String {
    let mut padded = key.to_owned();
    let padding = width.saturating_sub(key.chars().count());
    padded.extend(std::iter::repeat_n(' ', padding));
    padded
}

fn wrap_key(key: &str, width: usize) -> Vec<String> {
    if key.chars().count() <= width {
        return vec![key.to_owned()];
    }
    if let Some((left, right)) = key.split_once(" / ") {
        let first = format!("{left} /");
        if first.chars().count() <= width {
            let mut lines = vec![first];
            lines.extend(wrap_text(right, width));
            return lines;
        }
    }
    wrap_text(key, width)
}

fn wrap_text(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        let word_width = word.chars().count();
        if current.is_empty() {
            if word_width > width {
                let chunks = chunk_word(word, width);
                if let Some((last, rest)) = chunks.split_last() {
                    lines.extend(rest.iter().cloned());
                    current.clone_from(last);
                }
            } else {
                current.push_str(word);
            }
        } else if current.chars().count() + 1 + word_width <= width {
            current.push(' ');
            current.push_str(word);
        } else {
            lines.push(std::mem::take(&mut current));
            if word_width > width {
                let chunks = chunk_word(word, width);
                if let Some((last, rest)) = chunks.split_last() {
                    lines.extend(rest.iter().cloned());
                    current.clone_from(last);
                }
            } else {
                current.push_str(word);
            }
        }
    }
    if !current.is_empty() || lines.is_empty() {
        lines.push(current);
    }
    lines
}

fn chunk_word(word: &str, width: usize) -> Vec<String> {
    let chars: Vec<char> = word.chars().collect();
    chars
        .chunks(width.max(1))
        .map(|chunk| chunk.iter().collect())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::theme::ColorMode;

    #[test]
    fn key_column_width_adapts_to_content_width() {
        assert_eq!(key_column_width(76), 16);
        assert_eq!(key_column_width(52), 12);
        assert_eq!(key_column_width(38), 10);
    }

    #[test]
    fn lines_fit_content_width_at_common_terminal_sizes() {
        let theme = Theme::from_mode(ColorMode::Ansi16);
        for width in [38, 48, 58, 78, 118] {
            let lines = help_lines(width, theme);
            assert!(!lines.is_empty());
            for line in &lines {
                let text: String = line
                    .spans
                    .iter()
                    .map(|span| span.content.as_ref())
                    .collect();
                assert!(
                    text.chars().count() <= width,
                    "width {width} overflowed: {text:?}"
                );
            }
        }
    }

    #[test]
    fn sections_and_colors_separate_keys_from_descriptions() {
        let theme = Theme::from_mode(ColorMode::Ansi16);
        let lines = help_lines(78, theme);
        let section = lines
            .iter()
            .find(|line| line.spans.iter().any(|span| span.content == "Devices"))
            .expect("Devices section");
        assert_eq!(section.spans[0].style.fg, Some(ratatui::style::Color::Cyan));
        let row = lines
            .iter()
            .find(|line| {
                line.spans
                    .iter()
                    .any(|span| span.content.contains("Toggle tree / list"))
            })
            .expect("Devices row");
        assert_eq!(row.spans[1].style.fg, Some(ratatui::style::Color::Yellow));
        assert!(
            row.spans[1]
                .style
                .add_modifier
                .contains(ratatui::style::Modifier::BOLD)
        );
        assert!(row.spans.last().unwrap().style.fg.is_none());
    }

    #[test]
    fn keys_and_descriptions_align_in_columns() {
        let theme = Theme::from_mode(ColorMode::Ansi16);
        let lines = help_lines(78, theme);
        let line = lines
            .iter()
            .find(|line| {
                line.spans
                    .iter()
                    .any(|span| span.content.contains("Toggle tree / list"))
            })
            .expect("Devices row");
        let text: String = line
            .spans
            .iter()
            .map(|span| span.content.as_ref())
            .collect();
        let desc_column = text.find("Toggle tree / list").expect("description");
        assert!(text.starts_with("  t"), "{text:?}");
        assert_eq!(desc_column, 2 + 16 + 2);
    }

    #[test]
    fn max_scroll_adapts_to_width_and_height() {
        let theme = Theme::from_mode(ColorMode::None);
        let narrow = max_scroll(40, 10, theme);
        let normal = max_scroll(80, 24, theme);
        assert!(narrow > 0);
        assert!(normal > 0);
        assert!(narrow > normal);
        assert!(max_scroll(80, 200, theme) == 0);
    }
}
