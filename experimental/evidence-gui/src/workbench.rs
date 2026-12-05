use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Result;
use evidence_client::{Error, Project, Relation};
use evidence_graph::GraphReport;
use gpui::{
    App, ClipboardItem, Context, Entity, FocusHandle, Focusable, KeyBinding, PathPromptOptions,
    Pixels, Render, ScrollHandle, Window, actions, div, point, prelude::*, px, rgb,
};
use serde_json::Value;

use crate::input::TextInput;
use crate::model::{self, Detail, Excerpt, Operation, Tab, Workspace};
use crate::theme::*;

actions!(
    workbench,
    [
        OpenProject,
        FindEvidence,
        Reload,
        CloseProject,
        NextControl,
        PreviousControl,
        Dismiss,
        Submit,
        Back,
        Quit
    ]
);

pub(crate) fn bind_keys(cx: &mut App) {
    let key = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    cx.bind_keys([
        KeyBinding::new(&format!("{key}-o"), OpenProject, None),
        KeyBinding::new(&format!("{key}-k"), FindEvidence, None),
        KeyBinding::new(&format!("{key}-r"), Reload, None),
        KeyBinding::new(&format!("{key}-["), Back, None),
        KeyBinding::new("escape", Dismiss, Some("Workbench")),
        KeyBinding::new("enter", Submit, Some("TextInput")),
        KeyBinding::new("tab", NextControl, Some("Workbench")),
        KeyBinding::new("shift-tab", PreviousControl, Some("Workbench")),
    ]);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Page {
    Graph,
    Library,
    Review,
    Branches,
    Query,
    Activity,
    Settings,
}

impl Page {
    pub const MAIN: [Self; 4] = [Self::Graph, Self::Library, Self::Review, Self::Branches];
    pub const TOOLS: [Self; 3] = [Self::Query, Self::Activity, Self::Settings];

    pub fn title(self) -> &'static str {
        match self {
            Self::Graph => "Evidence graph",
            Self::Library => "All evidence",
            Self::Review => "Review queue",
            Self::Branches => "Branches & peers",
            Self::Query => "Graph query",
            Self::Activity => "Activity",
            Self::Settings => "Project settings",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Graph => "graph",
            Self::Library => "file",
            Self::Review => "review",
            Self::Branches => "branch",
            Self::Query => "query",
            Self::Activity => "activity",
            Self::Settings => "settings",
        }
    }

    pub fn has_inspector(self) -> bool {
        matches!(self, Self::Graph | Self::Library | Self::Review)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum LibraryFilter {
    #[default]
    All,
    Review,
    Produced,
    Authored,
}

pub(crate) struct Activity {
    pub title: String,
    pub summary: String,
    pub data: Value,
    pub attention: bool,
}

pub(crate) struct PanelText {
    pub title: String,
    pub subtitle: String,
    pub text: String,
    pub error: bool,
    pub actions: Vec<(&'static str, Operation)>,
}

pub(crate) type SubmitForm = dyn Fn(&[String], &[bool], bool) -> Result<Operation>;

pub(crate) struct Field {
    pub title: &'static str,
    pub input: Entity<TextInput>,
}

pub(crate) struct Form {
    pub title: String,
    pub subtitle: String,
    pub fields: Vec<Field>,
    pub checks: Vec<(&'static str, bool)>,
    pub submit: &'static str,
    pub preview: bool,
    pub create: Box<SubmitForm>,
    pub error: Option<String>,
    pub danger: bool,
}

pub(crate) enum Modal {
    Text(PanelText),
    Form(Form),
    Find,
    Compare {
        id: String,
        fields: Vec<Field>,
        error: Option<String>,
    },
}

pub(crate) struct Workbench {
    focus: FocusHandle,
    pub workspace: Option<Workspace>,
    project: Option<Arc<Project>>,
    review_epoch: u64,
    pub reviewing: bool,
    pub page: Page,
    pub selected: Option<String>,
    pub selection_history: Vec<String>,
    pub relation_filter: Option<Relation>,
    pub library_filter: LibraryFilter,
    pub library_page: usize,
    pub tab: Tab,
    pub inspect: bool,
    pub inspector_width: Pixels,
    pub split_drag: Option<Pixels>,
    pub splitter_focus: FocusHandle,
    pub popup: Option<crate::menus::Popup>,
    window_title: String,
    pub all_branches: bool,
    pub detail: Option<Result<Detail>>,
    pub detail_cache: BTreeMap<&'static str, Result<Detail>>,
    pub detail_epoch: u64,
    pub panel_epoch: u64,
    pub scroll: ScrollHandle,
    pub inspector_scroll: ScrollHandle,
    pub modal_scroll: ScrollHandle,
    pub loading: bool,
    pub busy: Option<String>,
    pub notice: Option<(String, bool)>,
    pub activity: Vec<Activity>,
    pub modal: Option<Modal>,
    pub search: Entity<TextInput>,
    pub finder: Entity<TextInput>,
    pub query_input: Entity<TextInput>,
    pub query_result: Option<Result<GraphReport>>,
    pub query_busy: bool,
    pub query_epoch: u64,
    pub recent: Vec<PathBuf>,
}

impl Workbench {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| TextInput::new("Search title, path, ID or tag", "", cx));
        cx.observe(&search, |view, _, cx| {
            view.library_page = 0;
            cx.notify();
        })
        .detach();
        let finder = cx.new(|cx| TextInput::new("Search title, path, ID or tag", "", cx));
        cx.observe(&finder, |_, _, cx| cx.notify()).detach();
        let query_input =
            cx.new(|cx| TextInput::new("MATCH (e:Evidence) RETURN e.id AS id LIMIT 20", "", cx));
        Self {
            focus: cx.focus_handle(),
            workspace: None,
            project: None,
            review_epoch: 0,
            reviewing: false,
            page: Page::Graph,
            selected: None,
            selection_history: Vec::new(),
            relation_filter: None,
            library_filter: LibraryFilter::All,
            library_page: 0,
            tab: Tab::Overview,
            inspect: true,
            inspector_width: px(384.),
            split_drag: None,
            splitter_focus: cx.focus_handle(),
            popup: None,
            window_title: String::new(),
            all_branches: false,
            detail: None,
            detail_cache: BTreeMap::new(),
            detail_epoch: 0,
            panel_epoch: 0,
            scroll: ScrollHandle::new(),
            inspector_scroll: ScrollHandle::new(),
            modal_scroll: ScrollHandle::new(),
            loading: false,
            busy: None,
            notice: None,
            activity: Vec::new(),
            modal: None,
            search,
            finder,
            query_input,
            query_result: None,
            query_busy: false,
            query_epoch: 0,
            recent: Vec::new(),
        }
    }

    pub fn focus(&self, window: &mut Window) {
        self.focus.focus(window);
    }

    pub fn editable(&self) -> bool {
        !self.loading
            && self.busy.is_none()
            && self.workspace.as_ref().is_some_and(|ws| ws.config_valid)
    }

    pub fn open(&mut self, directory: PathBuf, quiet: bool, cx: &mut Context<Self>) {
        if self.loading || self.busy.is_some() {
            return;
        }
        self.loading = true;
        cx.notify();
        let task = cx.background_spawn(async move { Workspace::open(&directory) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |view, cx| {
                view.loading = false;
                match result {
                    Ok((workspace, project)) => {
                        let same = view
                            .workspace
                            .as_ref()
                            .is_some_and(|old| old.root == workspace.root);
                        if view.recent.first() != Some(&workspace.root) {
                            view.recent.retain(|path| *path != workspace.root);
                            view.recent.insert(0, workspace.root.clone());
                            view.recent.truncate(6);
                            crate::menus::refresh_recent(&view.recent, cx);
                        }
                        if !same {
                            view.page = if workspace.bare {
                                Page::Branches
                            } else {
                                Page::Graph
                            };
                            view.selected = None;
                            view.selection_history.clear();
                            view.relation_filter = None;
                            view.library_filter = LibraryFilter::All;
                            view.library_page = 0;
                            view.tab = Tab::Overview;
                            view.all_branches = false;
                            view.query_result = None;
                            view.query_busy = false;
                            view.query_epoch += 1;
                            view.panel_epoch += 1;
                            view.activity.clear();
                            view.scroll.set_offset(point(px(0.), px(0.)));
                        }
                        if !view.selected.as_ref().is_some_and(|id| {
                            workspace.is_known(id) || same && view.tab == Tab::History
                        }) {
                            view.selected = workspace.initial_pair();
                        }
                        let project = Arc::new(project);
                        view.workspace = Some(workspace);
                        view.project = Some(project.clone());
                        view.load_review(project, cx);
                        view.clear_detail();
                        view.load_detail(cx);
                    }
                    Err(error)
                        if quiet
                            && matches!(
                                error.downcast_ref::<Error>(),
                                Some(Error::NoProject(_))
                            ) => {}
                    Err(error) => view.notice = Some((format!("{error:#}"), true)),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn load_review(&mut self, project: Arc<Project>, cx: &mut Context<Self>) {
        self.review_epoch += 1;
        let epoch = self.review_epoch;
        self.reviewing = true;
        let task = cx.background_spawn(async move { model::inspect_review(&project) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |view, cx| {
                if epoch != view.review_epoch {
                    return;
                }
                view.reviewing = false;
                match result {
                    Ok(review) => {
                        if let Some(workspace) = &mut view.workspace {
                            workspace.apply_review(review);
                        }
                    }
                    Err(error) => {
                        view.notice = Some((format!("Review unavailable. {error:#}"), true))
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn close_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.loading || self.busy.is_some() || self.modal.is_some() {
            return;
        }
        self.workspace = None;
        self.project = None;
        self.selected = None;
        self.review_epoch += 1;
        self.reviewing = false;
        self.query_epoch += 1;
        self.query_busy = false;
        self.clear_detail();
        self.notice = None;
        self.focus(window);
        cx.notify();
    }

    pub fn show_impact(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(project) = self.project.clone() else {
            return;
        };
        self.fetch_text(
            "Transitive impact".into(),
            id.clone(),
            move |_| {
                let downstream = project.downstream(&id);
                if downstream.is_empty() {
                    return Ok("No downstream pairs follow the current version.".into());
                }
                Ok(downstream
                    .into_iter()
                    .map(|pair| format!("{}  {}", pair.id, pair.subject_rel))
                    .collect::<Vec<_>>()
                    .join("\n"))
            },
            cx,
        );
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        if let Some(root) = self.workspace.as_ref().map(|ws| ws.root.clone()) {
            self.open(root, false, cx);
        }
    }

    pub fn pick_project(&mut self, cx: &mut Context<Self>) {
        if self.loading || self.busy.is_some() {
            return;
        }
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Open Evidence project".into()),
        });
        cx.spawn(async move |this, cx| match receiver.await {
            Ok(Ok(Some(paths))) => {
                if let Some(path) = paths.into_iter().next() {
                    let _ = this.update(cx, |view, cx| view.open(path, false, cx));
                }
            }
            Ok(Ok(None)) => {}
            Ok(Err(error)) => {
                let _ = this.update(cx, |view, cx| {
                    view.notice = Some((error.to_string(), true));
                    cx.notify();
                });
            }
            Err(_) => {}
        })
        .detach();
    }

    pub fn navigate(&mut self, page: Page, cx: &mut Context<Self>) {
        self.page = page;
        self.scroll.set_offset(point(px(0.), px(0.)));
        if page.has_inspector() && self.detail.is_none() {
            self.load_detail(cx);
        }
        cx.notify();
    }

    pub fn select(&mut self, id: String, tab: Tab, cx: &mut Context<Self>) {
        if self.selected.as_ref() != Some(&id) {
            if let Some(last) = self.selected.replace(id) {
                self.selection_history.push(last);
            }
            self.clear_detail();
            if self.page == Page::Graph {
                self.scroll.set_offset(point(px(0.), px(0.)));
            }
        } else if self.tab != tab {
            self.cache_detail();
        } else {
            self.inspect = true;
            if self.detail.is_none() {
                self.load_detail(cx);
            }
            cx.notify();
            return;
        }
        self.inspect = true;
        self.tab = tab;
        self.inspector_scroll.set_offset(point(px(0.), px(0.)));
        self.load_detail(cx);
        cx.notify();
    }

    pub fn go_back(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.selection_history.pop() {
            self.tab = if self
                .workspace
                .as_ref()
                .is_some_and(|ws| ws.rows.contains_key(&id))
            {
                Tab::Overview
            } else {
                Tab::History
            };
            self.selected = Some(id);
            self.clear_detail();
            self.inspector_scroll.set_offset(point(px(0.), px(0.)));
            self.inspect = true;
            self.navigate(Page::Graph, cx);
        }
    }

    fn detail_key(&self) -> &'static str {
        match self.tab {
            Tab::Overview | Tab::Claims => "pair",
            Tab::History if self.all_branches => "all-history",
            tab => tab.label(),
        }
    }

    fn cache_detail(&mut self) {
        if let Some(detail) = self.detail.take() {
            self.detail_cache.insert(self.detail_key(), detail);
        }
        self.detail_epoch += 1;
    }

    pub fn clear_detail(&mut self) {
        self.detail = None;
        self.detail_cache.clear();
        self.detail_epoch += 1;
    }

    pub fn load_detail(&mut self, cx: &mut Context<Self>) {
        if let Some(detail) = self.detail_cache.remove(self.detail_key()) {
            self.detail = Some(detail);
            return;
        }
        let (Some(project), Some(id)) = (&self.project, &self.selected) else {
            return;
        };
        let project = project.clone();
        let id = id.clone();
        let tab = self.tab;
        let all_branches = self.all_branches;
        self.detail_epoch += 1;
        let epoch = self.detail_epoch;
        let task = cx
            .background_spawn(async move { model::inspect_pair(&project, &id, tab, all_branches) });
        cx.spawn(async move |this, cx| {
            let detail = task.await;
            let _ = this.update(cx, |view, cx| {
                if epoch == view.detail_epoch {
                    view.detail = Some(detail);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn run(&mut self, operation: Operation, cx: &mut Context<Self>) {
        if self.busy.is_some() || self.loading {
            return;
        }
        let root = match self.workspace.as_ref() {
            Some(workspace) => workspace.root.clone(),
            None => std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
        };
        let title = operation.label().to_owned();
        let preview = matches!(
            operation,
            Operation::Update { dry_run: true, .. } | Operation::Pin { dry_run: true, .. }
        );
        let refresh = operation.refreshes();
        let apply = if preview {
            let mut apply = operation.clone();
            match &mut apply {
                Operation::Update { dry_run, .. } | Operation::Pin { dry_run, .. } => {
                    *dry_run = false
                }
                _ => {}
            }
            Some(apply)
        } else {
            None
        };
        self.busy = Some(title.clone());
        self.modal = None;
        self.panel_epoch += 1;
        self.notice = None;
        cx.notify();
        let task = cx.background_spawn(async move { operation.run(&root) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |view, cx| {
                view.busy = None;
                match result {
                    Ok(outcome) => {
                        let opened = outcome.open.is_some();
                        if let Some(root) = outcome.open {
                            view.open(root, false, cx);
                        }
                        view.notice = Some((outcome.summary.clone(), outcome.needs_attention));
                        if preview {
                            let text = crate::screens::preview_report(&outcome.data);
                            view.show_text(
                                PanelText {
                                    title: title.clone(),
                                    subtitle: outcome.summary.clone(),
                                    text,
                                    error: outcome.needs_attention,
                                    actions: apply
                                        .into_iter()
                                        .filter(|_| !outcome.needs_attention)
                                        .map(|operation| ("Continue to apply…", operation))
                                        .collect(),
                                },
                                cx,
                            );
                        }
                        if opened {
                            // Opening a different workspace clears its predecessor’s activity.
                            // The clone report remains available in this panel.
                            if !outcome.data.is_null() {
                                view.show_text(
                                    PanelText {
                                        title: title.clone(),
                                        subtitle: outcome.summary.clone(),
                                        text: crate::screens::preview_report(&outcome.data),
                                        error: outcome.needs_attention,
                                        actions: Vec::new(),
                                    },
                                    cx,
                                );
                            }
                        }
                        view.record(Activity {
                            title,
                            summary: outcome.summary,
                            data: outcome.data,
                            attention: outcome.needs_attention,
                        });
                    }
                    Err(error) => {
                        let summary = format!("{error:#}");
                        view.notice = Some((summary.clone(), true));
                        view.record(Activity {
                            title,
                            summary,
                            data: Value::Null,
                            attention: true,
                        });
                    }
                }
                if refresh {
                    view.refresh(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn record(&mut self, entry: Activity) {
        self.activity.insert(0, entry);
        self.activity.truncate(40);
    }

    pub fn show_text(&mut self, content: PanelText, cx: &mut Context<Self>) {
        self.popup = None;
        self.panel_epoch += 1;
        self.modal_scroll.set_offset(point(px(0.), px(0.)));
        self.modal = Some(Modal::Text(content));
        cx.notify();
    }

    pub fn fetch_text(
        &mut self,
        title: String,
        subtitle: String,
        load: impl FnOnce(PathBuf) -> Result<String> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.workspace.as_ref().map(|ws| ws.root.clone()) else {
            return;
        };
        self.show_text(
            PanelText {
                title: title.clone(),
                subtitle: subtitle.clone(),
                text: "Loading…".into(),
                error: false,
                actions: Vec::new(),
            },
            cx,
        );
        let epoch = self.panel_epoch;
        let task = cx.background_spawn(async move { load(root) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |view, cx| {
                if epoch == view.panel_epoch {
                    let error = result.is_err();
                    let text = result.unwrap_or_else(|error| format!("{error:#}"));
                    view.show_text(
                        PanelText {
                            title,
                            subtitle,
                            text,
                            error,
                            actions: Vec::new(),
                        },
                        cx,
                    );
                }
            });
        })
        .detach();
    }

    pub fn show_excerpt(&mut self, request: Excerpt, title: String, cx: &mut Context<Self>) {
        let version = request.revision.as_deref().unwrap_or("Current version");
        let subtitle = format!("{} · {version}", request.id);
        self.fetch_text(
            title,
            subtitle,
            move |root| model::excerpt(&root, request),
            cx,
        );
    }

    pub fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.modal.take();
        self.panel_epoch += 1;
        self.focus(window);
        cx.notify();
    }

    pub fn find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.workspace.is_none() || self.modal.is_some() {
            return;
        }
        self.panel_epoch += 1;
        self.modal_scroll.set_offset(point(px(0.), px(0.)));
        self.modal = Some(Modal::Find);
        self.finder.read(cx).focus_handle(cx).focus(window);
        cx.notify();
    }

    pub fn submit(&mut self, preview: bool, cx: &mut Context<Self>) {
        if let Some(Modal::Form(form)) = &mut self.modal {
            let values = form
                .fields
                .iter()
                .map(|field| field.input.read(cx).value().to_owned())
                .collect::<Vec<_>>();
            let checks = form
                .checks
                .iter()
                .map(|(_, enabled)| *enabled)
                .collect::<Vec<_>>();
            match (form.create)(&values, &checks, preview) {
                Ok(operation) => self.run(operation, cx),
                Err(error) => {
                    form.error = Some(error.to_string());
                    cx.notify();
                }
            }
        }
    }

    pub fn submit_compare(&mut self, cx: &mut Context<Self>) {
        let Some(Modal::Compare { id, fields, error }) = &mut self.modal else {
            return;
        };
        let base = fields[0].input.read(cx).value().trim();
        let target = fields[1].input.read(cx).value().trim();
        if base.is_empty() {
            *error = Some("Enter a base version.".into());
            cx.notify();
            return;
        }
        let left = format!("{id}@{base}");
        let right = (!target.is_empty()).then(|| format!("{id}@{target}"));
        self.show_diff(left, right, cx);
    }

    pub fn query(&mut self, cx: &mut Context<Self>) {
        let Some(ws) = self.workspace.as_ref() else {
            return;
        };
        if self.query_busy {
            return;
        }
        let text = self.query_input.read(cx).value().trim().to_owned();
        if text.is_empty() {
            return;
        }
        let root = ws.root.clone();
        self.query_busy = true;
        self.query_result = None;
        self.query_epoch += 1;
        let epoch = self.query_epoch;
        cx.notify();
        let task = cx.background_spawn(async move { model::query(&root, &text) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |view, cx| {
                if epoch == view.query_epoch {
                    view.query_busy = false;
                    view.query_result = Some(result);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn edit_file(path: &Path, cx: &App) {
        if let Ok(uri) = url::Url::from_file_path(path) {
            cx.open_url(uri.as_str());
        }
    }

    pub fn copy(value: String, cx: &mut App) {
        cx.write_to_clipboard(ClipboardItem::new_string(value));
    }
}

impl Render for Workbench {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = self.workspace.as_ref().map_or_else(
            || "Evidence Workbench".to_owned(),
            |workspace| format!("{} — Evidence", workspace.name()),
        );
        if title != self.window_title {
            window.set_window_title(&title);
            self.window_title = title;
        }
        let layout = if self.workspace.is_some() {
            self.render_workspace(window, cx).into_any_element()
        } else {
            self.welcome(cx).into_any_element()
        };
        let root = div()
            .id("workbench")
            .key_context("Workbench")
            .track_focus(&self.focus)
            .tab_group()
            .when(
                self.modal.is_none() && self.busy.is_none() && !self.loading,
                |root| {
                    root.on_action(
                        cx.listener(|view, _: &OpenProject, _, cx| view.pick_project(cx)),
                    )
                    .when(self.workspace.is_some(), |root| {
                        root.on_action(cx.listener(|view, _: &Reload, _, cx| view.refresh(cx)))
                            .on_action(cx.listener(|view, _: &CloseProject, window, cx| {
                                view.close_project(window, cx)
                            }))
                    })
                },
            )
            .when(
                self.modal.is_none() && self.workspace.as_ref().is_some_and(|ws| !ws.bare),
                |root| {
                    root.on_action(
                        cx.listener(|view, _: &FindEvidence, window, cx| view.find(window, cx)),
                    )
                    .when(!self.selection_history.is_empty(), |root| {
                        root.on_action(cx.listener(|view, _: &Back, _, cx| view.go_back(cx)))
                    })
                },
            )
            .on_action(cx.listener(|view, _: &NextControl, window, cx| {
                if view.popup.is_some() {
                    view.close_popup(window, cx);
                } else {
                    window.focus_next();
                }
            }))
            .on_action(cx.listener(|view, _: &PreviousControl, window, cx| {
                if view.popup.is_some() {
                    view.close_popup(window, cx);
                } else {
                    window.focus_prev();
                }
            }))
            .on_action(cx.listener(|view, _: &Dismiss, window, cx| {
                if view.popup.is_some() {
                    view.close_popup(window, cx);
                } else if view.modal.is_some() {
                    view.dismiss(window, cx);
                }
            }))
            .on_action(
                cx.listener(|view, _: &Submit, window, cx| match view.modal {
                    Some(Modal::Form(_)) => view.submit(false, cx),
                    Some(Modal::Compare { .. }) => view.submit_compare(cx),
                    Some(Modal::Find) => view.open_first_search_result(window, cx),
                    None if view.page == Page::Query => view.query(cx),
                    _ => {}
                }),
            )
            .when(self.popup.is_some(), |root| {
                root.on_key_down(cx.listener(Self::popup_key))
            });
        let root = if cfg!(target_os = "macos") {
            root
        } else {
            root.child(self.window_menu_bar(cx))
        };
        self.desktop_actions(root, cx)
            .size_full()
            .flex()
            .flex_col()
            .relative()
            .text_color(rgb(TEXT))
            .bg(rgb(BASE))
            .font_family(if cfg!(target_os = "macos") {
                ".SystemUIFont"
            } else {
                "sans-serif"
            })
            .text_size(px(13.))
            .child(layout)
            .child(self.status_bar(cx))
            .when(self.modal.is_some(), |root| {
                root.child(self.render_modal(cx))
            })
            .children(self.popup_layer(window, cx))
    }
}
