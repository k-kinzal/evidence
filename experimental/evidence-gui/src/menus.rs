use std::path::PathBuf;

use gpui::{
    Action, AnyElement, App, Context, FocusHandle, KeyBinding, Menu, MenuItem, MouseButton,
    OwnedMenuItem, Pixels, Point, Stateful, Window, actions, div, point, prelude::*, px, rgb,
};

use crate::input::{Copy, Cut, Paste, SelectAll};
use crate::model::{Operation, Tab};
use crate::theme::*;
use crate::workbench::{Page, PanelText, Workbench};

actions!(
    desktop,
    [
        Initialize,
        CloneProject,
        RevealProject,
        AddKnowledge,
        UpdateProject,
        NewBranch,
        ConfigurePeer,
        ShowGraph,
        ShowLibrary,
        ShowReview,
        ShowBranches,
        ShowQuery,
        ShowActivity,
        ShowSettings,
        ToggleInspector,
        ShowClaims,
        ShowFiles,
        ShowHistory,
        ShowCoverage,
        ShowAssessments,
        UpdateKnowledge,
        PinKnowledge,
        Impact,
        WorkingDiff,
        CompareKnowledge,
        CopyKnowledgeId,
        Minimize,
        Zoom,
        FullScreen,
    ]
);

#[derive(Clone, PartialEq, Action)]
#[action(namespace = desktop, no_json)]
struct Inspect {
    id: String,
    tab: Tab,
    graph: bool,
}

#[derive(Clone, PartialEq, Action)]
#[action(namespace = desktop, no_json)]
struct CopyValue(String);

#[derive(Clone, PartialEq, Action)]
#[action(namespace = desktop, no_json)]
struct OpenRecent(PathBuf);

#[derive(Clone, PartialEq, Action)]
#[action(namespace = desktop, no_json)]
enum KnowledgeAction {
    Impact(String),
    Update(String),
    Pin(String),
    Compare(String),
    WorkingDiff(String),
}

#[derive(Clone, PartialEq, Action)]
#[action(namespace = desktop, no_json)]
enum BranchAction {
    Switch(String),
    Merge(String),
    Fetch(String),
    Delete(String),
    Push(String),
    ConfigurePeer(String),
}

#[derive(Clone, PartialEq, Action)]
#[action(namespace = desktop, no_json)]
enum RevisionAction {
    Compare(String, Option<String>),
    Revert { id: String, revision: String },
    Record { revision: String, text: String },
}

pub(crate) fn install(cx: &mut App) {
    let key = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    cx.bind_keys([
        KeyBinding::new(&format!("{key}-shift-n"), Initialize, None),
        KeyBinding::new(&format!("{key}-w"), super::workbench::CloseProject, None),
        KeyBinding::new(&format!("{key}-shift-r"), UpdateProject, None),
        KeyBinding::new(&format!("{key}-1"), ShowGraph, None),
        KeyBinding::new(&format!("{key}-2"), ShowLibrary, None),
        KeyBinding::new(&format!("{key}-3"), ShowReview, None),
        KeyBinding::new(&format!("{key}-shift-i"), ToggleInspector, None),
        KeyBinding::new(&format!("{key}-shift-h"), ShowHistory, None),
        KeyBinding::new(&format!("{key}-m"), Minimize, None),
    ]);
    cx.set_menus(application_menus(&[]));
}

fn application_menus(recent: &[PathBuf]) -> Vec<Menu> {
    use crate::workbench::{Back, CloseProject, FindEvidence, OpenProject, Quit, Reload};
    use gpui::OsAction;

    vec![
        menu("Evidence", vec![MenuItem::action("Quit Evidence", Quit)]),
        menu(
            "File",
            vec![
                MenuItem::action("Open Project…", OpenProject),
                submenu(
                    "Open Recent",
                    recent
                        .iter()
                        .map(|path| {
                            let label = path
                                .file_name()
                                .unwrap_or(path.as_os_str())
                                .to_string_lossy();
                            MenuItem::action(label.into_owned(), OpenRecent(path.clone()))
                        })
                        .collect(),
                ),
                MenuItem::action("Initialize Project…", Initialize),
                MenuItem::action("Clone Peer…", CloneProject),
                MenuItem::separator(),
                MenuItem::action("Reveal Project", RevealProject),
                MenuItem::action("Close Project", CloseProject),
            ],
        ),
        menu(
            "Edit",
            vec![
                MenuItem::os_action("Cut", Cut, OsAction::Cut),
                MenuItem::os_action("Copy", Copy, OsAction::Copy),
                MenuItem::os_action("Paste", Paste, OsAction::Paste),
                MenuItem::os_action("Select All", SelectAll, OsAction::SelectAll),
                MenuItem::separator(),
                MenuItem::action("Find Evidence…", FindEvidence),
            ],
        ),
        menu(
            "View",
            vec![
                MenuItem::action("Evidence Graph", ShowGraph),
                MenuItem::action("All Evidence", ShowLibrary),
                MenuItem::action("Review Queue", ShowReview),
                MenuItem::action("Branches & Peers", ShowBranches),
                MenuItem::separator(),
                MenuItem::action("Graph Query", ShowQuery),
                MenuItem::action("Activity", ShowActivity),
                MenuItem::action("Toggle Inspector", ToggleInspector),
                MenuItem::separator(),
                MenuItem::action("Back", Back),
                MenuItem::action("Refresh", Reload),
            ],
        ),
        menu(
            "Project",
            vec![
                MenuItem::action("Update Project…", UpdateProject),
                MenuItem::action("Add Evidence…", AddKnowledge),
                MenuItem::separator(),
                MenuItem::action("New Branch…", NewBranch),
                MenuItem::action("Configure Peer…", ConfigurePeer),
                MenuItem::separator(),
                MenuItem::action("Project Settings", ShowSettings),
            ],
        ),
        menu(
            "Evidence",
            vec![
                submenu(
                    "Inspect",
                    vec![
                        MenuItem::action("Claims", ShowClaims),
                        MenuItem::action("Files", ShowFiles),
                        MenuItem::action("History", ShowHistory),
                        MenuItem::action("Coverage", ShowCoverage),
                        MenuItem::action("Assessments", ShowAssessments),
                    ],
                ),
                submenu(
                    "Compare",
                    vec![
                        MenuItem::action("Against Working Copy…", WorkingDiff),
                        MenuItem::action("Choose Versions…", CompareKnowledge),
                    ],
                ),
                MenuItem::action("Show Downstream Impact…", Impact),
                MenuItem::separator(),
                MenuItem::action("Update Evidence…", UpdateKnowledge),
                MenuItem::action("Pin Evidence…", PinKnowledge),
                MenuItem::action("Copy Evidence ID", CopyKnowledgeId),
            ],
        ),
        menu(
            "Window",
            vec![
                MenuItem::action("Minimize", Minimize),
                MenuItem::action("Zoom", Zoom),
                MenuItem::action("Toggle Full Screen", FullScreen),
            ],
        ),
    ]
}

fn menu(name: &'static str, items: Vec<MenuItem>) -> Menu {
    Menu {
        name: name.into(),
        items,
    }
}

fn submenu(name: &'static str, items: Vec<MenuItem>) -> MenuItem {
    MenuItem::submenu(menu(name, items))
}

pub(crate) fn refresh_recent(recent: &[PathBuf], cx: &App) {
    cx.set_menus(application_menus(recent));
}

pub(crate) struct Popup {
    items: Vec<OwnedMenuItem>,
    enabled: Vec<Box<dyn Action>>,
    origin: Point<Pixels>,
    opened: Option<usize>,
    active: Option<usize>,
    child: Option<usize>,
    previous_focus: Option<FocusHandle>,
}

const WIDTH: f32 = 232.;
const ROW: f32 = 26.;
const SEPARATOR: f32 = 7.;
const PADDING: f32 = 5.;

fn menu_height(items: &[OwnedMenuItem]) -> Pixels {
    px(PADDING * 2. + items.iter().map(item_height).sum::<f32>())
}

fn item_height(item: &OwnedMenuItem) -> f32 {
    if matches!(item, OwnedMenuItem::Separator) {
        SEPARATOR
    } else {
        ROW
    }
}

impl Workbench {
    pub(crate) fn desktop_actions(
        &self,
        root: Stateful<gpui::Div>,
        cx: &Context<Self>,
    ) -> Stateful<gpui::Div> {
        let available = self.modal.is_none();
        let idle = available && self.busy.is_none() && !self.loading;
        let workspace = self.workspace.as_ref();
        let browsing = available && workspace.is_some();
        let edit = available && self.editable();
        let worktree = workspace.is_some_and(|ws| !ws.bare);
        let selected = browsing && self.selected.is_some() && worktree;
        let known = selected
            && workspace.is_some_and(|ws| {
                self.selected
                    .as_ref()
                    .is_some_and(|id| ws.rows.contains_key(id))
            });

        root.on_action(cx.listener(|_, _: &Minimize, window, _| window.minimize_window()))
            .on_action(cx.listener(|_, _: &Zoom, window, _| window.zoom_window()))
            .on_action(cx.listener(|_, _: &FullScreen, window, _| window.toggle_fullscreen()))
            .when(idle, |root| {
                root.on_action(cx.listener(|v, _: &Initialize, w, cx| v.initialize_form(w, cx)))
                    .on_action(cx.listener(|v, _: &CloneProject, w, cx| v.clone_form(w, cx)))
                    .on_action(
                        cx.listener(|v, a: &OpenRecent, _, cx| v.open(a.0.clone(), false, cx)),
                    )
            })
            .when(browsing, |root| {
                root.on_action(cx.listener(|v, _: &RevealProject, _, cx| {
                    if let Some(ws) = &v.workspace {
                        cx.reveal_path(&ws.root);
                    }
                }))
                .on_action(cx.listener(|v, _: &ShowBranches, _, cx| v.navigate(Page::Branches, cx)))
                .on_action(cx.listener(|v, _: &ShowQuery, _, cx| v.navigate(Page::Query, cx)))
                .on_action(cx.listener(|v, _: &ShowActivity, _, cx| v.navigate(Page::Activity, cx)))
                .on_action(cx.listener(|v, _: &ShowSettings, _, cx| v.navigate(Page::Settings, cx)))
                .on_action(cx.listener(|_, a: &CopyValue, _, cx| Self::copy(a.0.clone(), cx)))
            })
            .when(browsing && worktree, |root| {
                root.on_action(cx.listener(|v, _: &ShowGraph, _, cx| v.navigate(Page::Graph, cx)))
                    .on_action(
                        cx.listener(|v, _: &ShowLibrary, _, cx| v.navigate(Page::Library, cx)),
                    )
                    .on_action(cx.listener(|v, _: &ShowReview, _, cx| v.navigate(Page::Review, cx)))
                    .on_action(cx.listener(|v, a: &Inspect, _, cx| {
                        if a.graph {
                            v.navigate(Page::Graph, cx);
                        }
                        v.select(a.id.clone(), a.tab, cx);
                    }))
                    .on_action(cx.listener(|v, a: &RevisionAction, window, cx| match a {
                        RevisionAction::Record { revision, text } => v.show_text(
                            PanelText {
                                title: "Immutable record".into(),
                                subtitle: revision.clone(),
                                text: text.clone(),
                                error: false,
                                actions: Vec::new(),
                            },
                            cx,
                        ),
                        RevisionAction::Compare(left, right) => {
                            v.show_diff(left.clone(), right.clone(), cx)
                        }
                        RevisionAction::Revert { id, revision } if v.editable() => v.confirm(
                            Operation::Revert {
                                id: id.clone(),
                                version: revision.clone(),
                            },
                            window,
                            cx,
                        ),
                        RevisionAction::Revert { .. } => {}
                    }))
                    .on_action(cx.listener(|v, a: &KnowledgeAction, w, cx| match a {
                        KnowledgeAction::Impact(id) => v.show_impact(id.clone(), cx),
                        KnowledgeAction::Update(id) => v.update_form(Some(id.clone()), None, w, cx),
                        KnowledgeAction::Pin(id) => v.pin_form(id.clone(), w, cx),
                        KnowledgeAction::Compare(id) => v.compare_form(id.clone(), w, cx),
                        KnowledgeAction::WorkingDiff(id) => v.show_diff(id.clone(), None, cx),
                    }))
            })
            .when(selected, |root| {
                root.on_action(cx.listener(|v, _: &ToggleInspector, _, cx| v.toggle_inspector(cx)))
                    .on_action(
                        cx.listener(|v, _: &ShowHistory, _, cx| v.inspect_tab(Tab::History, cx)),
                    )
                    .on_action(cx.listener(|v, _: &WorkingDiff, _, cx| {
                        if let Some(id) = v.selected.clone() {
                            v.show_diff(id, None, cx);
                        }
                    }))
                    .on_action(cx.listener(|v, _: &Impact, _, cx| {
                        if let Some(id) = v.selected.clone() {
                            v.show_impact(id, cx);
                        }
                    }))
                    .on_action(cx.listener(|v, _: &CompareKnowledge, w, cx| {
                        if let Some(id) = v.selected.clone() {
                            v.compare_form(id, w, cx);
                        }
                    }))
                    .on_action(cx.listener(|v, _: &CopyKnowledgeId, _, cx| {
                        if let Some(id) = v.selected.clone() {
                            Self::copy(id, cx);
                        }
                    }))
            })
            .when(known, |root| {
                root.on_action(
                    cx.listener(|v, _: &ShowClaims, _, cx| v.inspect_tab(Tab::Claims, cx)),
                )
                .on_action(cx.listener(|v, _: &ShowFiles, _, cx| v.inspect_tab(Tab::Content, cx)))
                .on_action(
                    cx.listener(|v, _: &ShowCoverage, _, cx| v.inspect_tab(Tab::Coverage, cx)),
                )
                .on_action(
                    cx.listener(|v, _: &ShowAssessments, _, cx| {
                        v.inspect_tab(Tab::Assessments, cx)
                    }),
                )
            })
            .when(edit, |root| {
                root.on_action(
                    cx.listener(|v, _: &UpdateProject, w, cx| v.update_form(None, None, w, cx)),
                )
                .on_action(cx.listener(|v, _: &NewBranch, w, cx| v.branch_form(w, cx)))
                .on_action(cx.listener(|v, _: &ConfigurePeer, w, cx| {
                    v.config_form(Some("remote.origin.url"), w, cx)
                }))
                .on_action(cx.listener(|v, a: &BranchAction, w, cx| {
                    let operation = match a {
                        BranchAction::Switch(name) => Operation::Switch(name.clone()),
                        BranchAction::Merge(name) => Operation::Merge(name.clone()),
                        BranchAction::Delete(name) => Operation::DeleteBranch(name.clone()),
                        BranchAction::Push(name) => Operation::Push(name.clone()),
                        BranchAction::ConfigurePeer(name) => {
                            v.config_form(Some(&format!("remote.{name}.url")), w, cx);
                            return;
                        }
                        BranchAction::Fetch(name) => {
                            v.update_form(None, Some(name.clone()), w, cx);
                            return;
                        }
                    };
                    v.confirm(operation, w, cx);
                }))
            })
            .when(edit && worktree, |root| {
                root.on_action(cx.listener(|v, _: &AddKnowledge, w, cx| v.add_form(w, cx)))
            })
            .when(edit && known, |root| {
                root.on_action(cx.listener(|v, _: &PinKnowledge, w, cx| {
                    if let Some(id) = v.selected.clone() {
                        v.pin_form(id, w, cx);
                    }
                }))
                .on_action(cx.listener(|v, _: &UpdateKnowledge, w, cx| {
                    if let Some(id) = v.selected.clone() {
                        v.update_form(Some(id), None, w, cx);
                    }
                }))
            })
    }

    fn inspect_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if let Some(id) = self.selected.clone() {
            if !self.page.has_inspector() {
                self.navigate(Page::Graph, cx);
            }
            self.select(id, tab, cx);
        }
    }

    pub(crate) fn toggle_inspector(&mut self, cx: &mut Context<Self>) {
        if !self.page.has_inspector() {
            self.navigate(Page::Graph, cx);
            self.inspect = true;
        } else {
            self.inspect = !self.inspect;
        }
        if self.inspect && self.detail.is_none() {
            self.load_detail(cx);
        }
        cx.notify();
    }

    pub(crate) fn knowledge_menu(
        &mut self,
        id: String,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(ws) = &self.workspace else {
            return;
        };
        let entry = ws.rows.get(&id);
        let inspect = |label, tab, graph| {
            MenuItem::action(
                label,
                Inspect {
                    id: id.clone(),
                    tab,
                    graph,
                },
            )
        };
        let mut views = vec![];
        if entry.is_some() {
            views.extend([
                inspect("Overview", Tab::Overview, false),
                inspect("Claims", Tab::Claims, false),
                inspect("Files", Tab::Content, false),
                inspect("Coverage", Tab::Coverage, false),
                inspect("Assessments", Tab::Assessments, false),
            ]);
        }
        views.push(inspect("History", Tab::History, false));
        let mut copy = vec![MenuItem::action("Evidence ID", CopyValue(id.clone()))];
        if let Some(entry) = entry {
            copy.push(MenuItem::action(
                "Subject Path",
                CopyValue(entry.subject.clone()),
            ));
        }
        let mut items = vec![
            inspect(
                "Focus in Graph",
                if entry.is_some() {
                    Tab::Overview
                } else {
                    Tab::History
                },
                true,
            ),
            submenu("Inspect", views),
            MenuItem::action(
                "Show Downstream Impact…",
                KnowledgeAction::Impact(id.clone()),
            ),
            submenu(
                "Compare",
                vec![
                    MenuItem::action(
                        "Against Working Copy…",
                        KnowledgeAction::WorkingDiff(id.clone()),
                    ),
                    MenuItem::action("Choose Versions…", KnowledgeAction::Compare(id.clone())),
                ],
            ),
            submenu("Copy", copy),
        ];
        if entry.is_some() && self.editable() && !ws.bare {
            items.extend([
                MenuItem::separator(),
                MenuItem::action("Update Evidence…", KnowledgeAction::Update(id.clone())),
                MenuItem::action("Pin Evidence…", KnowledgeAction::Pin(id.clone())),
            ]);
        }
        self.open_popup(items, at, window, cx);
    }

    pub(crate) fn branch_menu(
        &mut self,
        name: String,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(ws) = &self.workspace else {
            return;
        };
        let mut items = vec![MenuItem::action(
            "Copy Branch Name",
            CopyValue(name.clone()),
        )];
        if self.editable() && ws.branch != name {
            items.insert(
                0,
                MenuItem::action("Switch to Branch…", BranchAction::Switch(name.clone())),
            );
            if !ws.bare {
                items.insert(
                    1,
                    MenuItem::action("Merge into Current…", BranchAction::Merge(name.clone())),
                );
                items.insert(
                    2,
                    MenuItem::action("Fetch Branch…", BranchAction::Fetch(name.clone())),
                );
            }
            items.extend([
                MenuItem::separator(),
                MenuItem::action("Delete Branch…", BranchAction::Delete(name)),
            ]);
        }
        self.open_popup(items, at, window, cx);
    }

    pub(crate) fn peer_menu(
        &mut self,
        name: String,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut items = vec![MenuItem::action("Copy Peer Name", CopyValue(name.clone()))];
        if self.editable() {
            items.insert(
                0,
                MenuItem::action("Push to Peer…", BranchAction::Push(name.clone())),
            );
            items.push(MenuItem::action(
                "Configure Peer…",
                BranchAction::ConfigurePeer(name),
            ));
        }
        self.open_popup(items, at, window, cx);
    }

    pub(crate) fn revision_menu(
        &mut self,
        revision: &crate::inspector::Revision,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let hash = revision.reference();
        let mut compare = if revision.conflict {
            vec![MenuItem::action(
                "Conflict Sides…",
                RevisionAction::Compare(hash.clone(), None),
            )]
        } else {
            vec![MenuItem::action(
                "Against Working Copy…",
                RevisionAction::Compare(hash.clone(), None),
            )]
        };
        compare.extend(revision.parents.iter().map(|parent| {
            MenuItem::action(
                format!("Parent {}…", parent.short()),
                RevisionAction::Compare(format!("{}@{parent}", revision.id), Some(hash.clone())),
            )
        }));
        let mut items = vec![
            MenuItem::action(
                "Open Record…",
                RevisionAction::Record {
                    revision: revision.version.to_string(),
                    text: revision.text.clone(),
                },
            ),
            submenu("Compare", compare),
            MenuItem::action("Copy Version ID", CopyValue(revision.version.to_string())),
        ];
        if self.editable() && !revision.conflict {
            items.extend([
                MenuItem::separator(),
                MenuItem::action(
                    "Revert to This Version…",
                    RevisionAction::Revert {
                        id: revision.id.clone(),
                        revision: revision.version.to_string(),
                    },
                ),
            ]);
        }
        self.open_popup(items, at, window, cx);
    }

    pub(crate) fn window_menu_bar(&self, cx: &Context<Self>) -> impl IntoElement {
        row()
            .gap_0()
            .px_2()
            .h(px(27.))
            .flex_none()
            .bg(rgb(RAIL))
            .child(
                row()
                    .gap_0()
                    .children(application_menus(&self.recent).into_iter().map(|menu| {
                        let menu = menu.owned();
                        div()
                            .id(menu.name.clone())
                            .px_2()
                            .h_full()
                            .flex()
                            .items_center()
                            .hover(|s| s.bg(rgb(HOVER)))
                            .tab_index(0)
                            .child(menu.name)
                            .on_click(cx.listener(
                                move |v, event: &gpui::ClickEvent, window, cx| {
                                    v.show_popup(menu.items.clone(), event.position(), window, cx);
                                },
                            ))
                    })),
            )
    }

    pub(crate) fn open_popup(
        &mut self,
        items: Vec<MenuItem>,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_popup(
            items.into_iter().map(MenuItem::owned).collect(),
            at,
            window,
            cx,
        );
    }

    fn show_popup(
        &mut self,
        items: Vec<OwnedMenuItem>,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.modal.is_some() || items.is_empty() {
            return;
        }
        let previous_focus = window.focused(cx);
        let mut enabled = Vec::new();
        enabled_actions(&items, &mut enabled, window, cx);
        self.focus(window);
        self.popup = Some(Popup {
            items,
            enabled,
            origin: at,
            opened: None,
            active: None,
            child: None,
            previous_focus,
        });
        cx.notify();
    }

    pub(crate) fn close_popup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(popup) = self.popup.take() {
            if let Some(previous) = popup.previous_focus {
                previous.focus(window);
            }
            cx.notify();
        }
    }

    fn popup_select(
        &mut self,
        index: usize,
        child: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(popup) = &mut self.popup else {
            return;
        };
        let item = if child {
            match popup.opened.and_then(|i| popup.items.get(i)) {
                Some(OwnedMenuItem::Submenu(menu)) => menu.items.get(index),
                _ => None,
            }
        } else {
            popup.items.get(index)
        };
        match item {
            Some(OwnedMenuItem::Submenu(_)) => {
                popup.opened = Some(index);
                popup.active = Some(index);
                popup.child = None;
                cx.notify();
            }
            Some(OwnedMenuItem::Action { action, .. })
                if enabled_action(&popup.enabled, action.as_ref()) =>
            {
                let action = action.boxed_clone();
                self.close_popup(window, cx);
                window.dispatch_action(action, cx);
            }
            _ => {}
        }
    }

    pub(crate) fn popup_key(
        &mut self,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(popup) = &mut self.popup else {
            return;
        };
        cx.stop_propagation();
        match event.keystroke.key.as_str() {
            "escape" | "tab" => self.close_popup(window, cx),
            "left" => {
                popup.opened = None;
                popup.child = None;
                cx.notify();
            }
            "right" => {
                if let Some(index) = popup.active
                    && let Some(OwnedMenuItem::Submenu(menu)) = popup.items.get(index)
                {
                    popup.opened = Some(index);
                    popup.child = next_item(&menu.items, None, true, &popup.enabled);
                    cx.notify();
                }
            }
            "up" | "down" => {
                let forward = event.keystroke.key == "down";
                if let Some(index) = popup.opened
                    && let Some(OwnedMenuItem::Submenu(menu)) = popup.items.get(index)
                {
                    popup.child = next_item(&menu.items, popup.child, forward, &popup.enabled);
                } else {
                    popup.active = next_item(&popup.items, popup.active, forward, &popup.enabled);
                }
                cx.notify();
            }
            "enter" | "space" => {
                let child = popup.child.is_some();
                if let Some(index) = popup.child.or(popup.active) {
                    self.popup_select(index, child, window, cx);
                }
            }
            _ => {}
        }
    }

    pub(crate) fn popup_layer(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let popup = self.popup.as_ref()?;
        let viewport = window.viewport_size();
        let inset = px(5.);
        let w = px(WIDTH);
        let h = menu_height(&popup.items);
        let x = popup
            .origin
            .x
            .clamp(inset, (viewport.width - w - inset).max(inset));
        let y = popup
            .origin
            .y
            .clamp(inset, (viewport.height - h - inset).max(inset));
        let suppress =
            |_: &gpui::MouseDownEvent, _: &mut Window, cx: &mut App| cx.stop_propagation();
        Some(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .occlude()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|v, _, w, cx| {
                                cx.stop_propagation();
                                v.close_popup(w, cx);
                            }),
                        )
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(|v, _, w, cx| {
                                cx.stop_propagation();
                                v.close_popup(w, cx);
                            }),
                        ),
                )
                .child(
                    Self::popup_panel(
                        &popup.items,
                        point(x, y),
                        popup.active,
                        false,
                        viewport.height,
                        &popup.enabled,
                        cx,
                    )
                    .on_mouse_down(MouseButton::Left, suppress)
                    .on_mouse_down(MouseButton::Right, suppress),
                )
                .when_some(popup.opened, |layer, index| {
                    let Some(OwnedMenuItem::Submenu(sub)) = popup.items.get(index) else {
                        return layer;
                    };
                    let sub_x = if x + w * 2. > viewport.width - inset {
                        x - w + px(2.)
                    } else {
                        x + w - px(2.)
                    };
                    let top = y + px(popup.items[..index].iter().map(item_height).sum::<f32>());
                    let sub_y = top.clamp(
                        inset,
                        (viewport.height - menu_height(&sub.items) - inset).max(inset),
                    );
                    layer.child(
                        Self::popup_panel(
                            &sub.items,
                            point(sub_x, sub_y),
                            popup.child,
                            true,
                            viewport.height,
                            &popup.enabled,
                            cx,
                        )
                        .on_mouse_down(MouseButton::Left, suppress)
                        .on_mouse_down(MouseButton::Right, suppress),
                    )
                })
                .into_any_element(),
        )
    }

    fn popup_panel(
        items: &[OwnedMenuItem],
        origin: Point<Pixels>,
        active: Option<usize>,
        child: bool,
        viewport_height: Pixels,
        enabled: &[Box<dyn Action>],
        cx: &Context<Self>,
    ) -> Stateful<gpui::Div> {
        column()
            .id(if child { "submenu" } else { "context-menu" })
            .absolute()
            .top(origin.y)
            .left(origin.x)
            .w(px(WIDTH))
            .max_h(viewport_height - px(10.))
            .overflow_y_scroll()
            .p(px(PADDING))
            .occlude()
            .bg(rgb(POPUP))
            .border_1()
            .border_color(rgb(BORDER))
            .rounded(px(6.))
            .shadow_lg()
            .when(items.is_empty(), |panel| {
                panel.child(subtext("No recent projects").px_2().py_1())
            })
            .children(items.iter().enumerate().filter_map(|(index, item)| {
                let (label, opens, enabled) = match item {
                    OwnedMenuItem::Separator => {
                        return Some(
                            div()
                                .h(px(SEPARATOR))
                                .px_1()
                                .flex_none()
                                .flex()
                                .items_center()
                                .child(divide())
                                .into_any_element(),
                        );
                    }
                    OwnedMenuItem::Submenu(menu) => (menu.name.to_string(), true, true),
                    OwnedMenuItem::Action { name, action, .. } => (
                        name.clone(),
                        false,
                        enabled_action(enabled, action.as_ref()),
                    ),
                    OwnedMenuItem::SystemMenu(_) => return None,
                };
                Some(
                    row()
                        .id(index)
                        .h(px(ROW))
                        .flex_none()
                        .px_2()
                        .rounded(px(3.))
                        .bg(rgb(if Some(index) == active && enabled {
                            ACCENT_BG
                        } else {
                            POPUP
                        }))
                        .text_color(rgb(if enabled { TEXT } else { DIM }))
                        .child(div().flex_1().truncate().child(label))
                        .when(opens, |row| row.child(icon("chevron", MUTED, 12.)))
                        .on_hover(cx.listener(move |v, hovered: &bool, _, cx| {
                            if !hovered {
                                return;
                            }
                            if let Some(popup) = &mut v.popup {
                                if child {
                                    popup.child = enabled.then_some(index);
                                } else {
                                    popup.active = enabled.then_some(index);
                                    popup.opened = opens.then_some(index);
                                    popup.child = None;
                                }
                                cx.notify();
                            }
                        }))
                        .on_click(cx.listener(move |v, _, window, cx| {
                            v.popup_select(index, child, window, cx)
                        }))
                        .into_any_element(),
                )
            }))
    }
}

fn next_item(
    items: &[OwnedMenuItem],
    current: Option<usize>,
    forward: bool,
    enabled: &[Box<dyn Action>],
) -> Option<usize> {
    let count = items.len();
    let start = current.unwrap_or(if forward { count.saturating_sub(1) } else { 0 });
    (1..=count)
        .map(|offset| {
            if forward {
                (start + offset) % count
            } else {
                (start + count - offset) % count
            }
        })
        .find(|&index| match &items[index] {
            OwnedMenuItem::Action { action, .. } => enabled_action(enabled, action.as_ref()),
            OwnedMenuItem::Submenu(_) => true,
            _ => false,
        })
}

fn enabled_action(enabled: &[Box<dyn Action>], action: &dyn Action) -> bool {
    enabled.iter().any(|candidate| candidate.partial_eq(action))
}

fn enabled_actions(
    items: &[OwnedMenuItem],
    enabled: &mut Vec<Box<dyn Action>>,
    window: &Window,
    cx: &mut App,
) {
    for item in items {
        match item {
            OwnedMenuItem::Submenu(menu) => enabled_actions(&menu.items, enabled, window, cx),
            OwnedMenuItem::Action { action, .. }
                if action.as_any().is::<super::workbench::Quit>()
                    || window.is_action_available(action.as_ref(), cx) =>
            {
                enabled.push(action.boxed_clone());
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyboard_navigation_skips_unavailable_revision_targets() {
        let compare = RevisionAction::Compare("note@parent".into(), Some("note@version".into()));
        let other = RevisionAction::Compare("note@other".into(), Some("note@version".into()));
        let items = [
            MenuItem::separator().owned(),
            MenuItem::action("Other parent", other).owned(),
            MenuItem::action("Parent", compare.clone()).owned(),
        ];
        let enabled = [compare.boxed_clone()];

        assert_eq!(next_item(&items, None, true, &enabled), Some(2));
        assert_eq!(next_item(&items, None, false, &enabled), Some(2));
        assert_eq!(next_item(&items, Some(2), true, &enabled), Some(2));
    }
}
