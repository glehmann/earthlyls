mod common;

use tower_lsp::lsp_types::*;

use crate::common::*;

#[tokio::test]
async fn should_provide_workspace_symbols() {
    let mut ctx = TestContext::new("simple");
    ctx.initialize().await;
    let res = ctx
        .request::<request::WorkspaceSymbolRequest>(WorkspaceSymbolParams {
            partial_result_params: PartialResultParams { partial_result_token: None },
            query: "".to_string(),
            work_done_progress_params: WorkDoneProgressParams { work_done_token: None },
        })
        .await
        .unwrap();
    let WorkspaceSymbolResponse::Flat(symbols) = res else {
        panic!("not a flat response!");
    };
    assert_eq!(symbols.len(), 8);
    // panic!("Don’t panic!");
}

#[tokio::test]
async fn should_provide_workspace_symbols_with_query() {
    let mut ctx = TestContext::new("simple");
    ctx.initialize().await;
    let res = ctx
        .request::<request::WorkspaceSymbolRequest>(WorkspaceSymbolParams {
            partial_result_params: PartialResultParams { partial_result_token: None },
            query: "docker".to_string(),
            work_done_progress_params: WorkDoneProgressParams { work_done_token: None },
        })
        .await
        .unwrap();
    let WorkspaceSymbolResponse::Flat(symbols) = res else {
        panic!("not a flat response!");
    };
    assert_eq!(symbols.len(), 3);
    // panic!("Don’t panic!");
}

#[tokio::test]
async fn should_follow_the_workspace_folders() {
    let mut ctx = TestContext::new("simple");
    ctx.initialize().await;
    let params = WorkspaceSymbolParams {
        partial_result_params: PartialResultParams { partial_result_token: None },
        query: "other".to_string(),
        work_done_progress_params: WorkDoneProgressParams { work_done_token: None },
    };
    let other = temp_dir::TempDir::new().unwrap();
    std::fs::write(other.path().join("Earthfile"), "VERSION 0.8\n\nother:\n  FROM alpine\n")
        .unwrap();
    let folder =
        WorkspaceFolder { name: "other".into(), uri: Url::from_file_path(other.path()).unwrap() };

    ctx.notify::<notification::DidChangeWorkspaceFolders>(DidChangeWorkspaceFoldersParams {
        event: WorkspaceFoldersChangeEvent { added: vec![folder.clone()], removed: Vec::new() },
    })
    .await;
    let Some(WorkspaceSymbolResponse::Flat(symbols)) =
        ctx.request::<request::WorkspaceSymbolRequest>(params.clone()).await
    else {
        panic!("not a flat response!");
    };
    assert_eq!(symbols.len(), 1);

    ctx.notify::<notification::DidChangeWorkspaceFolders>(DidChangeWorkspaceFoldersParams {
        event: WorkspaceFoldersChangeEvent { added: Vec::new(), removed: vec![folder] },
    })
    .await;
    let Some(WorkspaceSymbolResponse::Flat(symbols)) =
        ctx.request::<request::WorkspaceSymbolRequest>(params).await
    else {
        panic!("not a flat response!");
    };
    assert!(symbols.is_empty());
}
