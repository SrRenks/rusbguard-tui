//! Sensitive-data masking for operator-facing text.

use crate::ui::text::sanitize;

pub const MASK: &str = "<masked>";

/// Mask serial and hash values in policy-rule or device-rule text.
pub fn mask_rule_text(raw: &str) -> String {
    let chars: Vec<char> = raw.chars().collect();
    let mut output = String::new();
    let mut index = 0;
    while index < chars.len() {
        let character = chars[index];
        if character == '"' {
            copy_quoted(&chars, &mut index, &mut output);
            continue;
        }
        if character.is_ascii_alphabetic() || character == '_' || character == '-' {
            let start = index;
            while index < chars.len()
                && (chars[index].is_ascii_alphanumeric()
                    || chars[index] == '_'
                    || chars[index] == '-')
            {
                index += 1;
            }
            let word: String = chars[start..index].iter().collect();
            output.push_str(&word);
            if matches!(word.as_str(), "serial" | "hash" | "parent-hash") {
                mask_following_value(&chars, &mut index, &mut output);
            }
            continue;
        }
        output.push(character);
        index += 1;
    }
    output
}

/// Mask known sensitive rule fields and sanitize attacker-controlled text.
pub fn masked_text(input: &str, max_chars: usize) -> String {
    sanitize(&mask_rule_text(input), max_chars)
}

fn copy_quoted(chars: &[char], index: &mut usize, output: &mut String) {
    output.push('"');
    *index += 1;
    while *index < chars.len() {
        let character = chars[*index];
        output.push(character);
        *index += 1;
        if character == '\\' && *index < chars.len() {
            output.push(chars[*index]);
            *index += 1;
        } else if character == '"' {
            return;
        }
    }
}

fn mask_following_value(chars: &[char], index: &mut usize, output: &mut String) {
    while *index < chars.len() && chars[*index].is_whitespace() {
        output.push(chars[*index]);
        *index += 1;
    }
    let Some(&next) = chars.get(*index) else {
        return;
    };
    if next == '"' {
        output.push('"');
        *index += 1;
        let mut closed = false;
        while *index < chars.len() {
            let character = chars[*index];
            *index += 1;
            if character == '\\' && *index < chars.len() {
                *index += 1;
            } else if character == '"' {
                closed = true;
                break;
            }
        }
        output.push_str(MASK);
        if closed {
            output.push('"');
        }
    } else if next != '{' && next != '}' {
        while *index < chars.len()
            && !chars[*index].is_whitespace()
            && chars[*index] != '{'
            && chars[*index] != '}'
        {
            *index += 1;
        }
        output.push_str(MASK);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_serial_hash_and_parent_hash_values() {
        let raw = "allow id 1:2 serial \"SERIAL-SECRET\" hash \"HASH-SECRET\" \
                   parent-hash PARENT-SECRET name \"Keyboard\"";
        let masked = mask_rule_text(raw);
        assert!(!masked.contains("SERIAL-SECRET"));
        assert!(!masked.contains("HASH-SECRET"));
        assert!(!masked.contains("PARENT-SECRET"));
        assert!(masked.contains("serial \"<masked>\""));
        assert!(masked.contains("hash \"<masked>\""));
        assert!(masked.contains("parent-hash <masked>"));
        assert!(masked.contains("name \"Keyboard\""));
    }

    #[test]
    fn escapes_and_embedded_words_do_not_bypass_masking() {
        let raw = "allow serial \"escaped \\\" secret\" name serial-number hash ABC";
        let masked = mask_rule_text(raw);
        assert!(!masked.contains("secret"));
        assert!(!masked.contains("ABC"));
        assert!(masked.contains("name serial-number"));
    }

    #[test]
    fn masked_text_sanitizes_controls_after_masking() {
        let raw = "reject serial \"SECRET\u{1b}[31m\u{061c}\"";
        let masked = masked_text(raw, 100);
        assert!(!masked.contains("SECRET"));
        assert!(!masked.contains('\u{1b}'));
        assert!(!masked.contains('\u{61c}'));
    }
}
