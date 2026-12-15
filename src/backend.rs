use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use dashmap::{mapref::one::Ref, DashMap};
use rayon::prelude::*;
use tower_lsp::lsp_types::request::{GotoDeclarationParams, GotoDeclarationResponse};
use tower_lsp::{jsonrpc::Result, lsp_types::*, Client, LanguageServer};

use crate::document::Document;
use crate::error::{self, GlobResultExt, IOResultExt};
use crate::util::{is_earthfile_ref_match, request_failed};

pub struct Backend {
    pub client: Client,
    pub version: String,
    pub verbose: bool,
    pub docs: DashMap<Url, Document>,
    pub workspaces: DashMap<String, PathBuf>,
    /// Whether the client can watch the files for the server.
    pub can_watch_files: AtomicBool,
    /// Whether the client can show the symbols of a document as a tree.
    pub hierarchical_symbols: AtomicBool,
}

impl Backend {
    pub fn new(client: Client, version: String, verbose: bool) -> Self {
        Backend {
            client,
            version,
            verbose,
            docs: Default::default(),
            workspaces: Default::default(),
            can_watch_files: Default::default(),
            hierarchical_symbols: Default::default(),
        }
    }

    /// Loads the documents of the given workspaces, and publishes their diagnostics.
    pub async fn load_workspaces_docs(&self, workspaces: Vec<(String, PathBuf)>) {
        let mut uris = Vec::new();
        for (name, dir) in workspaces {
            match self.load_workspace_docs(&dir) {
                Ok(mut loaded) => uris.append(&mut loaded),
                Err(e) => self.error(format!("can't load {name} workspace documents: {e}")).await,
            }
        }
        self.publish_diagnostics(uris).await;
    }

    /// Loads the Earthfiles found in dir, except the ones opened in the editor, and returns their
    /// URIs.
    pub fn load_workspace_docs(&self, dir: &Path) -> error::Result<Vec<Url>> {
        let glob_expr = dir.join("**").join("Earthfile").to_string_lossy().to_string();
        let paths: Vec<_> = glob::glob(&glob_expr).glob_ctx(&glob_expr)?.collect();
        let uris = paths
            .into_par_iter()
            .map(|path| {
                let path = path?;
                let uri = Url::from_file_path(&path)
                    .map_err(|_| error::EarthlylsError::PathToUrl { path: path.to_owned() })?;
                if self.docs.get(&uri).is_some_and(|doc| doc.is_open) {
                    return Ok(None);
                }
                let doc = Document::new(&std::fs::read_to_string(&path).path_ctx(path)?);
                self.docs.insert(uri.clone(), doc);
                Ok(Some(uri))
            })
            .collect::<error::Result<Vec<_>>>()?;
        Ok(uris.into_iter().flatten().collect())
    }

    pub fn doc(&self, uri: &Url) -> Result<Ref<'_, Url, Document>> {
        self.docs.get(uri).ok_or_else(|| request_failed(&format!("unknown document: {uri}")))
    }

    pub fn match_earthfile_ref(&self, origin: &Url, earthfile_ref: &str) -> Vec<Url> {
        self.docs
            .iter()
            .map(|i| i.key().clone())
            .filter(|uri| is_earthfile_ref_match(origin, earthfile_ref, uri))
            .collect()
    }

    pub async fn publish_diagnostics(&self, uris: Vec<Url>) {
        if let Err(e) = crate::diagnostic::publish_diagnostics(self, uris).await {
            self.error(format!("can't publish diagnostics: {e}")).await;
        }
    }

    /// Asks the client to notify the server of the changes of the Earthfiles, including the ones
    /// made outside of the editor.
    async fn watch_files(&self) {
        let options = DidChangeWatchedFilesRegistrationOptions {
            watchers: vec![FileSystemWatcher {
                glob_pattern: GlobPattern::String("**/Earthfile".into()),
                kind: None,
            }],
        };
        let registration = Registration {
            id: "earthfiles".into(),
            method: "workspace/didChangeWatchedFiles".into(),
            register_options: serde_json::to_value(options).ok(),
        };
        if let Err(e) = self.client.register_capability(vec![registration]).await {
            self.error(format!("can't watch the Earthfiles: {e}")).await;
        }
    }

    pub async fn remove_doc(&self, uri: &Url) {
        if let Some((uri, doc)) = self.docs.remove(uri) {
            // clear the diagnostics the client still displays for that document
            if !doc.diagnostics.is_empty() {
                self.client.publish_diagnostics(uri, Vec::new(), None).await;
            }
        }
    }

    pub async fn error(&self, message: impl AsRef<str>) {
        self.client.log_message(MessageType::ERROR, message.as_ref()).await
    }

    pub async fn warn(&self, message: impl AsRef<str>) {
        self.client.log_message(MessageType::WARNING, message.as_ref()).await
    }

    /// Logs a message only in verbose mode.
    pub async fn debug(&self, message: impl AsRef<str>) {
        if self.verbose {
            self.client.log_message(MessageType::LOG, message.as_ref()).await
        }
    }

    pub async fn info(&self, message: impl AsRef<str>) {
        self.client.log_message(MessageType::INFO, message.as_ref()).await
    }
}

#[tower_lsp::async_trait]
impl LanguageServer for Backend {
    async fn initialize(&self, params: InitializeParams) -> Result<InitializeResult> {
        let now = Instant::now();
        let hierarchical_symbols = params
            .capabilities
            .text_document
            .as_ref()
            .and_then(|t| t.document_symbol.as_ref())
            .and_then(|s| s.hierarchical_document_symbol_support);
        self.hierarchical_symbols.store(hierarchical_symbols == Some(true), Ordering::Relaxed);
        let can_watch_files = params
            .capabilities
            .workspace
            .and_then(|w| w.did_change_watched_files)
            .and_then(|w| w.dynamic_registration);
        self.can_watch_files.store(can_watch_files == Some(true), Ordering::Relaxed);
        // store the workspaces locations
        if let Some(workspaces) = params.workspace_folders {
            for workspace in workspaces {
                if workspace.uri.scheme() != "file" {
                    self.error("unsupported workspace scheme").await;
                    continue;
                }
                if let Ok(path) = workspace.uri.to_file_path() {
                    self.workspaces.insert(workspace.name, path);
                } else {
                    self.error("can't convert the workspace URI to file path").await;
                }
            }
        } else if let Some(root) = params.root_uri {
            self.workspaces.insert(
                "default".into(),
                root.to_file_path()
                    .map_err(|_| request_failed("can't compute the earthfile path"))?,
            );
        } else {
            self.error("no workspace configuration").await;
        }
        self.debug(format!("initialize() run in {:.2?}", now.elapsed())).await;
        Ok(InitializeResult {
            capabilities: ServerCapabilities {
                completion_provider: Some(CompletionOptions {
                    resolve_provider: Some(false),
                    trigger_characters: Some(
                        crate::commands::completion::TRIGGER_CHARACTERS
                            .iter()
                            .map(ToString::to_string)
                            .collect(),
                    ),
                    all_commit_characters: None,
                    work_done_progress_options: Default::default(),
                    completion_item: None,
                }),

                definition_provider: Some(OneOf::Left(true)),
                declaration_provider: Some(DeclarationCapability::Simple(true)),
                document_symbol_provider: Some(OneOf::Left(true)),
                hover_provider: Some(HoverProviderCapability::Simple(true)),
                references_provider: Some(OneOf::Left(true)),
                semantic_tokens_provider: Some(
                    SemanticTokensServerCapabilities::SemanticTokensOptions(
                        SemanticTokensOptions {
                            legend: SemanticTokensLegend {
                                token_types: crate::commands::semantic_tokens::TOKEN_TYPES.to_vec(),
                                token_modifiers: crate::commands::semantic_tokens::TOKEN_MODIFIERS
                                    .to_vec(),
                            },
                            full: Some(SemanticTokensFullOptions::Bool(true)),
                            range: Some(true),
                            ..Default::default()
                        },
                    ),
                ),
                text_document_sync: Some(TextDocumentSyncCapability::Options(
                    TextDocumentSyncOptions {
                        change: Some(TextDocumentSyncKind::INCREMENTAL),
                        ..Default::default()
                    },
                )),
                workspace: Some(WorkspaceServerCapabilities {
                    workspace_folders: Some(WorkspaceFoldersServerCapabilities {
                        supported: Some(true),
                        change_notifications: Some(OneOf::Left(true)),
                    }),
                    file_operations: None,
                }),
                workspace_symbol_provider: Some(OneOf::Left(true)),
                ..ServerCapabilities::default()
            },
            server_info: Some(ServerInfo {
                name: String::from("earthlyls"),
                version: Some(self.version.clone()),
            }),
        })
    }

    async fn initialized(&self, _: InitializedParams) {
        let now = Instant::now();
        let workspaces =
            self.workspaces.iter().map(|i| (i.key().clone(), i.value().clone())).collect();
        self.load_workspaces_docs(workspaces).await;
        if self.can_watch_files.load(Ordering::Relaxed) {
            self.watch_files().await;
        }
        self.debug(format!("initialized() run in {:.2?}", now.elapsed())).await;
    }

    async fn shutdown(&self) -> Result<()> {
        self.info("earthlyls is shutting down!").await;
        Ok(())
    }

    async fn did_open(&self, params: DidOpenTextDocumentParams) {
        let now = Instant::now();
        let uri = params.text_document.uri;
        self.docs.insert(uri.clone(), Document::open(&params.text_document.text));
        self.publish_diagnostics(vec![uri]).await;
        self.debug(format!("did_open() run in {:.2?}", now.elapsed())).await;
    }

    async fn did_change(&self, params: DidChangeTextDocumentParams) {
        let now = Instant::now();
        let uri = params.text_document.uri;
        for change in params.content_changes {
            let mut updated = false;
            if let Some(range) = change.range {
                if let Some(mut doc) = self.docs.get_mut(&uri) {
                    doc.update(range, &change.text);
                    updated = true;
                }
            }
            if updated {
                self.debug(format!("updated document {uri}")).await;
            } else {
                self.docs.insert(uri.to_owned(), Document::open(&change.text));
                self.debug(format!("created document {uri}")).await;
            }
        }
        self.publish_diagnostics(vec![uri]).await;
        self.debug(format!("did_change() run in {:.2?}", now.elapsed())).await;
    }

    async fn did_close(&self, params: DidCloseTextDocumentParams) {
        // the editor may close a document without saving it: the file on the disk is then the
        // right content. A document that is not a file, or no longer exists, goes away.
        let uri = params.text_document.uri;
        match uri.to_file_path().ok().and_then(|path| std::fs::read_to_string(path).ok()) {
            Some(text) => {
                if let Some(mut doc) = self.docs.get_mut(&uri) {
                    doc.full_update(&text);
                    doc.is_open = false;
                }
                self.publish_diagnostics(vec![uri]).await;
            }
            None => self.remove_doc(&uri).await,
        }
    }

    async fn did_change_workspace_folders(&self, params: DidChangeWorkspaceFoldersParams) {
        let now = Instant::now();
        for folder in params.event.removed {
            let Some((_, dir)) = self.workspaces.remove(&folder.name) else {
                continue;
            };
            // forget the documents of that folder, except the opened ones and the ones in another
            // workspace folder
            let uris: Vec<_> = self
                .docs
                .iter()
                .filter(|item| {
                    !item.is_open
                        && item.key().to_file_path().is_ok_and(|path| {
                            path.starts_with(&dir)
                                && !self.workspaces.iter().any(|w| path.starts_with(w.value()))
                        })
                })
                .map(|item| item.key().clone())
                .collect();
            for uri in uris {
                self.remove_doc(&uri).await;
            }
        }
        let mut workspaces = Vec::new();
        for folder in params.event.added {
            match folder.uri.to_file_path() {
                Ok(dir) => {
                    self.workspaces.insert(folder.name.clone(), dir.clone());
                    workspaces.push((folder.name, dir));
                }
                Err(_) => self.error(format!("can't convert {} to file path", folder.uri)).await,
            }
        }
        self.load_workspaces_docs(workspaces).await;
        self.debug(format!("did_change_workspace_folders() run in {:.2?}", now.elapsed())).await;
    }

    async fn did_change_watched_files(&self, params: DidChangeWatchedFilesParams) {
        let now = Instant::now();
        let mut uris = Vec::new();
        for event in params.changes {
            match event.typ {
                FileChangeType::CREATED => {
                    let Ok(path) = event.uri.to_file_path() else {
                        self.error(format!("can't convert {} to file path", event.uri)).await;
                        continue;
                    };
                    let content = match std::fs::read_to_string(&path) {
                        Ok(content) => content,
                        Err(e) => {
                            self.error(format!("can't read document {}: {:?}", event.uri, e)).await;
                            continue;
                        }
                    };
                    self.docs.insert(event.uri.to_owned(), Document::new(&content));
                    self.debug(format!("loaded document {}", event.uri)).await;
                    uris.push(event.uri);
                }
                FileChangeType::CHANGED => {
                    let Ok(path) = event.uri.to_file_path() else {
                        self.error(format!("can't convert {} to file path", event.uri)).await;
                        continue;
                    };
                    let content = match std::fs::read_to_string(&path) {
                        Ok(content) => content,
                        Err(e) => {
                            self.error(format!("can't read document {}: {:?}", event.uri, e)).await;
                            continue;
                        }
                    };
                    if let Some(mut doc) = self.docs.get_mut(&event.uri) {
                        doc.full_update(&content);
                    } else {
                        self.docs.insert(event.uri.to_owned(), Document::new(&content));
                    }
                    self.debug(format!("(re)loaded document {}", event.uri)).await;
                    uris.push(event.uri);
                }
                FileChangeType::DELETED => {
                    self.remove_doc(&event.uri).await;
                    self.debug(format!("removed document {}", event.uri)).await;
                }
                _ => self.warn(format!("unsupported file change type: {:?}", event.typ)).await,
            }
        }
        self.publish_diagnostics(uris).await;
        self.debug(format!("did_change_watched_files() run in {:.2?}", now.elapsed())).await;
    }

    async fn hover(&self, params: HoverParams) -> Result<Option<Hover>> {
        let now = Instant::now();
        let res = crate::commands::hover::hover(self, params);
        self.debug(format!("hover() run in {:.2?}", now.elapsed())).await;
        res
    }

    async fn goto_definition(
        &self,
        params: GotoDefinitionParams,
    ) -> Result<Option<GotoDefinitionResponse>> {
        let now = Instant::now();
        let res = crate::commands::goto_definition::goto_definition(self, params);
        self.debug(format!("goto_definition() run in {:.2?}", now.elapsed())).await;
        res
    }

    async fn goto_declaration(
        &self,
        params: GotoDeclarationParams,
    ) -> Result<Option<GotoDeclarationResponse>> {
        let now = Instant::now();
        // declaration params and reponse are type aliases on the corresponding definition types, so we can just use
        // them as is with our goto_definition implementation
        let res = crate::commands::goto_definition::goto_definition(self, params);
        self.debug(format!("goto_declaration() run in {:.2?}", now.elapsed())).await;
        res
    }

    async fn references(&self, params: ReferenceParams) -> Result<Option<Vec<Location>>> {
        let now = Instant::now();
        let res = crate::commands::references::references(self, params);
        self.debug(format!("references() run in {:.2?}", now.elapsed())).await;
        res
    }

    async fn document_symbol(
        &self,
        params: DocumentSymbolParams,
    ) -> Result<Option<DocumentSymbolResponse>> {
        let now = Instant::now();
        let res = crate::commands::document_symbol::document_symbol(self, params);
        self.debug(format!("document_symbol() run in {:.2?}", now.elapsed())).await;
        res
    }

    async fn symbol(
        &self,
        params: WorkspaceSymbolParams,
    ) -> Result<Option<Vec<SymbolInformation>>> {
        let now = Instant::now();
        let res = crate::commands::symbol::symbol(self, params);
        self.debug(format!("symbol() run in {:.2?}", now.elapsed())).await;
        res
    }

    async fn semantic_tokens_range(
        &self,
        params: SemanticTokensRangeParams,
    ) -> Result<Option<SemanticTokensRangeResult>> {
        let now = Instant::now();
        let res = crate::commands::semantic_tokens::semantic_tokens(self, params);
        self.debug(format!("semantic_tokens() run in {:.2?}", now.elapsed())).await;
        res
    }

    async fn semantic_tokens_full(
        &self,
        params: SemanticTokensParams,
    ) -> Result<Option<SemanticTokensResult>> {
        let now = Instant::now();
        let res = crate::commands::semantic_tokens_full::semantic_tokens_full(self, params);
        self.debug(format!("semantic_tokens_full() run in {:.2?}", now.elapsed())).await;
        res
    }

    async fn completion(&self, params: CompletionParams) -> Result<Option<CompletionResponse>> {
        let now = Instant::now();
        let res = crate::commands::completion::completion(self, params);
        self.debug(format!("completion() run in {:.2?}", now.elapsed())).await;
        res
    }
}
