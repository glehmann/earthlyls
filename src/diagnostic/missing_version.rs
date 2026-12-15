use tower_lsp::lsp_types::*;

use crate::document::Document;

pub fn missing_version(doc: &Document) -> Option<Diagnostic> {
    // make sure to find a VERSION command at the root of the file
    let root = doc.tree.root_node();
    if root.children(&mut root.walk()).any(|node| node.kind() == "version_command") {
        return None;
    }
    Some(Diagnostic {
        range: Range::default(),
        message: "no version specified".to_string(),
        severity: Some(DiagnosticSeverity::ERROR),
        source: Some(super::SOURCE.to_string()),
        ..Default::default()
    })
}
