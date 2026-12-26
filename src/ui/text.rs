use std::time::Instant;

/// Render attacker-controlled USBGuard text safely for a terminal.
pub fn sanitize(input: &str, max_chars: usize) -> String {
    let mut output = String::new();
    let mut truncated = false;
    let char_limit = max_chars.saturating_sub(1);
    for (index, character) in input.chars().enumerate() {
        if index >= char_limit {
            truncated = true;
            break;
        }
        output.push(sanitize_char(character));
    }
    if truncated {
        output.push('…');
    }
    output
}

fn sanitize_char(character: char) -> char {
    if character == '\n' || character == '\r' || character == '\t' {
        return ' ';
    }
    if character.is_control() || is_forbidden_format_char(character) {
        return '?';
    }
    character
}

fn is_forbidden_format_char(character: char) -> bool {
    matches!(
        character,
        '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2069}'
            | '\u{FEFF}'
            | '\u{2028}'
            | '\u{2029}'
    )
}

pub fn format_age(timestamp: Option<Instant>) -> String {
    let Some(timestamp) = timestamp else {
        return "never".to_owned();
    };
    let seconds = timestamp.elapsed().as_secs();
    if seconds == 0 {
        "just now".to_owned()
    } else if seconds < 60 {
        format!("{seconds}s ago")
    } else if seconds < 3_600 {
        format!("{}m ago", seconds / 60)
    } else if seconds < 86_400 {
        format!("{}h ago", seconds / 3_600)
    } else {
        format!("{}d ago", seconds / 86_400)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_terminal_control_and_bidi_characters() {
        let text = "evil\u{1b}[31mname\u{202e}\u{200b}\nnext";
        let sanitized = sanitize(text, 100);
        assert!(!sanitized.contains('\u{1b}'));
        assert!(!sanitized.contains('\u{202e}'));
        assert!(!sanitized.contains('\u{200b}'));
        assert!(sanitized.contains("next"));
        assert_eq!(sanitize("abcdef", 4), "abc…");
    }

    #[test]
    fn age_format_handles_missing_and_recent_values() {
        assert_eq!(format_age(None), "never");
        assert_eq!(format_age(Some(Instant::now())), "just now");
    }
}
