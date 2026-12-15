use tower_lsp::lsp_types::*;
use tree_sitter::Node;

use crate::document::Document;

pub fn unknown_option(doc: &Document, node: Node) -> Diagnostic {
    Diagnostic {
        range: doc.lsp_range(node.range()),
        message: "unknown option".to_string(),
        severity: Some(DiagnosticSeverity::ERROR),
        source: Some(super::SOURCE.to_string()),
        ..Default::default()
    }
}
