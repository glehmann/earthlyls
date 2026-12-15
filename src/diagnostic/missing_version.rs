use std::sync::OnceLock;

use tower_lsp::{jsonrpc::Result, lsp_types::*};
use tree_sitter::Query;

use crate::document::Document;

pub fn missing_version(doc: &Document) -> Result<Vec<Diagnostic>> {
    // make sure to find a VERSION command at the root of the file
    let at_root = |node: &tree_sitter::Node| {
        node.parent().is_some_and(|parent| parent.grammar_name() == "source_file")
    };
    if doc.captures(version_query()).iter().any(at_root) {
        Ok(Vec::new())
    } else {
        Ok(vec![Diagnostic {
            range: Range::default(),
            message: "no version specified".to_string(),
            severity: Some(DiagnosticSeverity::ERROR),
            source: Some(super::SOURCE.to_string()),
            ..Default::default()
        }])
    }
}

fn version_query() -> &'static Query {
    static QUERY: OnceLock<Query> = OnceLock::new();
    QUERY.get_or_init(|| {
        Query::new(&crate::parser::language(), r"(version_command) @version_command").unwrap()
    })
}
