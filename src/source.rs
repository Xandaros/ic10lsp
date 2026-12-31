//! Tree-sitter counts bytes in a UTF-8 buffer. LSP positions use the encoding
//! negotiated at initialization, which defaults to UTF-16.

use tower_lsp::lsp_types::{Position, PositionEncodingKind, Range};
use tree_sitter::Point;

pub(crate) struct Source {
    text: String,
    line_starts: Vec<usize>,
    utf16: bool,
}

impl Source {
    pub fn new(text: String, encoding: &PositionEncodingKind) -> Self {
        let line_starts = std::iter::once(0)
            .chain(text.match_indices('\n').map(|(i, _)| i + 1))
            .collect();
        Self {
            text,
            line_starts,
            utf16: *encoding == PositionEncodingKind::UTF16,
        }
    }

    pub fn as_bytes(&self) -> &[u8] {
        self.text.as_bytes()
    }

    fn line(&self, row: usize) -> &str {
        let Some(&start) = self.line_starts.get(row) else {
            return "";
        };
        let end = self
            .line_starts
            .get(row + 1)
            .map_or(self.text.len(), |i| i - 1);
        let line = &self.text[start..end];
        line.strip_suffix('\r').unwrap_or(line)
    }

    /// Clip oversized positions to the line and partial characters to their start.
    pub fn point(&self, position: Position) -> Point {
        let row = position.line as usize;
        let line = self.line(row);
        let mut units = position.character as usize;
        let mut column = 0;
        if self.utf16 {
            for ch in line.chars() {
                if units < ch.len_utf16() {
                    break;
                }
                units -= ch.len_utf16();
                column += ch.len_utf8();
            }
        } else {
            column = byte_boundary(line, units);
        }
        Point::new(row, column)
    }

    pub fn position(&self, point: Point) -> Position {
        let line = self.line(point.row);
        let byte = byte_boundary(line, point.column);
        let column = if self.utf16 {
            line[..byte].encode_utf16().count()
        } else {
            byte
        };
        Position::new(point.row as u32, column as u32)
    }

    pub fn range(&self, range: tree_sitter::Range) -> Range {
        Range::new(
            self.position(range.start_point),
            self.position(range.end_point),
        )
    }
}

// A configured column limit or a client cursor can fall inside a UTF-8 character.
fn byte_boundary(line: &str, column: usize) -> usize {
    let mut byte = column.min(line.len());
    while !line.is_char_boundary(byte) {
        byte -= 1;
    }
    byte
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn position_round_trip_and_clipping() {
        for (kind, width) in [
            (PositionEncodingKind::UTF8, 8),
            (PositionEncodingKind::UTF16, 4),
        ] {
            let text = Source::new("first\r\na中🦀\r\n".into(), &kind);
            let end = Position::new(1, width);
            assert_eq!(text.position(Point::new(1, 8)), end);
            assert_eq!(text.point(end), Point::new(1, 8));
            assert_eq!(text.point(Position::new(1, width - 1)), Point::new(1, 4));
            assert_eq!(text.point(Position::new(1, 99)), Point::new(1, 8));
            assert_eq!(text.point(Position::new(2, 99)), Point::new(2, 0));
            assert_eq!(text.position(Point::new(1, 2)), Position::new(1, 1));
        }
    }
}
