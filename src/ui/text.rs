use std::time::Instant;

/// Render attacker-controlled USBGuard text safely for a terminal.
pub fn sanitize(input: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let char_count = input.chars().count();
    if char_count <= max_chars {
        return input.chars().map(sanitize_char).collect();
    }
    let mut output = String::new();
    let char_limit = max_chars.saturating_sub(1);
    for character in input.chars().take(char_limit) {
        output.push(sanitize_char(character));
    }
    output.push('…');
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
        '\u{00AD}'
            | '\u{061C}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}'
            | '\u{FEFF}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{FFF9}'..='\u{FFFB}'
            | '\u{E0000}'..='\u{E007F}'
            | '\u{E0100}'..='\u{E01EF}'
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
        let text = "evil\u{1b}[31mname\u{202e}\u{200b}\u{061c}\u{206a}\u{fff9}\u{e0001}\u{180e}\u{00ad}\u{e0100}\nnext";
        let sanitized = sanitize(text, 100);
        assert!(!sanitized.contains('\u{1b}'));
        assert!(!sanitized.contains('\u{202e}'));
        assert!(!sanitized.contains('\u{200b}'));
        assert!(!sanitized.contains('\u{61c}'));
        assert!(!sanitized.contains('\u{206a}'));
        assert!(!sanitized.contains('\u{fff9}'));
        assert!(!sanitized.contains('\u{e0001}'));
        assert!(!sanitized.contains('\u{180e}'));
        assert!(!sanitized.contains('\u{ad}'));
        assert!(!sanitized.contains('\u{e0100}'));
        assert!(sanitized.contains("next"));
        assert_eq!(sanitize("abcdef", 4), "abc…");
        assert_eq!(sanitize("abcd", 4), "abcd");
        assert_eq!(sanitize("abcdef", 0), "");
    }

    #[test]
    fn age_format_handles_missing_and_recent_values() {
        assert_eq!(format_age(None), "never");
        assert_eq!(format_age(Some(Instant::now())), "just now");
    }
}
