mod common;

use tower_lsp::lsp_types::*;

use crate::common::*;

#[tokio::test]
async fn should_publish_syntax_diagnostics() {
    let mut ctx = TestContext::new("syntax");
    ctx.initialize().await;
    let dp = ctx.recv::<PublishDiagnosticsParams>().await;
    assert_eq!(dp.uri, ctx.doc_uri("Earthfile"));
    let ds = dp.diagnostics;
    assert_eq!(ds.len(), 5);

    let d = &ds[0];
    assert_eq!(d.range.start.line, 6);
    assert_eq!(d.range.start.character, 8);
    assert_eq!(d.range.end.line, 6);
    assert_eq!(d.range.end.character, 27);
    assert!(d.message.contains("deprecated"));

    let d = &ds[1];
    assert_eq!(d.range.start.line, 3);
    assert_eq!(d.range.start.character, 6);
    assert_eq!(d.range.end.line, 3);
    assert_eq!(d.range.end.character, 21);
    assert_eq!(d.message, "unknown option");

    let d = &ds[2];
    assert_eq!(d.range.start.line, 4);
    assert_eq!(d.range.start.character, 2);
    assert_eq!(d.range.end.line, 4);
    assert_eq!(d.range.end.character, 6);
    assert_eq!(d.message, "syntax error");

    let d = &ds[3];
    assert_eq!(d.range.start.line, 5);
    assert_eq!(d.range.start.character, 11);
    assert_eq!(d.range.end.line, 5);
    assert_eq!(d.range.end.character, 17);
    assert_eq!(d.message, "shell syntax error");

    let d = &ds[4];
    assert_eq!(d.range.start.line, 0);
    assert_eq!(d.range.start.character, 0);
    assert_eq!(d.range.end.line, 0);
    assert_eq!(d.range.end.character, 0);
    assert_eq!(d.message, "no version specified");

    // panic!("Don’t panic!");
}

#[tokio::test]
async fn should_count_characters_in_utf16() {
    let mut ctx = TestContext::new("simple");
    ctx.initialize().await;
    let uri = ctx.doc_uri("new/Earthfile");
    ctx.notify::<notification::DidOpenTextDocument>(DidOpenTextDocumentParams {
        text_document: TextDocumentItem {
            uri: uri.clone(),
            language_id: "earthfile".into(),
            version: 1,
            // "é" is two bytes, but one UTF-16 code unit
            text: "VERSION 0.8\nfoo:\n    RUN echo é && fals( \n".into(),
        },
    })
    .await;
    let dp = ctx.recv::<PublishDiagnosticsParams>().await;
    assert_eq!(dp.uri, uri);
    assert_eq!(dp.diagnostics.len(), 1);
    assert_eq!(dp.diagnostics[0].range.start, Position { line: 2, character: 22 });

    // insert a crab, two UTF-16 code units, in the middle of the line
    ctx.notify::<notification::DidChangeTextDocument>(DidChangeTextDocumentParams {
        text_document: VersionedTextDocumentIdentifier { uri: uri.clone(), version: 2 },
        content_changes: vec![TextDocumentContentChangeEvent {
            range: Some(Range {
                start: Position { line: 2, character: 14 },
                end: Position { line: 2, character: 14 },
            }),
            range_length: None,
            text: "🦀".into(),
        }],
    })
    .await;
    let dp = ctx.recv::<PublishDiagnosticsParams>().await;
    assert_eq!(dp.diagnostics.len(), 1);
    assert_eq!(dp.diagnostics[0].range.start, Position { line: 2, character: 24 });
}
