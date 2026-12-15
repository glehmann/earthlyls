use std::sync::OnceLock;

use ropey::Rope;
use tower_lsp::lsp_types::{Diagnostic, Position, Range};
use tree_sitter::{InputEdit, Node, Point, Query, QueryCursor, StreamingIterator, Tree};

use crate::util::RopeProvider;

pub struct Document {
    pub rope: Rope,
    pub tree: Tree,
    pub bash_trees: Vec<Tree>,
    pub is_open: bool,
    pub diagnostics: Vec<Diagnostic>,
}

impl Default for Document {
    fn default() -> Self {
        Self::new("")
    }
}

impl Document {
    pub fn new(text: &str) -> Self {
        // just start with no bash tree, then get the shell fragment ranges to use with the bash parser
        // and set the actual bash trees
        let rope = Rope::from_str(text);
        let mut doc = Document {
            tree: crate::parser::parse(&rope, None),
            rope,
            bash_trees: Vec::new(),
            is_open: false,
            diagnostics: Vec::new(),
        };
        doc.parse_bash(Vec::new());
        doc
    }

    pub fn open(text: &str) -> Self {
        let mut doc = Self::new(text);
        doc.is_open = true;
        doc
    }

    pub fn full_update(&mut self, text: &str) {
        self.rope = Rope::from_str(text);
        self.tree = crate::parser::parse(&self.rope, None);
        self.parse_bash(Vec::new());
    }

    pub fn update(&mut self, range: Range, text: &str) {
        let start_byte = self.byte(range.start);
        let old_end_byte = self.byte(range.end);
        let start_position = self.byte_to_point(start_byte);
        let old_end_position = self.byte_to_point(old_end_byte);

        // update the rope
        let start = self.rope.byte_to_char(start_byte);
        self.rope.remove(start..self.rope.byte_to_char(old_end_byte));
        self.rope.insert(start, text);

        // update the tree-sitter tree
        let new_end_byte = start_byte + text.len();
        let edit = InputEdit {
            start_byte,
            old_end_byte,
            new_end_byte,
            start_position,
            old_end_position,
            new_end_position: self.byte_to_point(new_end_byte),
        };
        self.tree.edit(&edit);
        self.tree = crate::parser::parse(&self.rope, Some(&self.tree));
        let mut old_bash_trees = std::mem::take(&mut self.bash_trees);
        for tree in old_bash_trees.iter_mut() {
            tree.edit(&edit);
        }
        self.parse_bash(old_bash_trees);
    }

    /// Parses the shell fragments of the document. When the number of fragments did not change,
    /// the parser reuses the old trees, which must already include the edit of the document.
    fn parse_bash(&mut self, old_trees: Vec<Tree>) {
        let ranges: Vec<_> =
            self.captures(shell_fragment_query()).iter().map(|node| node.range()).collect();
        let old_trees = if old_trees.len() == ranges.len() { old_trees } else { Vec::new() };
        self.bash_trees = ranges
            .iter()
            .enumerate()
            .map(|(i, range)| crate::bash_parser::parse(&self.rope, old_trees.get(i), &[*range]))
            .collect();
    }

    /// Converts an LSP position, in UTF-16 code units, to a byte offset in the document.
    /// A position past the end of a line or of the document is moved back to that end.
    pub fn byte(&self, pos: Position) -> usize {
        let line = (pos.line as usize).min(self.rope.len_lines() - 1);
        let line_start = self.rope.line_to_char(line);
        let character = (pos.character as usize).min(self.line_len_utf16(line));
        let cu = self.rope.char_to_utf16_cu(line_start) + character;
        self.rope.char_to_byte(self.rope.utf16_cu_to_char(cu))
    }

    /// The length of a line in UTF-16 code units, without its line break.
    pub fn line_len_utf16(&self, line: usize) -> usize {
        let text = self.rope.line(line);
        let line_break =
            text.chars_at(text.len_chars()).reversed().take_while(|c| *c == '\n' || *c == '\r');
        text.len_utf16_cu() - line_break.count()
    }

    fn byte_to_point(&self, byte: usize) -> Point {
        let row = self.rope.byte_to_line(byte);
        Point::new(row, byte - self.rope.line_to_byte(row))
    }

    /// Converts an LSP position to a tree-sitter point, whose column is in bytes.
    pub fn point(&self, pos: Position) -> Point {
        self.byte_to_point(self.byte(pos))
    }

    /// Converts a tree-sitter point to an LSP position, whose character is in UTF-16 code units.
    pub fn position(&self, point: Point) -> Position {
        // in an ASCII document, a byte is a UTF-16 code unit, and ropey knows the length of the
        // rope in bytes and in characters without scanning it
        let character = if self.rope.len_bytes() == self.rope.len_chars() {
            point.column
        } else {
            let line = self.rope.line(point.row);
            line.char_to_utf16_cu(line.byte_to_char(point.column))
        };
        Position { line: point.row as u32, character: character as u32 }
    }

    pub fn lsp_range(&self, range: tree_sitter::Range) -> Range {
        Range { start: self.position(range.start_point), end: self.position(range.end_point) }
    }

    pub fn ts_range(&self, range: Range) -> std::ops::Range<Point> {
        self.point(range.start)..self.point(range.end)
    }

    pub fn captures<'doc>(&'doc self, query: &Query) -> Vec<Node<'doc>> {
        let mut query_cursor = QueryCursor::new();
        let mut captures =
            query_cursor.captures(query, self.tree.root_node(), RopeProvider(self.rope.slice(..)));
        let mut res: Vec<Node<'doc>> = Vec::new();
        while let Some((m, _)) = captures.next() {
            for c in m.captures() {
                res.push(c.node);
            }
        }
        res
    }

    pub fn bash_captures<'doc>(&'doc self, query: &Query) -> Vec<Node<'doc>> {
        let mut query_cursor = QueryCursor::new();
        let mut res: Vec<Node<'doc>> = Vec::new();
        for tree in self.bash_trees.iter() {
            let mut captures =
                query_cursor.captures(query, tree.root_node(), RopeProvider(self.rope.slice(..)));
            while let Some((m, _)) = captures.next() {
                for c in m.captures() {
                    res.push(c.node);
                }
            }
        }
        res
    }

    pub fn node_content(&self, node: Node) -> String {
        self.rope.byte_slice(node.byte_range()).to_string()
    }
}

fn shell_fragment_query() -> &'static Query {
    static QUERY: OnceLock<Query> = OnceLock::new();
    QUERY.get_or_init(|| {
        Query::new(&crate::parser::language(), r"(shell_fragment) @shell_fragment").unwrap()
    })
}

#[cfg(test)]
mod tests {
    use tower_lsp::lsp_types::{Position, Range};

    use crate::document::Document;

    const SHORT_EARTHFILE: &str = "VERSION 0.8\n";
    const FROM_ALPINE: &str = "FROM alpine\n";
    const EARTHFILE_TREE: &str = "(source_file (version_command version: (version_major_minor)) base_target: (block (from_command (image_spec name: (image_name)))))";

    #[test]
    fn should_create_empty() {
        let doc = Document::default();
        assert_eq!(doc.rope, "");
        assert_eq!(doc.rope.len_lines() - 1, 0);
        assert_eq!(doc.tree.root_node().to_string(), "(source_file)");
    }

    #[test]
    fn should_create_from_str() {
        let text = format!("{SHORT_EARTHFILE}{FROM_ALPINE}");
        let doc = Document::new(&text);
        assert_eq!(doc.rope, text[..]);
        assert_eq!(doc.rope.len_lines() - 1, 2);
        assert_eq!(doc.tree.root_node().to_string(), EARTHFILE_TREE);
    }

    #[test]
    fn should_update_at_eof() {
        let text = format!("{SHORT_EARTHFILE}{FROM_ALPINE}");
        let mut doc = Document::new(SHORT_EARTHFILE);
        doc.update(
            Range {
                start: Position { line: 1, character: 0 },
                end: Position { line: 1, character: 0 },
            },
            FROM_ALPINE,
        );
        assert_eq!(doc.rope, text[..]);
        assert_eq!(doc.tree.root_node().to_string(), EARTHFILE_TREE);
    }

    // "é" is two bytes and one UTF-16 code unit, "🦀" is four bytes and two UTF-16 code units
    const NON_ASCII: &str = "VERSION 0.8\nfoo:\n    RUN echo é🦀 && true\n";

    #[test]
    fn should_convert_positions() {
        let doc = Document::new(NON_ASCII);
        let pos = Position { line: 2, character: 16 }; // just after the crab
        let point = doc.point(pos);
        assert_eq!(point, tree_sitter::Point::new(2, 19));
        assert_eq!(doc.position(point), pos);
        // a position past the end of a line stays on that line
        assert_eq!(doc.point(Position { line: 1, character: 100 }), tree_sitter::Point::new(1, 4));
        // a position past the end of the document goes to its end
        assert_eq!(doc.byte(Position { line: 100, character: 0 }), NON_ASCII.len());
    }

    #[test]
    fn should_update_after_non_ascii() {
        let mut doc = Document::new(NON_ASCII);
        // replace "true" with "false"
        doc.update(
            Range {
                start: Position { line: 2, character: 20 },
                end: Position { line: 2, character: 24 },
            },
            "false",
        );
        let text = NON_ASCII.replace("true", "false");
        assert_eq!(doc.rope, text[..]);
        let fresh = Document::new(&text);
        assert_eq!(doc.tree.root_node().to_sexp(), fresh.tree.root_node().to_sexp());
        assert_eq!(doc.tree.root_node().range(), fresh.tree.root_node().range());
        assert_eq!(doc.bash_trees.len(), fresh.bash_trees.len());
        for (t, f) in doc.bash_trees.iter().zip(fresh.bash_trees.iter()) {
            assert_eq!(t.root_node().to_sexp(), f.root_node().to_sexp());
        }
    }

    #[test]
    fn should_update_across_lines() {
        let mut doc = Document::new(NON_ASCII);
        // join the last two lines, and add a new one
        doc.update(
            Range {
                start: Position { line: 1, character: 4 },
                end: Position { line: 2, character: 4 },
            },
            "\n  ARG é=1\n",
        );
        let text = "VERSION 0.8\nfoo:\n  ARG é=1\nRUN echo é🦀 && true\n";
        assert_eq!(doc.rope, text);
        assert_eq!(doc.tree.root_node().to_sexp(), Document::new(text).tree.root_node().to_sexp());
    }

    fn assert_same_trees(doc: &Document, text: &str) {
        let fresh = Document::new(text);
        assert_eq!(doc.rope, text);
        assert_eq!(doc.tree.root_node().to_sexp(), fresh.tree.root_node().to_sexp());
        assert_eq!(doc.bash_trees.len(), fresh.bash_trees.len());
        for (t, f) in doc.bash_trees.iter().zip(fresh.bash_trees.iter()) {
            assert_eq!(t.root_node().to_sexp(), f.root_node().to_sexp());
            assert_eq!(t.root_node().range(), f.root_node().range());
        }
    }

    #[test]
    fn should_update_bash_trees() {
        let text = "VERSION 0.8\nfoo:\n    RUN echo a\n    RUN ls | wc -l\n";
        let mut doc = Document::new(text);
        // edit the first fragment, which moves the second one
        let range = Range {
            start: Position { line: 2, character: 13 },
            end: Position { line: 2, character: 14 },
        };
        doc.update(range, "if true; then echo b; fi");
        assert_same_trees(&doc, &text.replace("echo a", "echo if true; then echo b; fi"));
        // add a fragment
        let range = Range {
            start: Position { line: 2, character: 0 },
            end: Position { line: 2, character: 0 },
        };
        doc.update(range, "    RUN true\n");
        let text = "VERSION 0.8\nfoo:\n    RUN true\n    RUN echo if true; then echo b; fi\n    RUN ls | wc -l\n";
        assert_same_trees(&doc, text);
        // break the syntax of a fragment
        let range = Range {
            start: Position { line: 3, character: 27 },
            end: Position { line: 3, character: 37 },
        };
        doc.update(range, "");
        assert_same_trees(&doc, &text.replace("echo b; fi", ""));
    }
}
