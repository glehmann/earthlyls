mod common;

use tower_lsp::lsp_types::*;

use crate::common::*;

#[tokio::test]
async fn should_provide_document_symbols() {
    let mut ctx = TestContext::new("simple");
    ctx.initialize().await;
    let res = ctx
        .request::<request::DocumentSymbolRequest>(DocumentSymbolParams {
            partial_result_params: PartialResultParams { partial_result_token: None },
            text_document: TextDocumentIdentifier { uri: ctx.doc_uri("Earthfile") },
            work_done_progress_params: WorkDoneProgressParams { work_done_token: None },
        })
        .await
        .unwrap();
    let DocumentSymbolResponse::Flat(symbols) = res else {
        panic!("not a flat response!");
    };
    assert_eq!(symbols.len(), 6);
    let s = &symbols[0];
    assert_eq!(s.name, "rust");
    assert_eq!(s.kind, SymbolKind::FUNCTION);
    assert_eq!(s.location.uri, ctx.doc_uri("Earthfile"));
    assert_eq!(
        s.location.range,
        Range {
            start: Position { line: 2, character: 0 },
            end: Position { line: 2, character: 4 }
        }
    );
    assert_eq!(s.container_name, None);
    let s = &symbols[3];
    assert_eq!(s.name, "foo");
    assert_eq!(s.kind, SymbolKind::VARIABLE);
    assert_eq!(s.location.uri, ctx.doc_uri("Earthfile"));
    assert_eq!(
        s.location.range,
        Range {
            start: Position { line: 11, character: 6 },
            end: Position { line: 11, character: 9 }
        }
    );
    assert_eq!(s.container_name, Some("docker".to_string()));
    let s = &symbols[4];
    assert_eq!(s.name, "HOP");
    assert_eq!(s.kind, SymbolKind::KEY);
    assert_eq!(s.location.uri, ctx.doc_uri("Earthfile"));
    assert_eq!(
        s.location.range,
        Range {
            start: Position { line: 12, character: 6 },
            end: Position { line: 12, character: 9 }
        }
    );
    assert_eq!(s.container_name, Some("docker".to_string()));
    let s = &symbols[5];
    assert_eq!(s.name, "v");
    assert_eq!(s.kind, SymbolKind::VARIABLE);
    assert_eq!(s.location.uri, ctx.doc_uri("Earthfile"));
    assert_eq!(
        s.location.range,
        Range {
            start: Position { line: 13, character: 6 },
            end: Position { line: 13, character: 7 }
        }
    );
    assert_eq!(s.container_name, Some("docker".to_string()));
    // panic!("Don’t panic!");
}

#[tokio::test]
async fn should_nest_document_symbols() {
    let mut ctx = TestContext::new("simple");
    ctx.initialize_with(|params| {
        params.capabilities.text_document = Some(TextDocumentClientCapabilities {
            document_symbol: Some(DocumentSymbolClientCapabilities {
                hierarchical_document_symbol_support: Some(true),
                ..Default::default()
            }),
            ..Default::default()
        });
    })
    .await;
    let res = ctx
        .request::<request::DocumentSymbolRequest>(DocumentSymbolParams {
            partial_result_params: PartialResultParams { partial_result_token: None },
            text_document: TextDocumentIdentifier { uri: ctx.doc_uri("Earthfile") },
            work_done_progress_params: WorkDoneProgressParams { work_done_token: None },
        })
        .await
        .unwrap();
    let DocumentSymbolResponse::Nested(symbols) = res else {
        panic!("not a nested response!");
    };
    let names: Vec<_> = symbols.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["rust", "build", "docker"]);
    let docker = &symbols[2];
    assert_eq!(docker.kind, SymbolKind::FUNCTION);
    assert_eq!(docker.range.start, Position { line: 9, character: 0 });
    assert_eq!(docker.selection_range.end, Position { line: 9, character: 6 });
    let children = docker.children.as_ref().unwrap();
    let names: Vec<_> = children.iter().map(|s| (s.name.as_str(), s.kind)).collect();
    assert_eq!(
        names,
        [("foo", SymbolKind::VARIABLE), ("HOP", SymbolKind::KEY), ("v", SymbolKind::VARIABLE)]
    );
    // the command includes its line break
    assert_eq!(
        children[0].range,
        Range {
            start: Position { line: 11, character: 2 },
            end: Position { line: 12, character: 0 }
        }
    );
}
