use std::cell::RefCell;

use ropey::Rope;
use tree_sitter::{Language, Parser, Point, Tree};

thread_local! {
    // each thread gets its own parser, so that several threads can parse at the same time
    static PARSER: RefCell<Parser> = RefCell::new(new_parser(&language()));
}

pub fn language() -> Language {
    tree_sitter_earthfile::language()
}

pub fn new_parser(language: &Language) -> Parser {
    let mut parser = Parser::new();
    parser.set_language(language).expect("Unable to load the language");
    parser
}

pub fn parse(rope: &Rope, old_tree: Option<&Tree>) -> Tree {
    PARSER.with_borrow_mut(|parser| {
        parser.parse_with_options(&mut read_rope(rope), old_tree, None).unwrap()
    })
}

/// Returns a callback that gives the text of the rope to a tree-sitter parser, chunk by chunk.
pub fn read_rope<'a>(rope: &'a Rope) -> impl FnMut(usize, Point) -> &'a [u8] {
    move |byte, _| match rope.get_chunk_at_byte(byte) {
        Some((text, start, _, _)) => &text.as_bytes()[byte - start..],
        None => &[],
    }
}
