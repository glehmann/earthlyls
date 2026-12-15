use clean_path::Clean;
use rayon::prelude::*;
use tower_lsp::{jsonrpc::Result, lsp_types::*};
use tree_sitter::Node;

use crate::{
    backend::Backend,
    util::{descendants, is_earthfile_ref_match, request_failed},
};

pub fn references(backend: &Backend, params: ReferenceParams) -> Result<Option<Vec<Location>>> {
    let Some((target_uri, target_name)) = get_target(backend, &params)? else {
        return Ok(None);
    };
    let include_declaration = params.context.include_declaration;

    // now search in all the known documents to find some references to that target in that earthfile
    let res = backend
        .docs
        .par_iter()
        .flat_map_iter(|item| {
            let (other_uri, other_doc) = item.pair();
            descendants(other_doc.tree.root_node())
                .filter_map(|node| reference(node, include_declaration))
                // compare the name first, because it is much cheaper than matching the earthfile
                .filter(|(name, _, _)| {
                    other_doc.rope.byte_slice(name.byte_range()) == target_name.as_str()
                })
                .filter(|(_, earthfile, _)| {
                    let earthfile_ref =
                        earthfile.map_or("./".to_owned(), |node| other_doc.node_content(node));
                    is_earthfile_ref_match(other_uri, &earthfile_ref, &target_uri)
                })
                .map(|(_, _, range)| Location {
                    uri: other_uri.to_owned(),
                    range: other_doc.lsp_range(range),
                })
                .collect::<Vec<_>>()
        })
        .collect();
    Ok(Some(res))
}

/// Returns the name node, the earthfile node and the range of a reference to a target or a
/// function. It also returns them for a target declaration when include_declaration is true.
fn reference(
    node: Node,
    include_declaration: bool,
) -> Option<(Node, Option<Node>, tree_sitter::Range)> {
    match node.kind() {
        "target_ref" | "function_ref" => Some((
            node.child_by_field_name("name")?,
            node.child_by_field_name("earthfile"),
            node.range(),
        )),
        "target" if include_declaration => {
            let name = node.child_by_field_name("name")?;
            Some((name, None, name.range()))
        }
        _ => None,
    }
}

fn get_target(backend: &Backend, params: &ReferenceParams) -> Result<Option<(Url, String)>> {
    let pos = &params.text_document_position.position;
    let uri = &params.text_document_position.text_document.uri;
    let doc = &backend.doc(uri)?;
    let pos = doc.point(*pos);

    // find the reference at the given position
    let Some((name, earthfile, _)) = descendants(doc.tree.root_node())
        .filter_map(|node| reference(node, true))
        .find(|(_, _, range)| range.start_point <= pos && pos < range.end_point)
    else {
        return Ok(None);
    };
    let target_name = doc.node_content(name);

    // extract the earthfile uri
    let target_uri = if let Some(earthfile) = earthfile {
        let earthfile = doc.node_content(earthfile);
        let path =
            uri.to_file_path().map_err(|_| request_failed("can't compute the earthfile path"))?;
        let path = path
            .parent()
            .ok_or_else(|| request_failed("can't compute the current Earthfile parent"))?;
        let path = path.join(earthfile).join("Earthfile").clean();
        Url::from_file_path(path)
            .map_err(|_| request_failed("can't convert the earthfile path to an url"))?
    } else {
        uri.to_owned()
    };
    Ok(Some((target_uri, target_name)))
}
