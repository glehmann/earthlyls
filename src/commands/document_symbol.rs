#![allow(deprecated)]
use std::collections::HashMap;
use std::sync::atomic::Ordering;

use tower_lsp::{jsonrpc::Result, lsp_types::*};
use tree_sitter::Node;

use crate::{backend::Backend, document::Document, util::descendants};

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
    descendants(doc.tree.root_node())
        .filter_map(|node| {
            let (field, kind) = match node.kind() {
                "target" => ("name", SymbolKind::FUNCTION),
                "arg_command" | "set_command" => ("name", SymbolKind::VARIABLE),
                "env_command" => ("key", SymbolKind::KEY),
                _ => return None,
            };
            Some((node.child_by_field_name(field)?, kind))
        })
        .collect()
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

/// Returns the target that contains the node, if any.
fn target(node: Node) -> Option<Node> {
    let parent = node.parent()?;
    if parent.grammar_name() == "target" { Some(parent) } else { target(parent) }
}
