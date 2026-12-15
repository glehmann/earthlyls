#![allow(deprecated)]
use std::collections::HashMap;
use std::sync::{atomic::Ordering, OnceLock};

use tower_lsp::{jsonrpc::Result, lsp_types::*};
use tree_sitter::{Node, Query, QueryCursor, StreamingIterator};

use crate::{backend::Backend, document::Document, util::RopeProvider};

pub fn document_symbol(
    backend: &Backend,
    params: DocumentSymbolParams,
) -> Result<Option<DocumentSymbolResponse>> {
    let uri = &params.text_document.uri;
    let doc = &backend.doc(uri)?;
    Ok(Some(if backend.hierarchical_symbols.load(Ordering::Relaxed) {
        DocumentSymbolResponse::Nested(nested_symbols(doc))
    } else {
        DocumentSymbolResponse::Flat(symbols(uri, doc))
    }))
}

/// Returns the name nodes of the symbols of the document, with their kind, in the document order.
fn symbol_nodes(doc: &Document) -> Vec<(Node<'_>, SymbolKind)> {
    let query = symbol_query();
    let symbol_idx = query.capture_index_for_name("symbol").unwrap();
    let mut cursor = QueryCursor::new();
    let mut matches = cursor.matches(query, doc.tree.root_node(), RopeProvider(doc.rope.slice(..)));
    let mut res = Vec::new();
    while let Some(m) = matches.next() {
        let Some(symbol_capture) = m.captures().iter().find(|c| c.index == symbol_idx) else {
            continue;
        };
        let kind = match m.pattern_index {
            0 => SymbolKind::FUNCTION,
            2 => SymbolKind::KEY,
            _ => SymbolKind::VARIABLE,
        };
        res.push((symbol_capture.node, kind));
    }
    res
}

pub fn symbols(uri: &Url, doc: &Document) -> Vec<SymbolInformation> {
    symbol_nodes(doc)
        .into_iter()
        .map(|(node, kind)| SymbolInformation {
            name: doc.node_content(node),
            kind,
            tags: None,
            deprecated: None,
            location: Location { uri: uri.to_owned(), range: doc.lsp_range(node.range()) },
            container_name: if kind == SymbolKind::FUNCTION {
                None
            } else {
                target(node)
                    .and_then(|t| t.child_by_field_name("name"))
                    .map(|n| doc.node_content(n))
            },
        })
        .collect()
}

/// Returns the symbols of the document, with the symbols of each target in that target.
pub fn nested_symbols(doc: &Document) -> Vec<DocumentSymbol> {
    let mut res: Vec<DocumentSymbol> = Vec::new();
    // the index in res of each target
    let mut targets: HashMap<usize, usize> = HashMap::new();
    for (node, kind) in symbol_nodes(doc) {
        // the symbol covers its whole target or command
        let parent = node.parent().unwrap_or(node);
        let symbol = DocumentSymbol {
            name: doc.node_content(node),
            detail: None,
            kind,
            tags: None,
            deprecated: None,
            range: doc.lsp_range(parent.range()),
            selection_range: doc.lsp_range(node.range()),
            children: None,
        };
        // a target comes before its symbols in the document order
        match target(node).and_then(|t| targets.get(&t.id())) {
            Some(&i) => res[i].children.get_or_insert_with(Vec::new).push(symbol),
            None => {
                if kind == SymbolKind::FUNCTION {
                    targets.insert(parent.id(), res.len());
                }
                res.push(symbol);
            }
        }
    }
    res
}

fn symbol_query() -> &'static Query {
    static QUERY: OnceLock<Query> = OnceLock::new();
    QUERY.get_or_init(|| {
        Query::new(
            &crate::parser::language(),
            r"(target name: (identifier) @symbol)
              (arg_command name: (variable) @symbol)
              (env_command key: (variable) @symbol)
              (set_command name: (variable) @symbol)",
        )
        .unwrap()
    })
}

/// Returns the target that contains the node, if any.
fn target(node: Node) -> Option<Node> {
    let parent = node.parent()?;
    if parent.grammar_name() == "target" {
        Some(parent)
    } else {
        target(parent)
    }
}
