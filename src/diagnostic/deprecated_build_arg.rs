use tower_lsp::lsp_types::*;
use tree_sitter::Node;

use crate::document::Document;

pub fn deprecated_build_arg(doc: &Document, node: Node) -> Diagnostic {
    Diagnostic {
        range: doc.lsp_range(node.range()),
        message: "--build-arg is deprecated. Use --<build-arg-key>=<build-arg-value> instead."
            .to_string(),
        severity: Some(DiagnosticSeverity::WARNING),
        source: Some(super::SOURCE.to_string()),
        ..Default::default()
    }
}
