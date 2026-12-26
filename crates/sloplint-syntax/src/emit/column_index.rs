use sloplint_core::role::RoleRegion;

const BLOCK: usize = 32;

/// Turns one source's byte columns into the one-based character columns that
/// findings carry, so Unicode before an item cannot move its finding into or out
/// of the item's span. Many regions can share a line, so a long prefix is counted
/// once and then looked up. Every call on one value must pass the same `src`.
#[derive(Default)]
pub(crate) struct Columns {
    /// `marks[i]` counts the characters in the first `(i + 1) * BLOCK` bytes.
    marks: Vec<usize>,
}

impl Columns {
    pub(crate) fn characters(
        &mut self,
        src: &str,
        line_starts: &[u32],
        region: RoleRegion,
    ) -> RoleRegion {
        let mut column = |line: u32, byte_column: u32| {
            let Some(&line_start) = line
                .checked_sub(1)
                .and_then(|index| line_starts.get(index as usize))
            else {
                return 1;
            };
            self.column(src, line_start as usize, byte_column as usize)
        };
        RoleRegion {
            start_column: column(region.start_line, region.start_column),
            end_column: column(region.end_line, region.end_column),
            ..region
        }
    }

    fn column(&mut self, src: &str, line_start: usize, byte_column: usize) -> u32 {
        let byte = line_start.saturating_add(byte_column);
        let chars = match src.get(line_start..byte) {
            Some(prefix) if prefix.len() <= BLOCK => chars_starting_in(prefix.as_bytes()),
            Some(_) => self.chars_before(src, byte) - self.chars_before(src, line_start),
            None => byte_column,
        };
        u32::try_from(chars.saturating_add(1)).unwrap_or(u32::MAX)
    }

    fn chars_before(&mut self, src: &str, byte: usize) -> usize {
        let bytes = src.as_bytes();
        let block = byte / BLOCK;
        while self.marks.len() < block {
            let from = self.marks.len() * BLOCK;
            let seen = self.marks.last().copied().unwrap_or(0);
            self.marks
                .push(seen + chars_starting_in(&bytes[from..from + BLOCK]));
        }
        let seen = block.checked_sub(1).map_or(0, |last| self.marks[last]);
        seen + chars_starting_in(&bytes[block * BLOCK..byte])
    }
}

fn chars_starting_in(bytes: &[u8]) -> usize {
    #[cfg(test)]
    COLUMN_SCAN.set(COLUMN_SCAN.get() + bytes.len());
    bytes.iter().filter(|&&byte| byte & 0xC0 != 0x80).count()
}

#[cfg(test)]
thread_local! {
    static COLUMN_SCAN: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
mod tests {
    use sloplint_core::lang::Lang;
    use sloplint_core::role::{CodeRole, RoleRegion};

    use super::{COLUMN_SCAN, Columns};
    use crate::{CustomRules, FileInput, Parsers, analyze};

    #[test]
    fn many_regions_on_one_line_do_not_rescan_the_prefix() {
        let call = "test(\x27é\x27,()=>{})";
        let source = format!("/*é*/ {}", format!("{call}; ").repeat(400));
        let custom = CustomRules::compile(&[]).expect("empty custom rules compile");
        let input = FileInput {
            lang: Lang::TypeScript,
            path: "compact.test.ts",
            source: &source,
            role: CodeRole::Test,
        };
        COLUMN_SCAN.set(0);
        let analysis = analyze(&mut Parsers::new(), &input, &custom);
        let scanned = COLUMN_SCAN.get();

        let columns: Vec<(u32, u32)> = analysis
            .facts
            .regions
            .iter()
            .map(|region| (region.start_column, region.end_column))
            .collect();
        let width = u32::try_from(call.chars().count()).unwrap();
        let expected: Vec<(u32, u32)> = source
            .match_indices(call)
            .map(|(at, _)| {
                let start = u32::try_from(source[..at].chars().count()).unwrap() + 1;
                (start, start + width)
            })
            .collect();
        assert_eq!(columns, expected);
        assert!(
            scanned <= 4 * source.len(),
            "scanned {scanned} bytes for a {}-byte line with {} regions",
            source.len(),
            expected.len()
        );
    }

    #[test]
    fn indexed_columns_match_counting_each_prefix() {
        let long = "a é 한 🎉 ".repeat(20);
        let source = format!("{long}\r\n\nshort é\n{long}é");
        let mut columns = Columns::default();
        for byte in (0..=source.len()).chain((0..=source.len()).rev()) {
            let line_start = source.as_bytes()[..byte]
                .iter()
                .rposition(|&b| b == b'\n')
                .map_or(0, |newline| newline + 1);
            let chars = source
                .get(line_start..byte)
                .map_or(byte - line_start, |prefix| prefix.chars().count());
            assert_eq!(
                columns.column(&source, line_start, byte - line_start),
                u32::try_from(chars + 1).unwrap(),
                "byte {byte}"
            );
        }
    }

    #[test]
    fn unicode_before_an_item_keeps_its_character_columns() {
        let custom = CustomRules::compile(&[]).expect("empty custom rules compile");
        let bounds = |lang, path, source: &str| -> Vec<(u32, u32, u32, u32)> {
            let input = FileInput {
                lang,
                path,
                source,
                role: CodeRole::Test,
            };
            analyze(&mut Parsers::new(), &input, &custom)
                .facts
                .regions
                .iter()
                .map(|r| (r.start_line, r.start_column, r.end_line, r.end_column))
                .collect()
        };
        let script = "/* é 한 🎉 */ describe('ß', () => { test('é', () => {}); it('한글 이름을 길게 쓴다', () => {\r\n  /* ñ */ test('x', () => {}); }); }); /* ü */ test('y', () => {});\r\n";
        assert_eq!(
            bounds(Lang::TypeScript, "a.test.ts", script),
            [
                (1, 13, 2, 38),
                (1, 35, 1, 54),
                (1, 56, 2, 34),
                (2, 11, 2, 30),
                (2, 48, 2, 67),
            ]
        );
        let rust = "mod m {\n    /* é 한 🎉 padding past one block */ #[test]\n    fn f() { let _s = \"ü\"; } /* é */\n}\n";
        assert_eq!(bounds(Lang::Rust, "a.rs", rust), [(2, 40, 3, 29)]);
    }

    #[test]
    fn out_of_range_lines_and_overflowing_columns_saturate_without_panicking() {
        let mut columns = Columns::default();
        let region = RoleRegion {
            start_line: 0,
            start_column: 5,
            end_line: 99,
            end_column: u32::MAX,
            role: CodeRole::Test,
        };
        let mapped = columns.characters("fn f() {}\n", &[0], region);
        assert_eq!((mapped.start_column, mapped.end_column), (1, 1));
        assert_eq!(
            columns.column("fn f() {}\n", usize::MAX, usize::MAX),
            u32::MAX
        );
    }
}
