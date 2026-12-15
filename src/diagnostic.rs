use rayon::prelude::*;
use tower_lsp::lsp_types::*;

use crate::{backend::Backend, document::Document, util::descendants};

pub mod deprecated_build_arg;
pub mod missing_version;
pub mod syntax_error;
pub mod unknown_option;

pub const SOURCE: &str = "earthlyls";

pub fn doc_diagnostics(doc: &Document) -> Vec<Diagnostic> {
    // walk the tree only once for all the diagnostics that look at every node
    let mut ds: Vec<_> = descendants(doc.tree.root_node())
        .filter_map(|node| match node.kind() {
            "build_arg_deprecated" => Some(deprecated_build_arg::deprecated_build_arg(doc, node)),
            "unknown_option" => Some(unknown_option::unknown_option(doc, node)),
            _ => None,
        })
        .collect();
    ds.extend(syntax_error::syntax_error(doc));
    ds.extend(missing_version::missing_version(doc));
    ds
}

/// Publishes the diagnostics of the given documents that changed since the last time.
pub async fn publish_diagnostics(backend: &Backend, uris: Vec<Url>) {
    // decouple the collection of diagnostics to publish and the actual publishing in order to not hold a reference to
    // a dashmap element during an await call — it may lead to a dead lock
    // it may be interesting to look at alternatives like scc, memo_map, c-map, async-map, …
    // see: https://github.com/xacrimon/dashmap/issues/150
    let res = uris
        .into_par_iter()
        .filter_map(|uri| {
            let mut doc = backend.docs.get_mut(&uri)?;
            let ds = doc_diagnostics(&doc);
            if ds == doc.diagnostics {
                return None;
            }
            doc.diagnostics.clone_from(&ds);
            Some((uri, ds))
        })
        .collect::<Vec<_>>();

    for (uri, ds) in res {
        backend.client.publish_diagnostics(uri, ds, None).await;
    }
}
