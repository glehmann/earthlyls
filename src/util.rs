use clean_path::Clean;
use glob_match::glob_match;
use path_slash::PathBufExt;
use ropey::RopeSlice;
use tower_lsp::{jsonrpc::Error, lsp_types::Url};
use tree_sitter::{Node, TextProvider};

/// Adapter to use a rope slice in tree-sitter queries
pub struct RopeProvider<'a>(pub RopeSlice<'a>);
impl<'a> TextProvider<&'a str> for RopeProvider<'a> {
    type I = ropey::iter::Chunks<'a>;
    fn text(&mut self, node: Node) -> Self::I {
        self.0.byte_slice(node.start_byte()..node.end_byte()).chunks()
    }
}

/// Returns the node and all its descendants, in document order. A tree cursor walks the tree much
/// faster than a query that matches a single kind of node.
pub fn descendants(node: Node) -> impl Iterator<Item = Node> {
    let mut cursor = node.walk();
    let mut done = false;
    std::iter::from_fn(move || {
        if done {
            return None;
        }
        let node = cursor.node();
        if !cursor.goto_first_child() {
            while !cursor.goto_next_sibling() {
                if !cursor.goto_parent() {
                    done = true;
                    break;
                }
            }
        }
        Some(node)
    })
}

pub fn request_failed(msg: &str) -> Error {
    Error {
        code: tower_lsp::jsonrpc::ErrorCode::ServerError(-32803),
        message: std::borrow::Cow::Owned(msg.to_owned()),
        data: None,
    }
}

/// Tells whether earthfile_ref, found in the origin document, points to the target document.
/// A document that is not a file, like an unsaved buffer, never matches.
pub fn is_earthfile_ref_match(origin: &Url, earthfile_ref: &str, target_uri: &Url) -> bool {
    let (Ok(origin), Ok(target)) = (origin.to_file_path(), target_uri.to_file_path()) else {
        return false;
    };
    let Some(dir) = origin.parent() else {
        return false;
    };
    let pattern = dir.join(earthfile_ref).join("Earthfile").clean().to_slash_lossy().to_string();
    glob_match(&pattern, &target.to_slash_lossy())
}
