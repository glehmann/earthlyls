use std::cell::RefCell;

use ropey::Rope;
use tree_sitter::{Language, Parser, Range, Tree};

use crate::parser::{new_parser, read_rope};

thread_local! {
    static PARSER: RefCell<Parser> = RefCell::new(new_parser(&language()));
}

pub fn language() -> Language {
    tree_sitter_bash::LANGUAGE.into()
}

pub fn parse(rope: &Rope, old_tree: Option<&Tree>, included_ranges: &[Range]) -> Tree {
    PARSER.with_borrow_mut(|parser| {
        parser.set_included_ranges(included_ranges).unwrap();
        parser.parse_with_options(&mut read_rope(rope), old_tree, None).unwrap()
    })
}
