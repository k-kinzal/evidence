use std::path::PathBuf;

use evidence_client::{Currency, KnowledgeOrigin};
use gpui::{
    AnyElement, Context, CursorStyle, Div, FontWeight, MouseButton, Pixels, Window, div,
    prelude::*, px, rgb,
};
use serde_json::Value;

use crate::model::{Operation, ReportDetail, Row, Tab, Workspace};
use crate::theme::*;
use crate::workbench::{LibraryFilter, Page, PanelText, Workbench};

impl Workbench {
    pub fn render_workspace(&self, window: &Window, cx: &Context<Self>) -> Div {
        let Some(workspace) = self.workspace.as_ref() else {
            return div();
        };
        let inspector = self.inspect && self.page.has_inspector() && self.selected.is_some();
        let width = inspector_width(self.inspector_width, window);
        column()
            .flex_1()
            .min_h_0()
            .child(self.toolbar(workspace, inspector, cx))
            .child(
                row()
                    .gap_0()
                    .items_start()
                    .flex_1()
                    .min_h_0()
                    .on_mouse_move(cx.listener(|v, event: &gpui::MouseMoveEvent, window, cx| {
                        if let Some(offset) = v.split_drag {
                            if event.pressed_button == Some(MouseButton::Left) {
                                v.inspector_width = inspector_width(
                                    window.viewport_size().width - event.position.x + offset,
                                    window,
                                );
                                cx.notify();
                            } else {
                                v.split_drag = None;
                            }
                        }
                    }))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|v, _, _, _| v.split_drag = None),
                    )
                    .on_mouse_up_out(
                        MouseButton::Left,
                        cx.listener(|v, _, _, _| v.split_drag = None),
                    )
                    .child(self.sidebar(workspace, cx))
                    .child(
                        column()
                            .flex_1()
                            .h_full()
                            .overflow_hidden()
                            .child(
                                row()
                                    .h(px(37.))
                                    .flex_none()
                                    .px_3()
                                    .justify_between()
                                    .bg(rgb(RAIL))
                                    .border_b_1()
                                    .border_color(rgb(BORDER))
                                    .child(
                                        div()
                                            .text_size(px(13.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(self.page.title()),
                                    )
                                    .when(self.page == Page::Graph, |header| {
                                        header.child(self.graph_toolbar(cx))
                                    }),
                            )
                            .child(
                                column()
                                    .id("content")
                                    .track_scroll(&self.scroll)
                                    .overflow_y_scroll()
                                    .flex_1()
                                    .min_h_0()
                                    .when(
                                        self.page != Page::Graph && self.page != Page::Library,
                                        |body| body.p_3().gap_3(),
                                    )
                                    .child(match self.page {
                                        Page::Graph => self.graph(workspace, cx),
                                        Page::Library => self.library(workspace, cx),
                                        Page::Review => self.review(workspace, cx),
                                        Page::Branches => self.branches(workspace, cx),
                                        Page::Query => self.query_page(cx),
                                        Page::Activity => self.activity_page(cx),
                                        Page::Settings => self.settings(workspace, cx),
                                    }),
                            ),
                    )
                    .when(inspector, |layout| {
                        layout
                            .child(
                                div()
                                    .id("resize-inspector")
                                    .h_full()
                                    .w(px(5.))
                                    .flex_none()
                                    .bg(rgb(BORDER))
                                    .border_l_1()
                                    .border_r_1()
                                    .border_color(rgb(BASE))
                                    .hover(|s| s.bg(rgb(ACCENT)))
                                    .focus(|s| s.bg(rgb(ACCENT)))
                                    .track_focus(&self.splitter_focus)
                                    .tab_index(0)
                                    .cursor(CursorStyle::ResizeLeftRight)
                                    .on_key_down(cx.listener(
                                        move |v, event: &gpui::KeyDownEvent, window, cx| {
                                            if !v.splitter_focus.is_focused(window) {
                                                return;
                                            }
                                            let change = match event.keystroke.key.as_str() {
                                                "left" => px(24.),
                                                "right" => px(-24.),
                                                _ => return,
                                            };
                                            v.inspector_width =
                                                inspector_width(width + change, window);
                                            cx.stop_propagation();
                                            cx.notify();
                                        },
                                    ))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(
                                            move |v, event: &gpui::MouseDownEvent, window, cx| {
                                                v.split_drag = Some(
                                                    width + event.position.x
                                                        - window.viewport_size().width,
                                                );
                                                cx.stop_propagation();
                                            },
                                        ),
                                    ),
                            )
                            .child(self.inspector(workspace, width, cx))
                    }),
            )
    }

    fn toolbar(&self, workspace: &Workspace, inspector: bool, cx: &Context<Self>) -> Div {
        row()
            .h(px(46.))
            .flex_none()
            .bg(rgb(RAIL))
            .border_b_1()
            .border_color(rgb(BORDER))
            .px_2()
            .gap_2()
            .child(
                button("open-project", "Open…", Button::Quiet)
                    .child(icon("folder", MUTED, 14.))
                    .on_click(cx.listener(|v, _, _, cx| v.pick_project(cx))),
            )
            .child(
                button("refresh", "Refresh", Button::Quiet)
                    .child(icon("refresh", MUTED, 14.))
                    .on_click(cx.listener(|v, _, _, cx| v.refresh(cx))),
            )
            .when(self.editable(), |bar| {
                bar.child(
                    button("update-project", "Update…", Button::Neutral)
                        .on_click(cx.listener(|v, _, w, cx| v.update_form(None, None, w, cx))),
                )
            })
            .when(!self.selection_history.is_empty(), |bar| {
                bar.child(
                    button("graph-back", "Back", Button::Quiet)
                        .child(icon("left", MUTED, 12.))
                        .on_click(cx.listener(|v, _, _, cx| v.go_back(cx))),
                )
            })
            .child(div().flex_1())
            .when(!workspace.bare, |bar| {
                bar.child(
                    button("global-search", "Find Evidence…", Button::Neutral)
                        .child(icon("search", MUTED, 13.))
                        .on_click(cx.listener(|v, _, w, cx| v.find(w, cx))),
                )
                .when(self.selected.is_some(), |bar| {
                    bar.child(
                        button("toggle-inspector", "Inspector", Button::Quiet)
                            .child(icon("inspector", if inspector { ACCENT } else { DIM }, 14.))
                            .when(inspector, |item| {
                                item.text_color(rgb(ACCENT)).bg(rgb(ACCENT_BG))
                            })
                            .on_click(cx.listener(|v, _, _, cx| v.toggle_inspector(cx))),
                    )
                })
            })
    }

    pub fn welcome(&self, cx: &Context<Self>) -> Div {
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .items_center()
            .justify_center()
            .px_5()
            .child(
                column()
                    .w(px(458.))
                    .gap_4()
                    .child(
                        row().gap_3().child(icon("graph", ACCENT, 25.)).child(
                            div()
                                .text_size(px(20.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child("Open an Evidence Project"),
                        ),
                    )
                    .child(
                        row()
                            .child(
                                button(
                                    "welcome-open",
                                    if self.loading {
                                        "Opening…"
                                    } else {
                                        "Open Project…"
                                    },
                                    Button::Primary,
                                )
                                .on_click(cx.listener(|v, _, _, cx| v.pick_project(cx))),
                            )
                            .child(
                                button("welcome-init", "Initialize…", Button::Neutral)
                                    .on_click(cx.listener(|v, _, w, cx| v.initialize_form(w, cx))),
                            )
                            .child(
                                button("welcome-clone", "Clone Peer…", Button::Neutral)
                                    .on_click(cx.listener(|v, _, w, cx| v.clone_form(w, cx))),
                            ),
                    )
                    .when(!self.recent.is_empty(), |body| {
                        body.child(column().child(eyebrow("Recent Projects").pb_2()).children(
                            self.recent.iter().map(|path| {
                                let path = path.clone();
                                button(
                                    gpui::SharedString::from(format!("recent:{}", path.display())),
                                    path.display().to_string(),
                                    Button::Quiet,
                                )
                                .justify_start()
                                .on_click(
                                    cx.listener(move |v, _, _, cx| v.open(path.clone(), false, cx)),
                                )
                            }),
                        ))
                    }),
            )
    }

    fn sidebar(&self, workspace: &Workspace, cx: &Context<Self>) -> impl IntoElement {
        let review_count = workspace.changed_count()
            + workspace.issues.len()
            + workspace.diagnostics.len()
            + workspace.pending;
        let nav = |page: Page| {
            let active = self.page == page;
            sidebar_row(page.icon(), active)
                .on_click(cx.listener(move |v, _, _, cx| v.navigate(page, cx)))
                .child(icon(page.icon(), if active { ACCENT } else { DIM }, 14.))
                .child(div().flex_1().truncate().child(page.title()))
                .when(page == Page::Review && review_count > 0, |item| {
                    item.child(eyebrow(review_count.to_string()).text_color(rgb(AMBER)))
                })
        };
        column()
            .id("project-sidebar")
            .w(px(188.))
            .flex_none()
            .h_full()
            .overflow_y_scroll()
            .bg(rgb(RAIL))
            .border_r_1()
            .border_color(rgb(BORDER))
            .px_2()
            .pb_2()
            .child(
                row()
                    .h(px(37.))
                    .flex_none()
                    .px_2()
                    .gap_2()
                    .child(icon("folder", DIM, 14.))
                    .child(
                        div()
                            .flex_1()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(workspace.name()),
                    ),
            )
            .when(!workspace.bare, |sidebar| {
                sidebar.child(sidebar_heading("WORKSPACE")).children(
                    Page::MAIN
                        .into_iter()
                        .filter(|page| *page != Page::Branches)
                        .map(nav),
                )
            })
            .child(sidebar_heading("BRANCHES"))
            .children(workspace.branches.iter().map(|branch| {
                let current = branch == &workspace.branch;
                let name = branch.clone();
                sidebar_row(gpui::SharedString::from(format!("branch:{branch}")), false)
                    .child(icon("branch", if current { MINT } else { DIM }, 14.))
                    .child(
                        div()
                            .flex_1()
                            .truncate()
                            .font_weight(if current {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .child(branch.clone()),
                    )
                    .when(current, |row| row.child(dot(MINT, 5.)))
                    .on_click(cx.listener(|v, _, _, cx| v.navigate(Page::Branches, cx)))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |v, e: &gpui::MouseDownEvent, w, cx| {
                            v.branch_menu(name.clone(), e.position, w, cx);
                        }),
                    )
            }))
            .child(sidebar_heading("PEERS"))
            .when(workspace.peers.is_empty(), |bar| {
                bar.child(subtext("No peers").px_2().pb_1())
            })
            .children(workspace.peers.iter().map(|(peer, _)| {
                let name = peer.clone();
                sidebar_row(gpui::SharedString::from(format!("peer:{peer}")), false)
                    .child(icon("folder", DIM, 14.))
                    .child(div().truncate().child(peer.clone()))
                    .on_click(cx.listener(|v, _, _, cx| v.navigate(Page::Branches, cx)))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |v, e: &gpui::MouseDownEvent, w, cx| {
                            v.peer_menu(name.clone(), e.position, w, cx);
                        }),
                    )
            }))
            .child(sidebar_heading("TOOLS"))
            .child(nav(Page::Branches))
            .children(Page::TOOLS.into_iter().map(nav))
    }

    fn library(&self, workspace: &Workspace, cx: &Context<Self>) -> Div {
        let results = self.search_results(workspace, self.library_filter, false, cx);
        let start = (self.library_page * 30).min(results.len().saturating_sub(1) / 30 * 30);
        let end = (start + 30).min(results.len());
        column()
            .child(column().p_2().child(self.search.clone()))
            .child(
                row().px_2().pb_2().flex_wrap().children(
                    [
                        (LibraryFilter::All, "All"),
                        (LibraryFilter::Review, "Needs attention"),
                        (LibraryFilter::Authored, "Editable"),
                        (LibraryFilter::Produced, "Produced"),
                    ]
                    .into_iter()
                    .map(|(filter, label)| {
                        let active = filter == self.library_filter;
                        button(
                            label,
                            label,
                            if active {
                                Button::Neutral
                            } else {
                                Button::Quiet
                            },
                        )
                        .when(active, |item| item.border_color(rgb(ACCENT)))
                        .on_click(cx.listener(move |view, _, _, cx| {
                            view.library_filter = filter;
                            view.library_page = 0;
                            cx.notify();
                        }))
                    }),
                ),
            )
            .child(
                row()
                    .justify_between()
                    .px_3()
                    .h(px(28.))
                    .bg(rgb(RAIL))
                    .border_b_1()
                    .border_color(rgb(BORDER))
                    .child(eyebrow(format!("{} subjects", results.len())))
                    .child(
                        row()
                            .when(start > 0, |bar| {
                                bar.child(
                                    button("library-prev", "Previous", Button::Quiet).on_click(
                                        cx.listener(move |view, _, _, cx| {
                                            view.library_page = start / 30 - 1;
                                            cx.notify();
                                        }),
                                    ),
                                )
                            })
                            .when(end < results.len(), |bar| {
                                bar.child(button("library-next", "Next", Button::Quiet).on_click(
                                    cx.listener(move |view, _, _, cx| {
                                        view.library_page = start / 30 + 1;
                                        view.scroll.set_offset(gpui::point(px(0.), px(0.)));
                                        cx.notify();
                                    }),
                                ))
                            }),
                    ),
            )
            .when(results.is_empty(), |body| {
                body.child(surface().child(subtext("No evidence matches the filters.")))
            })
            .child(
                row()
                    .h(px(25.))
                    .px_3()
                    .gap_2()
                    .bg(rgb(PANEL))
                    .border_b_1()
                    .border_color(rgb(BORDER))
                    .child(div().w(px(14.)).flex_none())
                    .child(eyebrow("Evidence").flex_1())
                    .child(eyebrow("Subject").flex_1())
                    .child(eyebrow("Status").w(px(92.)).flex_none()),
            )
            .children(
                results[start..end]
                    .iter()
                    .map(|record| self.library_row(record, false, cx)),
            )
    }

    pub fn search_results<'a>(
        &self,
        workspace: &'a Workspace,
        filter: LibraryFilter,
        find: bool,
        cx: &gpui::App,
    ) -> Vec<&'a Row> {
        let input = if find { &self.finder } else { &self.search }
            .read(cx)
            .value()
            .to_lowercase();
        let words = input.split_whitespace().collect::<Vec<_>>();
        let mut results = workspace
            .rows
            .values()
            .filter(|row| match filter {
                LibraryFilter::All => true,
                LibraryFilter::Review => row.health.is_some_and(|health| health != Currency::Ok),
                LibraryFilter::Produced => row.content == KnowledgeOrigin::Generated,
                LibraryFilter::Authored => row.content == KnowledgeOrigin::Written,
            })
            .filter(|row| {
                words.is_empty() || {
                    let haystack = format!(
                        "{} {} {} {}",
                        row.title,
                        row.id,
                        row.subject,
                        row.tags.join(" ")
                    )
                    .to_lowercase();
                    words.iter().all(|word| haystack.contains(word))
                }
            })
            .collect::<Vec<_>>();
        results.sort_by_key(|row| {
            let exact = row.id.eq_ignore_ascii_case(input.trim());
            (!exact, row.title.to_lowercase())
        });
        results
    }

    pub fn library_row(&self, entry: &Row, find: bool, cx: &Context<Self>) -> AnyElement {
        let id = entry.id.clone();
        let context_id = id.clone();
        let active = self.selected.as_ref() == Some(&id) && !find;
        let (label, color) = entry.health.map_or(("Pending", DIM), health);
        row()
            .id(gpui::SharedString::from(format!("result:{id}")))
            .h(px(34.))
            .flex_none()
            .px_3()
            .gap_2()
            .bg(rgb(if active { ACCENT_BG } else { BASE }))
            .border_b_1()
            .border_color(rgb(BORDER))
            .hover(|style| style.bg(rgb(HOVER)))
            .focus(|style| style.bg(rgb(ACCENT_BG)))
            .cursor_pointer()
            .tab_index(0)
            .on_click(cx.listener(move |v, _, w, cx| {
                if find {
                    v.dismiss(w, cx);
                    v.navigate(Page::Graph, cx);
                }
                v.select(id.clone(), Tab::Overview, cx);
            }))
            .when(!find, |item| {
                item.on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |v, e: &gpui::MouseDownEvent, w, cx| {
                        v.knowledge_menu(context_id.clone(), e.position, w, cx)
                    }),
                )
            })
            .child(icon("file", if active { ACCENT } else { DIM }, 14.))
            .child(
                div()
                    .flex_1()
                    .font_weight(FontWeight::MEDIUM)
                    .truncate()
                    .child(entry.title.clone()),
            )
            .child(code(entry.subject.clone()).flex_1().truncate())
            .child(
                row()
                    .gap_1()
                    .w(px(92.))
                    .flex_none()
                    .child(dot(color, 5.))
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(rgb(color))
                            .truncate()
                            .child(label),
                    ),
            )
            .into_any_element()
    }

    fn review(&self, workspace: &Workspace, cx: &Context<Self>) -> Div {
        let mut knowledge = workspace
            .rows
            .values()
            .filter(|row| row.health.is_some_and(|health| health != Currency::Ok))
            .collect::<Vec<_>>();
        knowledge.sort_by(|a, b| b.health.cmp(&a.health).then(a.title.cmp(&b.title)));
        column()
            .gap_4()
            .when(
                !workspace.review_complete && workspace.pending == 0,
                |body| {
                    body.child(surface().child(subtext(if self.reviewing {
                        "Checking freshness and validation…"
                    } else {
                        "Review is unavailable. Refresh the project to try again."
                    })))
                },
            )
            .when(workspace.pending != 0, |item| {
                item.child(
                    surface()
                        .child(format!("{} interrupted adoptions", workspace.pending))
                        .child(subtext(
                            "Update completes adoptions that were already committed.",
                        )),
                )
            })
            .when(
                workspace.review_complete
                    && workspace.issues.is_empty()
                    && workspace.diagnostics.is_empty()
                    && knowledge.is_empty()
                    && workspace.pending == 0,
                |body| {
                    body.child(
                        surface()
                            .child(row().child(dot(MINT, 8.)).child("Queue clear"))
                            .child(subtext(
                                "Evidence reports no freshness or workspace issues.",
                            )),
                    )
                },
            )
            .when(!workspace.issues.is_empty(), |body| {
                body.child(
                    column()
                        .gap_2()
                        .child(eyebrow(format!(
                            "RECORD STORE  /  {}",
                            workspace.issues.len()
                        )))
                        .children(workspace.issues.iter().enumerate().map(|(index, issue)| {
                            let id = issue.id.clone();
                            let history =
                                !workspace.rows.contains_key(&id) || issue.code == "conflict";
                            let context_id = id.clone();
                            surface()
                                .id(("issue", index))
                                .when(!context_id.is_empty(), |row| {
                                    row.on_mouse_down(
                                        MouseButton::Right,
                                        cx.listener(move |v, e: &gpui::MouseDownEvent, w, cx| {
                                            v.knowledge_menu(context_id.clone(), e.position, w, cx);
                                        }),
                                    )
                                })
                                .gap_2()
                                .child(row().child(chip(issue.code, AMBER)).child(code(id.clone())))
                                .child(subtext(issue.message.clone()))
                                .when(!id.is_empty(), |item| {
                                    item.child(
                                        row()
                                            .flex_wrap()
                                            .child(
                                                button(
                                                    ("issue-knowledge", index),
                                                    "Inspect",
                                                    Button::Neutral,
                                                )
                                                .on_click(cx.listener({
                                                    let id = id.clone();
                                                    move |view, _, _, cx| {
                                                        view.select(
                                                            id.clone(),
                                                            if history {
                                                                Tab::History
                                                            } else {
                                                                Tab::Overview
                                                            },
                                                            cx,
                                                        )
                                                    }
                                                })),
                                            )
                                            .when(
                                                issue.code == "conflict" && self.editable(),
                                                |tools| {
                                                    tools.child(
                                                        button(
                                                            ("resolve-issue", index),
                                                            "Resolve…",
                                                            Button::Primary,
                                                        )
                                                        .on_click(cx.listener(
                                                            move |view, _, window, cx| {
                                                                view.resolve_form(
                                                                    id.clone(),
                                                                    window,
                                                                    cx,
                                                                )
                                                            },
                                                        )),
                                                    )
                                                },
                                            ),
                                    )
                                })
                        })),
                )
            })
            .when(!workspace.diagnostics.is_empty(), |body| {
                body.child(
                    column()
                        .gap_2()
                        .child(eyebrow(format!(
                            "VALIDATION  /  {}",
                            workspace.diagnostics.len()
                        )))
                        .children(
                            workspace
                                .diagnostics
                                .iter()
                                .enumerate()
                                .map(|(index, diag)| {
                                    let path = diag.file.as_ref().map(|p| workspace.root.join(p));
                                    surface()
                                        .gap_1()
                                        .child(
                                            row()
                                                .child(chip(
                                                    diag.code,
                                                    if diag.is_error() { RED } else { AMBER },
                                                ))
                                                .child(
                                                    code(diag.file.as_ref().map_or_else(
                                                        String::new,
                                                        |file| {
                                                            format!(
                                                                "{}{}",
                                                                file.display(),
                                                                diag.line.map_or_else(
                                                                    String::new,
                                                                    |line| format!(
                                                                        " · line {line}"
                                                                    )
                                                                )
                                                            )
                                                        },
                                                    ))
                                                    .truncate(),
                                                ),
                                        )
                                        .child(subtext(diag.message.clone()))
                                        .when_some(path, |item, path| {
                                            item.child(
                                                row().child(
                                                    button(
                                                        ("diag-file", index),
                                                        "Open file",
                                                        Button::Quiet,
                                                    )
                                                    .on_click(move |_, _, cx| {
                                                        Self::edit_file(&path, cx)
                                                    }),
                                                ),
                                            )
                                        })
                                }),
                        ),
                )
            })
            .when(!knowledge.is_empty(), |body| {
                body.child(
                    column()
                        .gap_2()
                        .child(eyebrow(format!("FRESHNESS  /  {}", knowledge.len())))
                        .children(
                            knowledge
                                .into_iter()
                                .map(|knowledge| self.library_row(knowledge, false, cx)),
                        ),
                )
            })
    }

    fn branches(&self, workspace: &Workspace, cx: &Context<Self>) -> Div {
        column()
            .gap_3()
            .child(
                row()
                    .justify_between()
                    .child(
                        code(workspace.root.display().to_string())
                            .flex_1()
                            .truncate(),
                    )
                    .child(eyebrow(if workspace.bare {
                        "Bare peer"
                    } else {
                        "Working copy"
                    })),
            )
            .child(
                column()
                    .child(table_section("Branches").when(self.editable(), |header| {
                        header.child(
                            button("new-branch", "New Branch…", Button::Quiet)
                                .h(px(23.))
                                .on_click(cx.listener(|v, _, w, cx| v.branch_form(w, cx))),
                        )
                    }))
                    .children(workspace.branches.iter().map(|branch| {
                        let current = branch == &workspace.branch;
                        let name = branch.clone();
                        let context = branch.clone();
                        sidebar_row(
                            gpui::SharedString::from(format!("branch-table:{branch}")),
                            current,
                        )
                        .h(px(32.))
                        .rounded_none()
                        .border_b_1()
                        .border_color(rgb(BORDER))
                        .child(icon("branch", if current { MINT } else { DIM }, 14.))
                        .child(div().flex_1().truncate().child(branch.clone()))
                        .when(current, |item| {
                            item.child(eyebrow("Current").text_color(rgb(MINT)))
                        })
                        .on_click(cx.listener(move |v, e: &gpui::ClickEvent, w, cx| {
                            v.branch_menu(name.clone(), e.position(), w, cx);
                        }))
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |v, e: &gpui::MouseDownEvent, w, cx| {
                                v.branch_menu(context.clone(), e.position, w, cx);
                            }),
                        )
                    })),
            )
            .child(
                column()
                    .child(table_section("Peers").when(self.editable(), |header| {
                        header.child(
                            button("configure-peer", "Configure Peer…", Button::Quiet)
                                .h(px(23.))
                                .on_click(cx.listener(|v, _, w, cx| {
                                    v.config_form(Some("remote.origin.url"), w, cx)
                                })),
                        )
                    }))
                    .when_some(workspace.branch_peer.as_ref(), |body, peer| {
                        body.child(
                            subtext(format!("{} tracks {peer}", workspace.branch))
                                .px_2()
                                .py_1(),
                        )
                    })
                    .when(workspace.peers.is_empty(), |body| {
                        body.child(subtext("No peers configured").px_2().py_2())
                    })
                    .children(workspace.peers.iter().map(|(name, endpoint)| {
                        let peer = name.clone();
                        let context = name.clone();
                        sidebar_row(
                            gpui::SharedString::from(format!("peer-table:{name}")),
                            false,
                        )
                        .h(px(32.))
                        .rounded_none()
                        .border_b_1()
                        .border_color(rgb(BORDER))
                        .child(icon("folder", DIM, 14.))
                        .child(div().flex_1().truncate().child(name.clone()))
                        .child(code(endpoint.clone()).flex_1().truncate())
                        .on_click(cx.listener(move |v, e: &gpui::ClickEvent, w, cx| {
                            v.peer_menu(peer.clone(), e.position(), w, cx);
                        }))
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |v, e: &gpui::MouseDownEvent, w, cx| {
                                v.peer_menu(context.clone(), e.position, w, cx);
                            }),
                        )
                    })),
            )
    }

    fn query_page(&self, cx: &Context<Self>) -> Div {
        column()
            .gap_4()
            .child(
                surface()
                    .child(eyebrow("GQL QUERY"))
                    .child(self.query_input.clone())
                    .child(
                        row()
                            .justify_between()
                            .child(subtext(
                                "Example  MATCH (e:Evidence) RETURN e.id AS id LIMIT 20",
                            ))
                            .child(
                                button(
                                    "run-query",
                                    if self.query_busy {
                                        "Running…"
                                    } else {
                                        "Run query"
                                    },
                                    Button::Primary,
                                )
                                .on_click(cx.listener(|view, _, _, cx| view.query(cx))),
                            ),
                    ),
            )
            .when_some(self.query_result.as_ref(), |body, result| match result {
                Err(error) => body.child(
                    surface()
                        .child(chip("Query error", RED))
                        .child(subtext(format!("{error:#}"))),
                ),
                Ok(result) => {
                    let data = if let Some(table) = &result.result {
                        serde_json::json!({ "columns": table.columns, "rows": table.rows })
                    } else {
                        serde_json::json!({ "nodes": result.nodes, "edges": result.edges })
                    };
                    let raw = json(&data);
                    body.child(
                        surface()
                            .child(
                                row()
                                    .justify_between()
                                    .child(eyebrow(if result.result.is_some() {
                                        "QUERY RESULTS"
                                    } else {
                                        "MATCHED GRAPH"
                                    }))
                                    .child(
                                        button("copy-query", "Copy JSON", Button::Neutral)
                                            .on_click(move |_, _, cx| Self::copy(raw.clone(), cx)),
                                    ),
                            )
                            .children(
                                result
                                    .warnings
                                    .iter()
                                    .map(|warning| subtext(warning.clone()).text_color(rgb(AMBER))),
                            )
                            .when_some(result.result.as_ref(), |table_view, table| {
                                table_view.child(query_table(&table.columns, &table.rows))
                            })
                            .when(result.result.is_none(), |graph| {
                                graph
                                    .child(subtext(format!(
                                        "{} nodes · {} edges",
                                        result.nodes.len(),
                                        result.edges.len()
                                    )))
                                    .children(result.nodes.iter().take(100).map(|node| {
                                        code(format!("{}  {}", node.labels[0], node.id))
                                    }))
                            }),
                    )
                }
            })
    }

    fn activity_page(&self, cx: &Context<Self>) -> Div {
        column()
            .gap_3()
            .when(self.activity.is_empty(), |body| {
                body.child(surface().child(subtext(
                    "Updates, pins, synchronization, and other operations appear here.",
                )))
            })
            .children(self.activity.iter().enumerate().map(|(index, report)| {
                let title = report.title.clone();
                let summary = report.summary.clone();
                let body = preview_report(&report.detail);
                let error = report.attention;
                surface()
                    .child(
                        row()
                            .justify_between()
                            .child(
                                row()
                                    .child(dot(if error { AMBER } else { MINT }, 7.))
                                    .child(
                                        div()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(title.clone()),
                                    ),
                            )
                            .child(
                                button(("activity", index), "View report", Button::Neutral)
                                    .on_click(cx.listener(move |view, _, _, cx| {
                                        view.show_text(
                                            PanelText {
                                                title: title.clone(),
                                                subtitle: summary.clone(),
                                                text: body.clone(),
                                                error,
                                                actions: Vec::new(),
                                            },
                                            cx,
                                        )
                                    })),
                            ),
                    )
                    .child(subtext(report.summary.clone()))
            }))
    }

    fn settings(&self, workspace: &Workspace, cx: &Context<Self>) -> Div {
        column().gap_4()
            .when(!workspace.config_valid, |body| body.child(surface()
                .child(chip("Invalid configuration", RED))
                .child(subtext("Open the source file to fix validation errors, then refresh the project."))
                .child(row().child(button("settings-review", "View diagnostics", Button::Neutral)
                    .on_click(cx.listener(|view, _, _, cx| view.navigate(Page::Review, cx)))))))
            .child(surface().child(row().justify_between()
                .child(eyebrow("EFFECTIVE CONFIGURATION"))
                .when(self.editable(), |bar| bar.child(button("config-set", "Set value…", Button::Neutral)
                    .on_click(cx.listener(|view, _, window, cx| view.config_form(None, window, cx))))))
                .children(workspace.config.iter().enumerate().map(|(index, (key, value, origin))| {
                    let key_to_edit = key.clone();
                    column().gap_1().border_t_1().border_color(rgb(BORDER)).pt_2()
                        .child(row().justify_between().child(code(key.clone()))
                            .when(self.editable(), |bar| bar.child(button(("setting-edit", index), "Edit…", Button::Quiet)
                                .on_click(cx.listener(move |view, _, window, cx| {
                                    view.config_form(Some(&key_to_edit), window, cx);
                                })))))
                        .child(code(value.to_string()))
                        .child(subtext(origin.clone()))
                })))
            .child(surface().child(eyebrow("CONFIGURATION FILES"))
                .children(workspace.config_files.iter().enumerate().map(|(index, (layer, path))| {
                    let path = path.clone();
                    row().justify_between()
                        .child(column().gap_1()
                            .child(subtext(format!("{layer:?}"))).child(code(path.display().to_string())))
                        .when(path.is_file(), |bar| bar.child(button(("settings-file", index), "Open", Button::Neutral)
                            .on_click(move |_, _, cx| Self::edit_file(&path, cx))))
                })))
            .when(self.editable(), |body| body.child(surface()
                .child(eyebrow("MAINTENANCE"))
                .child(row().flex_wrap()
                    .child(button("verify-store", "Verify and clean store…", Button::Neutral)
                        .on_click(cx.listener(|view, _, window, cx| view.confirm(Operation::Gc, window, cx))))
                )))
    }

    pub fn status_bar(&self, cx: &Context<Self>) -> AnyElement {
        let (text, color) = if let Some(task) = &self.busy {
            (format!("{task}…"), BLUE)
        } else if self.loading {
            ("Reading project…".to_owned(), BLUE)
        } else if let Some((message, failure)) = &self.notice {
            (message.clone(), if *failure { RED } else { MINT })
        } else if self.reviewing {
            ("Checking freshness and validation…".into(), BLUE)
        } else if self.workspace.is_some() {
            ("Ready".into(), MINT)
        } else {
            ("No project open".into(), DIM)
        };
        row()
            .px_4()
            .h(px(28.))
            .flex_none()
            .bg(rgb(RAIL))
            .border_t_1()
            .border_color(rgb(BORDER))
            .child(dot(color, 6.))
            .child(
                div()
                    .id("status-message")
                    .flex_1()
                    .truncate()
                    .text_color(rgb(MUTED))
                    .text_size(px(11.))
                    .child(text)
                    .when_some(self.notice.clone(), |item, (message, error)| {
                        item.cursor_pointer()
                            .on_click(cx.listener(move |view, _, _, cx| {
                                view.show_text(
                                    PanelText {
                                        title: "Latest operation".into(),
                                        subtitle: String::new(),
                                        text: message.clone(),
                                        error,
                                        actions: Vec::new(),
                                    },
                                    cx,
                                );
                            }))
                    }),
            )
            .when_some(self.workspace.as_ref(), |bar, ws| {
                bar.child(
                    code(ws.root.display().to_string())
                        .max_w(px(440.))
                        .truncate(),
                )
            })
            .into_any_element()
    }

    pub fn open_first_search_result(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(workspace) = self.workspace.as_ref() else {
            return;
        };
        if let Some(id) = self
            .search_results(workspace, LibraryFilter::All, true, cx)
            .first()
            .map(|row| row.id.clone())
        {
            self.dismiss(window, cx);
            self.navigate(Page::Graph, cx);
            self.select(id, Tab::Overview, cx);
        }
    }
}

fn inspector_width(request: Pixels, window: &Window) -> Pixels {
    request.clamp(
        px(322.),
        (window.viewport_size().width - px(600.)).clamp(px(322.), px(720.)),
    )
}

fn table_section(title: &'static str) -> Div {
    row()
        .h(px(29.))
        .px_2()
        .gap_2()
        .bg(rgb(PANEL))
        .border_b_1()
        .border_color(rgb(BORDER))
        .child(eyebrow(title).flex_1())
}

fn sidebar_heading(title: &'static str) -> Div {
    eyebrow(title).px_2().pt_3().pb_1().flex_none()
}

fn sidebar_row(id: impl Into<gpui::ElementId>, active: bool) -> gpui::Stateful<Div> {
    row()
        .id(id)
        .h(px(27.))
        .flex_none()
        .gap_2()
        .px_2()
        .rounded(px(3.))
        .bg(rgb(if active { ACCENT_BG } else { RAIL }))
        .text_color(rgb(if active { TEXT } else { MUTED }))
        .hover(|s| s.bg(rgb(HOVER)))
        .focus(|s| s.bg(rgb(HOVER)))
        .tab_index(0)
        .cursor_pointer()
}

fn query_table(columns: &[String], rows: &[Vec<Value>]) -> Div {
    column()
        .gap_2()
        .child(
            row().children(
                columns
                    .iter()
                    .map(|label| eyebrow(label.clone()).flex_1().min_w_0().truncate()),
            ),
        )
        .children(rows.iter().take(100).map(|values| {
            row()
                .border_t_1()
                .border_color(rgb(BORDER))
                .pt_1()
                .children(values.iter().map(|value| {
                    let cell = value
                        .as_str()
                        .map_or_else(|| value.to_string(), str::to_owned);
                    code(cell).flex_1().min_w_0()
                }))
        }))
        .when(rows.is_empty(), |table| {
            table.child(subtext("No rows matched the query."))
        })
        .when(rows.len() > 100, |table| {
            table.child(subtext(format!(
                "Showing 100 of {} rows. Copy JSON for the full result.",
                rows.len()
            )))
        })
}

pub(crate) fn json(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string())
}

pub(crate) fn preview_report(detail: &ReportDetail) -> String {
    match detail {
        ReportDetail::None => "No additional report.".into(),
        ReportDetail::Update(update) => {
            let mut lines = Vec::new();
            for run in &update.runs {
                let state = run.status.map_or("planned", |s| s.as_str());
                let reasons = run
                    .reasons
                    .iter()
                    .map(|reason| reason.message.as_str())
                    .collect::<Vec<_>>();
                lines.push(format!(
                    "{} / {} · {state}\n  {}",
                    run.id,
                    run.command,
                    reasons.join("\n  ")
                ));
                if let Some(message) = &run.message {
                    lines.push(message.clone());
                }
            }
            if !update.affected.is_empty() {
                lines.push(format!("AFFECTED\n  {}", update.affected.join("\n  ")));
            }
            if !update.distributed.is_empty() {
                let notes = update
                    .distributed
                    .iter()
                    .map(|issue| format!("{}: {} ({})", issue.id, issue.message, issue.code))
                    .collect::<Vec<_>>();
                lines.push(format!("DISTRIBUTED\n  {}", notes.join("\n  ")));
            }
            if !update.restored.is_empty() {
                lines.push(format!("RESTORED\n  {}", update.restored.join("\n  ")));
            }
            if !update.skipped.is_empty() {
                let notes = update
                    .skipped
                    .iter()
                    .map(|item| format!("{}: {}", item.id, item.message))
                    .collect::<Vec<_>>();
                lines.push(format!("SKIPPED\n  {}", notes.join("\n  ")));
            }
            if !update.diagnostics.is_empty() {
                let notes = update
                    .diagnostics
                    .iter()
                    .map(|d| format!("[{}] {}", d.code, d.message))
                    .collect::<Vec<_>>();
                lines.push(format!("DIAGNOSTICS\n  {}", notes.join("\n  ")));
            }
            if lines.is_empty() || !update.dry_run {
                lines.push(pretty_json(update));
            }
            lines.join("\n\n")
        }
        ReportDetail::Pin(report) => pretty_json(report),
        ReportDetail::Sync(report) => pretty_json(report),
        ReportDetail::Gc(report) => pretty_json(report),
        ReportDetail::Removed(removed) => pretty_json(removed),
        ReportDetail::Issues(issues) => pretty_json(issues),
        ReportDetail::Assess(report) => pretty_json(report),
        ReportDetail::Path(path) => path.display().to_string(),
        ReportDetail::Version(Some(id)) => id.to_string(),
        ReportDetail::Version(None) => "No version recorded.".into(),
    }
}

fn pretty_json<T: serde::Serialize>(value: &T) -> String {
    serde_json::to_string_pretty(value).unwrap_or_else(|_| "{}".into())
}

pub(crate) fn absolute_input(value: &str) -> anyhow::Result<PathBuf> {
    let path = PathBuf::from(value.trim());
    anyhow::ensure!(path.is_absolute(), "Enter an absolute directory path.");
    Ok(path)
}
