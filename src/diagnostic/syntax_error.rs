use tower_lsp::lsp_types::*;
use tree_sitter::Node;

use crate::document::Document;

pub fn syntax_error(doc: &Document) -> Vec<Diagnostic> {
    let mut errors = Vec::new();
    outer_errors(doc.tree.root_node(), &mut errors);
    let mut ds: Vec<_> = errors
        .iter()
        .map(|node| Diagnostic {
            range: doc.lsp_range(node.range()),
            message: "syntax error".to_string(),
            severity: Some(DiagnosticSeverity::ERROR),
            ..Default::default()
        })
        .collect();
    errors.clear();
    for tree in &doc.bash_trees {
        outer_errors(tree.root_node(), &mut errors);
    }
    ds.extend(errors.iter().map(|node| Diagnostic {
        range: doc.lsp_range(node.range()),
        message: "shell syntax error".to_string(),
        severity: Some(DiagnosticSeverity::ERROR),
        source: Some(super::SOURCE.to_string()),
        ..Default::default()
    }));
    ds
}

/// Collects the error nodes that are not nested in another one. The walk only enters the nodes
/// that contain an error, so it skips most of the tree.
fn outer_errors<'a>(node: Node<'a>, errors: &mut Vec<Node<'a>>) {
    if node.is_error() {
        errors.push(node);
    } else if node.has_error() {
        for child in node.children(&mut node.walk()) {
            outer_errors(child, errors);
        }
    }
}
