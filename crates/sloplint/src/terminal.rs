//! Visible escaping of terminal control characters in untrusted text.

use std::borrow::Cow;
use std::fmt;
use std::io;

/// Escapes terminal and bidi controls (CVE-2021-42574) in untrusted text before display.
///
/// Line mode renders a single line: line feeds are escaped with the other controls. Block mode
/// renders a document: line feeds are structural, and a line whose first non-whitespace
/// characters would forge a CI workflow command has that first colon shown as `\x3a`.
#[derive(Debug, Clone, Copy)]
pub struct TerminalText<'a> {
    text: &'a str,
    keep_newlines: bool,
}

impl<'a> TerminalText<'a> {
    pub fn line(text: &'a str) -> Self {
        TerminalText {
            text,
            keep_newlines: false,
        }
    }

    pub fn block(text: &'a str) -> Self {
        TerminalText {
            text,
            keep_newlines: true,
        }
    }

    pub fn into_text(self) -> Cow<'a, str> {
        if self.needs_escape() {
            Cow::Owned(self.to_string())
        } else {
            Cow::Borrowed(self.text)
        }
    }

    pub fn write_escaped<W: io::Write + ?Sized>(&self, out: &mut W) -> io::Result<()> {
        write!(out, "{}", self)
    }

    fn needs_escape(&self) -> bool {
        if self.keep_newlines {
            self.text.split('\n').any(|line| {
                command_colon(line).is_some() || next_control(line.as_bytes(), 0).is_some()
            })
        } else {
            next_control(self.text.as_bytes(), 0).is_some()
        }
    }
}

/// Reports the next control the shared table escapes at or after `from` as
/// `(offset, byte width, code point)`, or `None` when the rest is clean. The table covers C0
/// except tab, DEL, C1, and the bidi and format controls; newline policy belongs to callers.
pub fn next_control(bytes: &[u8], from: usize) -> Option<(usize, usize, u32)> {
    let mut at = from;
    while at < bytes.len() {
        if bytes[at..].first_chunk::<16>().is_some_and(plain_block) {
            at += 16;
        } else if let Some(found) = control_at(bytes, at) {
            return Some(found);
        } else {
            at += 1;
        }
    }
    None
}

fn control_at(bytes: &[u8], at: usize) -> Option<(usize, usize, u32)> {
    match bytes[at] {
        b'\t' => None,
        byte @ (0x00..=0x1f | 0x7f) => Some((at, 1, u32::from(byte))),
        0xC2 => bytes
            .get(at + 1)
            .copied()
            .filter(|next| (0x80..=0x9f).contains(next))
            .map(|next| (at, 2, u32::from(next))),
        0xD8 => bytes
            .get(at + 1)
            .copied()
            .filter(|&next| next == 0x9C)
            .map(|_| (at, 2, 0x061c)),
        0xE2 => match (bytes.get(at + 1).copied(), bytes.get(at + 2).copied()) {
            (Some(b1), Some(b2)) => {
                let code = (2 << 12) | (u32::from(b1 & 0x3f) << 6) | u32::from(b2 & 0x3f);
                match code {
                    0x200e | 0x200f | 0x202a..=0x202e | 0x2066..=0x2069 => Some((at, 3, code)),
                    _ => None,
                }
            }
            _ => None,
        },
        _ => None,
    }
}

fn plain_block(block: &[u8; 16]) -> bool {
    !block.iter().fold(false, |hit, &byte| {
        hit | (byte < 0x20) | (byte == 0x7f) | (byte == 0xC2) | (byte == 0xD8) | (byte == 0xE2)
    })
}

impl fmt::Display for TerminalText<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if !self.keep_newlines {
            return escaped_controls(self.text, f);
        }
        for (index, line) in self.text.split('\n').enumerate() {
            if index > 0 {
                f.write_str("\n")?;
            }
            if let Some(at) = command_colon(line) {
                escaped_controls(&line[..at], f)?;
                f.write_str("\\x3a")?;
                escaped_controls(&line[at + 1..], f)?;
            } else {
                escaped_controls(line, f)?;
            }
        }
        Ok(())
    }
}

fn command_colon(line: &str) -> Option<usize> {
    let command = line.trim_start();
    command
        .starts_with("::")
        .then(|| line.len() - command.len())
}

/// Escapes a path for the agent header: controls become `\xNN`, and a literal
/// backslash doubles so a name that spells `\x0a` stays distinct from a line feed.
///
/// This is the single encoding boundary for agent paths. JSON output carries the
/// raw name, so a file-opening tool reads the JSON path, and [`unescape_path`]
/// restores the original name from the header text.
pub fn escape_path(text: &str) -> std::borrow::Cow<'_, str> {
    if !text.contains('\\') && next_control(text.as_bytes(), 0).is_none() {
        return std::borrow::Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len() + 8);
    let mut at = 0;
    while at < text.len() {
        if text.as_bytes()[at] == b'\\' {
            out.push_str("\\\\");
            at += 1;
        } else if let Some((off, len, code)) = control_at(text.as_bytes(), at) {
            debug_assert_eq!(off, at);
            if len == 1 {
                out.push_str(&format!("\\x{code:02x}"));
            } else {
                out.push_str(&format!("\\u{{{code:x}}}"));
            }
            at += len;
        } else {
            let width = text[at..].chars().next().map_or(1, char::len_utf8);
            out.push_str(&text[at..at + width]);
            at += width;
        }
    }
    std::borrow::Cow::Owned(out)
}

/// Reverses [`escape_path`]. Returns `None` for a sequence the encoder cannot
/// produce, so a caller that reads a header back can reject a forged name.
pub fn unescape_path(text: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next()? {
            '\\' => out.push('\\'),
            'x' => {
                let a = chars.next()?.to_digit(16)?;
                let b = chars.next()?.to_digit(16)?;
                out.push(char::from_u32(a * 16 + b)?);
            }
            'u' => {
                if chars.next()? != '{' {
                    return None;
                }
                let mut value = 0u32;
                let mut digits = 0;
                loop {
                    let next = chars.next()?;
                    if next == '}' {
                        break;
                    }
                    value = value.checked_mul(16)?.checked_add(next.to_digit(16)?)?;
                    digits += 1;
                }
                if digits == 0 {
                    return None;
                }
                out.push(char::from_u32(value)?);
            }
            _ => return None,
        }
    }
    (escape_path(&out) == text).then_some(out)
}

fn escaped_controls(text: &str, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let bytes = text.as_bytes();
    let mut run = 0;
    let mut at = 0;
    while let Some((off, len, code)) = next_control(bytes, at) {
        f.write_str(&text[run..off])?;
        if len == 1 {
            write!(f, "\\x{code:02x}")?;
        } else {
            write!(f, "\\u{{{code:x}}}")?;
        }
        run = off + len;
        at = run;
    }
    f.write_str(&text[run..])
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;

    use super::{TerminalText, escape_path, next_control, unescape_path};

    #[test]
    fn line_escapes_controls_and_keeps_tab() {
        let shown = TerminalText::line("a\u{1b}]52;c;Zm9v\u{7}b\u{9b}2J\tc").to_string();
        assert_eq!(
            shown, "a\\x1b]52;c;Zm9v\\x07b\\u{9b}2J\tc",
            "ascii controls, DEL, and C1 must render as escapes while tab stays"
        );
    }

    #[test]
    fn into_text_borrows_clean_text_and_escapes_controls() {
        assert!(
            matches!(
                TerminalText::line("plain \u{e9}").into_text(),
                Cow::Borrowed(_)
            ),
            "clean text must come back borrowed"
        );
        assert_eq!(
            TerminalText::line("a\nb").into_text(),
            "a\\x0ab",
            "line mode must escape the line feed"
        );
        assert_eq!(
            TerminalText::block("a\nb").into_text(),
            "a\nb",
            "block mode must keep the line feed"
        );
    }

    #[test]
    fn write_escaped_emits_the_display_bytes() {
        let mut out = Vec::new();
        TerminalText::line("a\x1b[2J\u{9b}")
            .write_escaped(&mut out)
            .unwrap_or_else(|e| panic!("write to a Vec: {e}"));
        assert_eq!(
            out.as_slice(),
            b"a\\x1b[2J\\u{9b}".as_slice(),
            "write_escaped must emit the Display bytes"
        );
    }

    #[test]
    fn block_defuses_workflow_commands_and_keeps_structural_lines() {
        assert_eq!(
            TerminalText::block("a\n::warning file=f").to_string(),
            "a\n\\x3a:warning file=f",
            "block mode must defuse a workflow command forged at a line start"
        );
        assert_eq!(
            TerminalText::block(":label\nmore").to_string(),
            ":label\nmore",
            "a single leading colon is not a workflow command"
        );
        assert_eq!(
            TerminalText::block("a\n::x").into_text(),
            "a\n\\x3a:x",
            "into_text must agree with Display on defused lines"
        );
        assert_eq!(
            TerminalText::block("a\n ::error::x\n\t::warning file=f\n\u{a0}::notice::y")
                .to_string(),
            "a\n \\x3a:error::x\n\t\\x3a:warning file=f\n\u{a0}\\x3a:notice::y",
            "the runner trims leading whitespace, so a padded command must be defused too"
        );
        assert_eq!(
            TerminalText::line("::warning").to_string(),
            "::warning",
            "line mode does not own the line start, so the caller's prefix governs"
        );
    }

    #[test]
    fn control_scanner_shares_the_terminal_table() {
        assert_eq!(next_control(b"a\x7f", 0), Some((1, 1, 0x7f)));
        assert_eq!(next_control("a\u{9b}".as_bytes(), 0), Some((1, 2, 0x9b)));
        assert_eq!(next_control("a\u{61c}".as_bytes(), 0), Some((1, 2, 0x61c)));
        assert_eq!(
            next_control("a\u{202e}".as_bytes(), 0),
            Some((1, 3, 0x202e))
        );
        assert_eq!(
            next_control("a\u{2069}".as_bytes(), 0),
            Some((1, 3, 0x2069))
        );
        assert_eq!(next_control(b"a\n", 0), Some((1, 1, 0x0a)));
        assert_eq!(next_control(b"a\tb", 0), None);
        assert_eq!(next_control(b"clean", 0), None);
        assert_eq!(next_control(b"clean", 3), None);
        assert_eq!(next_control("x\u{202d}y".as_bytes(), 2), None);
    }

    #[test]
    fn agent_path_round_trips_controls_and_literal_escapes() {
        let originals = [
            "",
            "plain.txt",
            "a\nb",
            "a\x1bb",
            "a\u{7f}b",
            "a\u{9b}b",
            "a\u{61c}b",
            "a\u{202e}b",
            "a\u{2069}b",
            "a\tb",
            r"a\x0ab",
            r"a\nb",
            r"a\\b",
            r"a\u{202e}b",
            "trailing\\",
        ];
        for original in originals {
            let escaped = escape_path(original);
            assert_eq!(
                next_control(escaped.as_bytes(), 0),
                None,
                "the escaped form must carry no raw controls: {escaped:?}"
            );
            assert_eq!(
                unescape_path(&escaped),
                Some(original.to_string()),
                "escape_path and unescape_path must round-trip {original:?} \
                 (escaped: {escaped:?})"
            );
        }
        assert_eq!(
            escape_path("a\nb"),
            r"a\x0ab",
            "a real line feed becomes \\x0a"
        );
        assert_eq!(
            escape_path(r"a\x0ab"),
            r"a\\x0ab",
            "a literal backslash spelling \\x0a must stay distinct from a line feed"
        );
        assert_eq!(escape_path("a\x1bb"), r"a\x1bb");
        assert_eq!(
            escape_path("a\u{9b}b"),
            r"a\u{9b}b",
            "a multi-byte control uses the \\u{{...}} form"
        );
        assert_eq!(escape_path("a\u{202e}b"), r"a\u{202e}b");
        assert_eq!(escape_path("\\"), r"\\", "a literal backslash doubles");
    }

    #[test]
    fn agent_path_leaves_plain_names_borrowed() {
        for plain in ["", "src/main.rs", "plain \u{e9} name", "a\tb"] {
            assert!(
                matches!(escape_path(plain), Cow::Borrowed(_)),
                "a plain name needs no escaping or allocation: {plain:?}"
            );
            assert_eq!(escape_path(plain), plain);
        }
        assert!(
            matches!(escape_path("a\nb"), Cow::Owned(_)),
            "a control forces an owned escaping"
        );
        assert!(
            matches!(escape_path(r"a\b"), Cow::Owned(_)),
            "a backslash forces an owned escaping"
        );
        assert!(
            matches!(escape_path("a\u{202e}b"), Cow::Owned(_)),
            "a bidi control forces an owned escaping"
        );
    }

    #[test]
    fn agent_path_keeps_a_colon_followed_by_digits() {
        assert!(
            matches!(escape_path("src/main.rs:42"), Cow::Borrowed(_)),
            "a colon followed by digits is not a control and needs no escaping"
        );
        assert_eq!(escape_path("src/main.rs:42"), "src/main.rs:42");
        assert_eq!(escape_path(":123"), ":123");
        assert_eq!(escape_path("a::123"), "a::123");
        assert_eq!(
            unescape_path("src/main.rs:42"),
            Some("src/main.rs:42".to_string()),
            "the decoder also leaves a colon followed by digits untouched"
        );
        assert_eq!(
            escape_path("a\nb:123"),
            r"a\x0ab:123",
            "the colon and digits survive when a neighbouring control is escaped"
        );
        assert_eq!(
            escape_path(r"a\b:123"),
            r"a\\b:123",
            "the colon and digits survive when a neighbouring backslash is escaped"
        );
        assert_eq!(unescape_path(r"a\x0ab:123"), Some("a\nb:123".to_string()));
        assert_eq!(unescape_path(r"a\\b:123"), Some(r"a\b:123".to_string()));
        assert_eq!(
            escape_path(r"\x3a123"),
            r"\\x3a123",
            "a literal spelling of an escaped colon is not collapsed to a colon"
        );
        assert_eq!(unescape_path(r"\\x3a123"), Some(r"\x3a123".to_string()));
    }

    #[test]
    fn agent_path_decoder_rejects_a_sequence_the_encoder_never_writes() {
        let rejected = [
            r"a\qb",
            r"a\nb",
            r"a\:b",
            "a\\",
            r"a\x",
            r"a\x0",
            r"a\xzzb",
            r"a\x0gb",
            r"a\u202eb",
            r"a\u{}b",
            r"a\u{zz}b",
            r"a\u{202e",
            r"a\u{d800}b",
            r"a\u{110000}b",
            r"a\u{fffffffff}b",
            r"a\x41b",
            r"a\u{a}b",
            "a\nb",
        ];
        for encoded in rejected {
            assert_eq!(
                unescape_path(encoded),
                None,
                "the encoder never writes {encoded:?}, so the decoder must reject it"
            );
        }
    }

    #[test]
    fn agent_path_escapes_a_backslash_before_a_control() {
        for original in ["a\\\nb", "\\\n", "\n\\", "a\\\\\tb"] {
            assert_eq!(
                unescape_path(&escape_path(original)),
                Some(original.to_string()),
                "a backslash before a control must round-trip {original:?}"
            );
        }
        assert_eq!(escape_path("a\\\nb"), "a\\\\\\x0ab");
    }
}
