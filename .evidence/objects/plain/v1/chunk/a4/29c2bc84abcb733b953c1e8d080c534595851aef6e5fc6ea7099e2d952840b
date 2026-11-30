use std::path::PathBuf;

use evidence_client::core::{Health, format::ContentMode};
use gpui::{AnyElement, Context, Div, FontWeight, Window, div, prelude::*, px, rgb};
use serde_json::Value;

use crate::model::{Operation, Row, Tab, Workspace};
use crate::theme::*;
use crate::workbench::{LibraryFilter, Page, PanelText, Workbench};

impl Workbench {
    pub fn render_workspace(&self, window: &Window, cx: &Context<Self>) -> Div {
        let Some(workspace) = self.workspace.as_ref() else {
            return div();
        };
        let project_name = workspace.root.file_name().map_or_else(
            || workspace.root.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        let inspector_width = if window.viewport_size().width < px(1190.) {
            292.
        } else {
            346.
        };
        let description = match self.page {
            Page::Graph => "Trace what each piece of knowledge rests on and what a change reaches.",
            Page::Library => "Browse subjects and their evidence definitions.",
            Page::Review => {
                "Investigate freshness, unresolved definitions, and shared record conflicts."
            }
            Page::Branches => {
                "Switch worktrees, integrate recorded versions, and exchange records."
            }
            Page::Query => "Inspect the property graph with a read-only GQL query.",
            Page::Activity => "Review the results of actions from this session.",
            Page::Settings => "Inspect configuration and maintain the local store.",
        };
        column()
            .flex_1()
            .min_h_0()
            .child(
                row()
                    .h(px(63.))
                    .flex_none()
                    .bg(rgb(RAIL))
                    .border_b_1()
                    .border_color(rgb(BORDER))
                    .px_4()
                    .gap_3()
                    .child(
                        row()
                            .w(px(162.))
                            .flex_none()
                            .child(
                                div()
                                    .size(px(33.))
                                    .rounded(px(8.))
                                    .bg(rgb(ACCENT_BG))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(icon("graph", ACCENT, 20.)),
                            )
                            .child(
                                column()
                                    .gap_px()
                                    .child(
                                        div()
                                            .font_weight(FontWeight::BOLD)
                                            .text_size(px(15.))
                                            .child("Evidence"),
                                    )
                                    .child(eyebrow("WORKBENCH")),
                            ),
                    )
                    .child(
                        button("open-project", project_name, Button::Neutral)
                            .child(icon("folder", DIM, 13.))
                            .on_click(cx.listener(|view, _, _, cx| view.pick_project(cx))),
                    )
                    .child(
                        button("current-branch", workspace.branch.clone(), Button::Quiet)
                            .child(icon("branch", MINT, 13.))
                            .on_click(
                                cx.listener(|view, _, _, cx| view.navigate(Page::Branches, cx)),
                            ),
                    )
                    .child(div().flex_1())
                    .child(
                        button("global-search", "Find evidence", Button::Neutral)
                            .child(icon("search", DIM, 14.))
                            .child(eyebrow(if cfg!(target_os = "macos") {
                                "⌘ K"
                            } else {
                                "Ctrl K"
                            }))
                            .on_click(cx.listener(|view, _, window, cx| view.find(window, cx))),
                    )
                    .when(self.editable(), |bar| {
                        bar.child(
                            button("toolbar-update", "Update…", Button::Primary).on_click(
                                cx.listener(|view, _, window, cx| {
                                    view.update_form(None, None, window, cx)
                                }),
                            ),
                        )
                    }),
            )
            .child(
                row()
                    .gap_0()
                    .items_start()
                    .flex_1()
                    .min_h_0()
                    .child(self.sidebar(workspace, cx))
                    .child(
                        column().flex_1().h_full().overflow_hidden().child(
                            column()
                                .id("content")
                                .track_scroll(&self.scroll)
                                .overflow_y_scroll()
                                .flex_1()
                                .min_h_0()
                                .px_6()
                                .pt_6()
                                .pb_6()
                                .gap_5()
                                .child(
                                    row()
                                        .w_full()
                                        .justify_between()
                                        .items_start()
                                        .child(
                                            column()
                                                .flex_1()
                                                .gap_1()
                                                .child(
                                                    div()
                                                        .text_size(px(28.))
                                                        .font_weight(FontWeight::BOLD)
                                                        .line_height(px(34.))
                                                        .child(self.page.title()),
                                                )
                                                .child(subtext(description)),
                                        )
                                        .when(
                                            self.page.has_inspector() && self.selected.is_some(),
                                            |heading| {
                                                heading.child(
                                                    button(
                                                        "toggle-inspector",
                                                        if self.inspect {
                                                            "Hide details"
                                                        } else {
                                                            "Show details"
                                                        },
                                                        Button::Quiet,
                                                    )
                                                    .on_click(cx.listener(|view, _, _, cx| {
                                                        view.inspect = !view.inspect;
                                                        if view.inspect && view.detail.is_none() {
                                                            view.load_detail(cx);
                                                        }
                                                        cx.notify();
                                                    })),
                                                )
                                            },
                                        ),
                                )
                                .child(match self.page {
                                    Page::Graph => column()
                                        .gap_5()
                                        .child(self.metrics(workspace, cx))
                                        .child(self.graph(workspace, cx))
                                        .into_any_element(),
                                    Page::Library => self.library(workspace, cx).into_any_element(),
                                    Page::Review => self.review(workspace, cx).into_any_element(),
                                    Page::Branches => {
                                        self.branches(workspace, cx).into_any_element()
                                    }
                                    Page::Query => self.query_page(cx).into_any_element(),
                                    Page::Activity => self.activity_page(cx).into_any_element(),
                                    Page::Settings => {
                                        self.settings(workspace, cx).into_any_element()
                                    }
                                }),
                        ),
                    )
                    .when(
                        self.inspect && self.page.has_inspector() && self.selected.is_some(),
                        |layout| layout.child(self.inspector(workspace, inspector_width, cx)),
                    ),
            )
    }

    pub fn welcome(&self, cx: &Context<Self>) -> Div {
        div().flex_1().min_h_0().flex().items_center().justify_center().px_6()
            .child(column().max_w(px(580.)).w_full().gap_5()
                .child(div().size(px(57.)).rounded(px(13.)).bg(rgb(ACCENT_BG))
                    .flex().items_center().justify_center().child(icon("graph", ACCENT, 34.)))
                .child(column().gap_2()
                    .child(eyebrow("EVIDENCE WORKBENCH").text_color(rgb(ACCENT)))
                    .child(div().text_size(px(34.)).line_height(px(40.)).font_weight(FontWeight::BOLD)
                        .child("Open an Evidence project"))
                    .child(subtext("Inspect where knowledge came from, see what needs review, and trace the impact of a change.")))
                .child(row().flex_wrap()
                    .child(button("welcome-open", if self.loading { "Opening…" } else { "Open project…" }, Button::Primary)
                        .on_click(cx.listener(|view, _, _, cx| view.pick_project(cx))))
                    .child(button("welcome-init", "Initialize…", Button::Neutral)
                        .on_click(cx.listener(|view, _, window, cx| view.initialize_form(window, cx))))
                    .child(button("welcome-clone", "Clone peer…", Button::Neutral)
                        .on_click(cx.listener(|view, _, window, cx| view.clone_form(window, cx)))))
                .when(!self.recent.is_empty(), |body| body.child(column().gap_2()
                    .child(eyebrow("RECENT PROJECTS"))
                    .children(self.recent.iter().map(|path| {
                        let path = path.clone();
                        button(gpui::SharedString::from(format!("recent:{}", path.display())), path.display().to_string(), Button::Quiet)
                            .on_click(cx.listener(move |view, _, _, cx| view.open(path.clone(), false, cx)))
                    })))))
    }

    fn sidebar(&self, workspace: &Workspace, cx: &Context<Self>) -> Div {
        let needs_review = workspace.changed_count()
            + workspace.issues.len()
            + workspace.diagnostics.len()
            + workspace.pending;
        let nav = |page: Page| {
            let active = self.page == page;
            row()
                .id(page.icon())
                .px_2()
                .h(px(36.))
                .gap_2()
                .rounded(px(6.))
                .bg(rgb(if active { ACCENT_BG } else { RAIL }))
                .text_color(rgb(if active { ACCENT } else { MUTED }))
                .font_weight(if active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::NORMAL
                })
                .hover(|style| style.bg(rgb(HOVER)).text_color(rgb(TEXT)))
                .focus(|style| style.bg(rgb(HOVER)))
                .tab_index(0)
                .cursor_pointer()
                .on_click(cx.listener(move |view, _, _, cx| view.navigate(page, cx)))
                .child(icon(page.icon(), if active { ACCENT } else { DIM }, 16.))
                .child(div().flex_1().truncate().child(page.title()))
                .when(page == Page::Review && needs_review > 0, |item| {
                    item.child(chip(needs_review.to_string(), AMBER))
                })
        };
        column()
            .w(px(184.))
            .h_full()
            .flex_none()
            .bg(rgb(RAIL))
            .border_r_1()
            .border_color(rgb(BORDER))
            .p_3()
            .gap_5()
            .child(
                column()
                    .gap_1()
                    .child(eyebrow("WORKSPACE").px_2().pb_1())
                    .children(Page::MAIN.into_iter().map(nav)),
            )
            .child(
                column()
                    .gap_1()
                    .child(eyebrow("TOOLS").px_2().pb_1())
                    .children(Page::TOOLS.into_iter().map(nav)),
            )
            .child(div().flex_1())
            .child(
                column()
                    .gap_2()
                    .child(divide())
                    .when(self.editable() && !workspace.bare, |item| {
                        item.child(
                            button("sidebar-add", "+ Add evidence", Button::Quiet)
                                .justify_start()
                                .on_click(
                                    cx.listener(|view, _, window, cx| view.add_form(window, cx)),
                                ),
                        )
                    })
                    .child(
                        button("sidebar-refresh", "↻ Refresh view", Button::Quiet)
                            .justify_start()
                            .on_click(cx.listener(|view, _, _, cx| view.refresh(cx))),
                    ),
            )
    }

    fn metrics(&self, workspace: &Workspace, cx: &Context<Self>) -> Div {
        let total = workspace.rows.len();
        let changed = workspace.changed_count();
        let links = workspace
            .rows
            .values()
            .map(|row| row.edges.len())
            .sum::<usize>();
        div().flex().min_w_0().gap_3().children(
            [
                ("Evidence pairs", total, ACCENT, Some(Page::Library)),
                (
                    "Need attention",
                    changed,
                    if changed == 0 { MINT } else { AMBER },
                    Some(Page::Review),
                ),
                ("Dependency links", links, BLUE, None),
            ]
            .into_iter()
            .map(|(label, value, color, target)| {
                surface()
                    .id(label)
                    .flex_1()
                    .p_3()
                    .gap_1()
                    .when_some(target, |tile, page| {
                        tile.cursor_pointer()
                            .tab_index(0)
                            .focus(|style| style.border_color(rgb(ACCENT)))
                            .hover(|style| style.bg(rgb(HOVER)))
                            .on_click(cx.listener(move |view, _, _, cx| {
                                if page == Page::Library {
                                    view.library_filter = LibraryFilter::All;
                                }
                                view.navigate(page, cx);
                            }))
                    })
                    .child(row().gap_1().child(dot(color, 6.)).child(subtext(label)))
                    .child(
                        div()
                            .text_size(px(24.))
                            .line_height(px(28.))
                            .font_weight(FontWeight::BOLD)
                            .child(if label == "Need attention" && !workspace.review_complete {
                                "—".into()
                            } else {
                                value.to_string()
                            }),
                    )
            }),
        )
    }

    fn library(&self, workspace: &Workspace, cx: &Context<Self>) -> Div {
        let results = self.search_results(workspace, self.library_filter, false, cx);
        let start = (self.library_page * 30).min(results.len().saturating_sub(1) / 30 * 30);
        let end = (start + 30).min(results.len());
        column()
            .gap_3()
            .child(self.search.clone())
            .child(
                row().flex_wrap().children(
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
                    .child(eyebrow(format!("{} RESULTS", results.len())))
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
                LibraryFilter::Review => row.health.is_some_and(|health| health != Health::Ok),
                LibraryFilter::Produced => row.content == ContentMode::Produced,
                LibraryFilter::Authored => row.content == ContentMode::Editable,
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
        let active = self.selected.as_ref() == Some(&id);
        let (health_label, health_color) = entry.health.map_or(("Pending", DIM), health);
        row()
            .id(gpui::SharedString::from(format!("result:{id}")))
            .p_3()
            .gap_3()
            .rounded(px(7.))
            .bg(rgb(if active && !find { ACCENT_BG } else { PANEL }))
            .border_1()
            .border_color(rgb(if active && !find { ACCENT } else { BORDER }))
            .hover(|style| style.bg(rgb(HOVER)))
            .cursor_pointer()
            .focus(|style| style.border_color(rgb(ACCENT)))
            .tab_index(0)
            .on_click(cx.listener(move |view, _, window, cx| {
                if find {
                    view.dismiss(window, cx);
                    view.navigate(Page::Graph, cx);
                }
                view.select(id.clone(), Tab::Overview, cx);
            }))
            .child(icon("file", health_color, 15.))
            .child(
                column()
                    .flex_1()
                    .gap_px()
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .truncate()
                            .child(entry.title.clone()),
                    )
                    .child(code(entry.subject.clone()).truncate()),
            )
            .child(chip(health_label, health_color))
            .into_any_element()
    }

    fn review(&self, workspace: &Workspace, cx: &Context<Self>) -> Div {
        let mut pairs = workspace
            .rows
            .values()
            .filter(|row| row.health.is_some_and(|health| health != Health::Ok))
            .collect::<Vec<_>>();
        pairs.sort_by(|a, b| b.health.cmp(&a.health).then(a.title.cmp(&b.title)));
        column()
            .gap_4()
            .when(!workspace.review_complete, |body| {
                body.child(surface().child(subtext(if self.reviewing {
                    "Checking freshness and validation…"
                } else {
                    "Review is unavailable. Refresh the project to try again."
                })))
            })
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
                    && pairs.is_empty()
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
                            surface()
                                .gap_2()
                                .child(row().child(chip(issue.code, AMBER)).child(code(id.clone())))
                                .child(subtext(issue.message.clone()))
                                .when(!id.is_empty(), |item| {
                                    item.child(
                                        row()
                                            .flex_wrap()
                                            .child(
                                                button(
                                                    ("issue-pair", index),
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
            .when(!pairs.is_empty(), |body| {
                body.child(
                    column()
                        .gap_2()
                        .child(eyebrow(format!("PAIR FRESHNESS  /  {}", pairs.len())))
                        .children(
                            pairs
                                .into_iter()
                                .map(|pair| self.library_row(pair, false, cx)),
                        ),
                )
            })
    }

    fn branches(&self, workspace: &Workspace, cx: &Context<Self>) -> Div {
        column()
            .gap_5()
            .child(
                row()
                    .justify_between()
                    .flex_wrap()
                    .child(
                        row()
                            .child(chip(
                                if workspace.bare {
                                    "Bare peer"
                                } else {
                                    "Working copy"
                                },
                                ACCENT,
                            ))
                            .child(code(workspace.root.display().to_string()).truncate()),
                    )
                    .when(self.editable(), |item| {
                        item.child(
                            button("new-branch", "New branch…", Button::Primary).on_click(
                                cx.listener(|view, _, window, cx| view.branch_form(window, cx)),
                            ),
                        )
                    }),
            )
            .child(column().gap_2().child(eyebrow("BRANCHES")).children(
                workspace.branches.iter().map(|branch| {
                    let current = branch == &workspace.branch;
                    let action = |label: &'static str, op: Operation, kind| {
                        button(
                            gpui::SharedString::from(format!("{label}:{branch}")),
                            label,
                            kind,
                        )
                        .on_click(cx.listener(
                            move |view, _, window, cx| view.confirm(op.clone(), window, cx),
                        ))
                    };
                    surface()
                        .gap_2()
                        .child(
                            row()
                                .child(icon("branch", if current { MINT } else { DIM }, 17.))
                                .child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(branch.clone()),
                                )
                                .when(current, |item| item.child(chip("Current", MINT))),
                        )
                        .when(!current && self.editable(), |item| {
                            item.child(
                                row()
                                    .flex_wrap()
                                    .child(action(
                                        "Switch…",
                                        Operation::Switch(branch.clone()),
                                        Button::Neutral,
                                    ))
                                    .when(!workspace.bare, |bar| {
                                        bar.child(action(
                                            "Merge into current…",
                                            Operation::Merge(branch.clone()),
                                            Button::Neutral,
                                        ))
                                        .child(
                                            button(
                                                gpui::SharedString::from(format!("fetch:{branch}")),
                                                "Fetch branch…",
                                                Button::Neutral,
                                            )
                                            .on_click(
                                                cx.listener({
                                                    let branch = branch.clone();
                                                    move |view, _, window, cx| {
                                                        view.update_form(
                                                            None,
                                                            Some(branch.clone()),
                                                            window,
                                                            cx,
                                                        )
                                                    }
                                                }),
                                            ),
                                        )
                                    })
                                    .child(action(
                                        "Delete branch…",
                                        Operation::DeleteBranch(branch.clone()),
                                        Button::Danger,
                                    )),
                            )
                        })
                }),
            ))
            .child(
                column()
                    .gap_2()
                    .child(row().justify_between().child(eyebrow("PEERS")).when(
                        self.editable(),
                        |bar| {
                            bar.child(
                                button("peer-setting", "Configure peer…", Button::Neutral)
                                    .on_click(cx.listener(|view, _, window, cx| {
                                        view.config_form(Some("remote.origin.url"), window, cx)
                                    })),
                            )
                        },
                    ))
                    .when_some(workspace.branch_peer.as_ref(), |item, peer| {
                        item.child(subtext(format!("{} tracks {peer}", workspace.branch)))
                    })
                    .when(workspace.peers.is_empty(), |body| {
                        body.child(
                            surface().child(subtext("No peers configured for this project.")),
                        )
                    })
                    .children(workspace.peers.iter().map(|(name, endpoint)| {
                        let peer = name.clone();
                        surface()
                            .gap_2()
                            .child(
                                row()
                                    .justify_between()
                                    .child(
                                        div().font_weight(FontWeight::SEMIBOLD).child(name.clone()),
                                    )
                                    .when(self.editable(), |bar| {
                                        bar.child(
                                            button(
                                                gpui::SharedString::from(format!("push:{name}")),
                                                "Push…",
                                                Button::Neutral,
                                            )
                                            .on_click(
                                                cx.listener(move |view, _, window, cx| {
                                                    view.confirm(
                                                        Operation::Push(peer.clone()),
                                                        window,
                                                        cx,
                                                    );
                                                }),
                                            ),
                                        )
                                    }),
                            )
                            .child(code(endpoint.clone()))
                    })),
            )
            .child(
                row()
                    .flex_wrap()
                    .child(
                        button("branches-clone", "Clone another project…", Button::Neutral)
                            .on_click(
                                cx.listener(|view, _, window, cx| view.clone_form(window, cx)),
                            ),
                    )
                    .child(
                        button(
                            "branches-init",
                            "Initialize another project…",
                            Button::Quiet,
                        )
                        .on_click(
                            cx.listener(|view, _, window, cx| view.initialize_form(window, cx)),
                        ),
                    ),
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
                let body = preview_report(&report.data);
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
                    .child(button("migrate-assess", "Migrate assessment archives…", Button::Neutral)
                        .on_click(cx.listener(|view, _, window, cx| view.confirm(Operation::MigrateAssessments, window, cx)))))))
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
            .child(eyebrow("EXPERIMENTAL"))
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

pub(crate) fn preview_report(value: &Value) -> String {
    if value.is_null() {
        return "No additional report.".into();
    }
    let mut report = Vec::new();
    for run in value["runs"].as_array().into_iter().flatten() {
        let id = run["id"].as_str().unwrap_or_default();
        let production = run["production"].as_str().unwrap_or_default();
        let state = run["status"].as_str().unwrap_or("planned");
        let reasons = run["reasons"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|reason| reason["message"].as_str())
            .collect::<Vec<_>>();
        report.push(format!(
            "{id} / {production} · {state}\n  {}",
            reasons.join("\n  ")
        ));
        if let Some(message) = run["message"].as_str() {
            report.push(message.into());
        }
    }
    for key in [
        "affected",
        "distributed",
        "restored",
        "skipped",
        "schema_issues",
        "members",
    ] {
        if let Some(values) = value[key].as_array().filter(|items| !items.is_empty()) {
            let notes = values
                .iter()
                .map(|entry| {
                    entry
                        .as_str()
                        .map_or_else(|| entry.to_string(), str::to_owned)
                })
                .collect::<Vec<_>>()
                .join("\n  ");
            report.push(format!(
                "{}\n  {notes}",
                key.replace('_', " ").to_uppercase()
            ));
        }
    }
    if report.is_empty() || !value.get("dry_run").is_some_and(Value::is_boolean) {
        report.push(json(value));
    }
    report.join("\n\n")
}

pub(crate) fn absolute_input(value: &str) -> anyhow::Result<PathBuf> {
    let path = PathBuf::from(value.trim());
    anyhow::ensure!(path.is_absolute(), "Enter an absolute directory path.");
    Ok(path)
}
