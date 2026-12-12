use evidence_assess::{Assess, AssessReport, AssessRequest, AssessmentFile, DecisionStatus};
use std::collections::BTreeMap;
use std::path::Path;

use evidence_client::{
    Difference, KnowledgeView, ObjectId, RecordKind, Reference, Selector, SnapshotStorage,
};
use gpui::{
    AnyElement, Context, Div, FontWeight, MouseButton, Pixels, div, prelude::*, px, relative, rgb,
};

use crate::model::{self, Detail, Excerpt, Operation, Preview, Tab, Workspace};
use crate::screens::json;
use crate::theme::*;
use crate::workbench::{Page, PanelText, Workbench};

#[derive(Clone)]
pub(crate) struct Revision {
    pub id: String,
    pub version: ObjectId,
    pub parents: Vec<ObjectId>,
    pub conflict: bool,
    pub text: String,
}

impl Revision {
    pub fn reference(&self) -> String {
        format!("{}@{}", self.id, self.version)
    }
}

impl Workbench {
    pub fn inspector(
        &self,
        workspace: &Workspace,
        width: Pixels,
        cx: &Context<Self>,
    ) -> AnyElement {
        let Some(id) = self.selected.as_deref() else {
            return div().into_any_element();
        };
        let knowledge = workspace.rows.get(id);
        let title = knowledge.map_or_else(|| id.to_owned(), |row| row.title.clone());
        column()
            .w(width)
            .h_full()
            .flex_none()
            .min_h_0()
            .bg(rgb(RAIL))
            .child(
                column()
                    .p_3()
                    .gap_1()
                    .flex_none()
                    .child(
                        row()
                            .justify_between()
                            .items_start()
                            .child(
                                div()
                                    .flex_1()
                                    .text_size(px(15.))
                                    .line_height(px(19.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(title),
                            )
                            .child(
                                button("knowledge-actions", "⋯", Button::Quiet)
                                    .h(px(24.))
                                    .px_2()
                                    .on_click(cx.listener({
                                        let id = id.to_owned();
                                        move |v, e: &gpui::ClickEvent, w, cx| {
                                            v.knowledge_menu(id.clone(), e.position(), w, cx)
                                        }
                                    })),
                            ),
                    )
                    .child(code(id.to_owned()).w_full().overflow_hidden())
                    .child(
                        row()
                            .flex_wrap()
                            .when_some(knowledge, |bar, knowledge| {
                                let (label, color) = match &self.detail {
                                    Some(Ok(Detail::Knowledge { knowledge, .. })) => {
                                        health(knowledge.status.currency)
                                    }
                                    _ => knowledge.health.map_or(("Pending", DIM), health),
                                };
                                bar.child(chip(label, color))
                                    .child(chip(knowledge.content.as_str(), ACCENT))
                            })
                            .when(knowledge.is_none(), |bar| {
                                bar.child(chip("No working definition", AMBER))
                            }),
                    ),
            )
            .child(row().gap_0().px_1().flex_none().bg(rgb(PANEL)).children(
                Tab::ALL.into_iter().map(|tab| {
                    let active = self.tab == tab;
                    let id = id.to_owned();
                    let label = match tab {
                        Tab::Assessments => "Assess",
                        _ => tab.label(),
                    };
                    row()
                        .id(tab.label())
                        .h(px(29.))
                        .flex_1()
                        .justify_center()
                        .gap_0()
                        .border_b_2()
                        .border_color(rgb(if active { ACCENT } else { PANEL }))
                        .text_size(px(11.))
                        .text_color(rgb(if active { TEXT } else { MUTED }))
                        .hover(|s| s.bg(rgb(HOVER)))
                        .focus(|s| s.bg(rgb(HOVER)))
                        .tab_index(0)
                        .cursor_pointer()
                        .child(label)
                        .on_click(cx.listener(move |v, _, _, cx| v.select(id.clone(), tab, cx)))
                }),
            ))
            .child(divide())
            .child(
                column()
                    .id("inspector-scroll")
                    .track_scroll(&self.inspector_scroll)
                    .overflow_y_scroll()
                    .flex_1()
                    .min_h_0()
                    .p_4()
                    .gap_4()
                    .when(self.tab == Tab::History, |body| {
                        body.child(
                            row().child(
                                button(
                                    "all-branches",
                                    if self.all_branches {
                                        "All branches"
                                    } else {
                                        "Current branch"
                                    },
                                    Button::Neutral,
                                )
                                .on_click(cx.listener(
                                    |view, _, _, cx| {
                                        view.all_branches = !view.all_branches;
                                        view.clear_detail();
                                        view.load_detail(cx);
                                        cx.notify();
                                    },
                                )),
                            ),
                        )
                    })
                    .child(match self.detail.as_ref() {
                        None => subtext("Loading details…"),
                        Some(Err(error)) => surface()
                            .child(chip("Details unavailable", AMBER))
                            .child(subtext(format!("{error:#}"))),
                        Some(Ok(Detail::Knowledge {
                            knowledge,
                            description,
                            author,
                            tags,
                            resolved_targets,
                        })) => match self.tab {
                            Tab::Overview => self.knowledge_overview(
                                knowledge,
                                description.as_deref(),
                                author.as_deref(),
                                tags,
                                resolved_targets,
                                cx,
                            ),
                            Tab::Claims => self.claims(knowledge, cx),
                            _ => div(),
                        },
                        Some(Ok(Detail::Assessments { knowledge, file })) => {
                            self.assessments(knowledge, file, cx)
                        }
                        Some(Ok(Detail::Files {
                            subject_path,
                            source_path,
                            rendered,
                            subject,
                            definition,
                        })) => column()
                            .gap_3()
                            .child(self.file_card(
                                "Working subject",
                                subject_path,
                                subject,
                                false,
                                cx,
                            ))
                            .child(self.file_card(
                                if *rendered {
                                    "Rendered definition"
                                } else {
                                    "Evidence definition"
                                },
                                source_path,
                                definition,
                                *rendered,
                                cx,
                            )),
                        Some(Ok(Detail::History(history))) => self.history(id, history, cx),
                        Some(Ok(Detail::Coverage(report))) => self.coverage(report, cx),
                    }),
            )
            .into_any_element()
    }

    fn knowledge_overview(
        &self,
        knowledge: &KnowledgeView,
        description: Option<&str>,
        author: Option<&str>,
        tags: &[String],
        resolved_targets: &BTreeMap<String, String>,
        cx: &Context<Self>,
    ) -> Div {
        let id = knowledge.id.clone();
        let definition = &knowledge.definition;
        let state = knowledge.state.as_ref();
        column()
            .gap_4()
            .when_some(description, |body, description| {
                body.child(subtext(description.to_owned()))
            })
            .when_some(author, |body, author| {
                body.child(subtext(format!("Author {author}")))
            })
            .when(!tags.is_empty(), |body| {
                body.child(
                    row()
                        .flex_wrap()
                        .children(tags.iter().map(|tag| chip(tag.clone(), DIM))),
                )
            })
            .child(
                column()
                    .gap_2()
                    .child(eyebrow("SUBJECT"))
                    .child(code(knowledge.subject.clone())),
            )
            .child(
                column()
                    .gap_2()
                    .child(eyebrow("EVIDENCE DEFINITION"))
                    .child(code(knowledge.evid.clone())),
            )
            .when_some(knowledge.status.snapshot.clone(), |body, snapshot| {
                body.child(
                    column().gap_1().child(eyebrow("SNAPSHOT")).child(
                        row()
                            .child(code(snapshot.clone()).flex_1().truncate())
                            .child(
                                button("copy-snapshot", "Copy", Button::Quiet)
                                    .on_click(move |_, _, cx| Self::copy(snapshot.clone(), cx)),
                            ),
                    ),
                )
            })
            .when_some(
                state.and_then(|state| state.pending.as_ref()),
                |body, pending| {
                    body.child(
                        surface()
                            .p_3()
                            .gap_1()
                            .child(
                                row()
                                    .child(icon("lock", AMBER, 13.))
                                    .child(chip("Awaiting restoration", AMBER)),
                            )
                            .when_some(
                                match &pending.source {
                                    evidence_client::PendingSource::Confidential(replay) => {
                                        Some(replay)
                                    }
                                    evidence_client::PendingSource::Public { .. } => None,
                                },
                                |card, replay| {
                                    card.child(subtext(format!(
                                        "Replay requires {}",
                                        replay.inputs.join(", ")
                                    )))
                                },
                            ),
                    )
                },
            )
            .when_some(
                state
                    .and_then(|state| state.content.as_ref())
                    .map(|content| content.storage),
                |body, storage| {
                    let (label, color) = match storage {
                        SnapshotStorage::Plain => ("Plain snapshot", MINT),
                        SnapshotStorage::Encrypted => ("Encrypted snapshot", ACCENT),
                    };
                    body.child(row().child(chip(label, color)))
                },
            )
            .when(knowledge.working_differs, |body| {
                body.child(
                    subtext("Working subject differs from the adopted snapshot.")
                        .text_color(rgb(AMBER)),
                )
            })
            .when(!knowledge.status.reasons.is_empty(), |body| {
                body.child(
                    surface()
                        .p_3()
                        .gap_2()
                        .child(eyebrow("NEEDS ATTENTION"))
                        .children(
                            knowledge
                                .status
                                .reasons
                                .iter()
                                .map(|reason| subtext(reason.message.clone())),
                        ),
                )
            })
            .children(
                knowledge
                    .status
                    .notices
                    .iter()
                    .map(|notice| subtext(notice.message.clone())),
            )
            .child(
                row()
                    .flex_wrap()
                    .child(
                        button("view-graph", "Focus in graph", Button::Neutral)
                            .on_click(cx.listener(|view, _, _, cx| view.navigate(Page::Graph, cx))),
                    )
                    .child(
                        button("show-impact", "Trace impact", Button::Quiet).on_click(cx.listener(
                            {
                                let id = id.clone();
                                move |view, _, _, cx| view.show_impact(id.clone(), cx)
                            },
                        )),
                    )
                    .when(self.editable(), |tools| {
                        tools.child(button("update-one", "Update…", Button::Primary).on_click(
                            cx.listener({
                                let id = id.clone();
                                move |view, _, window, cx| {
                                    view.update_form(Some(id.clone()), None, window, cx)
                                }
                            }),
                        ))
                    }),
            )
            .when_some(
                definition.subject_producer(),
                |body, (entry, name, command)| {
                    let state = knowledge
                        .status
                        .commands
                        .iter()
                        .find(|state| state.name == name);
                    body.child(
                        column().gap_2().child(eyebrow("COMMAND")).child(
                            surface()
                                .p_3()
                                .gap_2()
                                .child(
                                    row()
                                        .flex_wrap()
                                        .child(
                                            div()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .child(name.to_owned()),
                                        )
                                        .when(
                                            command.is_some_and(|cmd| cmd.has_reproduce()),
                                            |bar| bar.child(chip("Reproducible", MINT)),
                                        ),
                                )
                                .when_some(entry.note.clone(), |card, note| {
                                    card.child(subtext(note))
                                })
                                .when(command.is_none(), |card| {
                                    card.child(
                                        subtext("Command definition missing.").text_color(rgb(RED)),
                                    )
                                })
                                .when_some(command, |card, command| {
                                    let argv =
                                        serde_json::to_string(&command.run).unwrap_or_default();
                                    card.child(code(argv))
                                        .when_some(command.interval(), |card, interval| {
                                            card.child(subtext(format!("Interval {interval}")))
                                        })
                                        .when_some(command.verify.as_ref(), |card, verify| {
                                            card.child(
                                                column()
                                                    .gap_1()
                                                    .child(eyebrow("VERIFY COMMAND"))
                                                    .child(code(
                                                        serde_json::to_string(&verify.run)
                                                            .unwrap_or_default(),
                                                    )),
                                            )
                                        })
                                        .when_some(
                                            command
                                                .reproduce
                                                .as_ref()
                                                .filter(|reproduce| !reproduce.run.is_empty()),
                                            |card, reproduce| {
                                                card.child(
                                                    column()
                                                        .gap_1()
                                                        .child(eyebrow("REPRODUCE COMMAND"))
                                                        .child(code(
                                                            serde_json::to_string(&reproduce.run)
                                                                .unwrap_or_default(),
                                                        )),
                                                )
                                            },
                                        )
                                })
                                .when_some(state, |card, state| {
                                    card.when_some(state.succeeded_at, |item, at| {
                                        item.child(subtext(format!("Succeeded {at}")))
                                    })
                                    .when_some(state.failed_at, |item, at| {
                                        item.child(
                                            subtext(format!("Failed {at}")).text_color(rgb(RED)),
                                        )
                                    })
                                    .children(
                                        state
                                            .reasons
                                            .iter()
                                            .map(|reason| subtext(reason.message.clone())),
                                    )
                                })
                                .children(entry.from.refs().into_iter().enumerate().map(
                                    |(ref_index, input)| {
                                        let target_id = resolved_targets
                                            .get(input.target())
                                            .map(String::as_str)
                                            .unwrap_or(input.target());
                                        self.reference_card(target_id, input, None, ref_index, cx)
                                    },
                                )),
                        ),
                    )
                },
            )
            .when(self.editable(), |body| {
                body.child(row().child(
                    button("remove-knowledge", "Remove definition…", Button::Danger).on_click(
                        cx.listener(move |view, _, window, cx| {
                            view.confirm(Operation::Remove(id.clone()), window, cx);
                        }),
                    ),
                ))
            })
    }

    fn claims(&self, knowledge: &KnowledgeView, cx: &Context<Self>) -> Div {
        let id = knowledge.id.clone();
        column()
            .gap_3()
            .when(self.editable(), |body| {
                body.child(
                    row()
                        .flex_wrap()
                        .child(
                            button("pin-all", "Pin evidence…", Button::Primary).on_click(
                                cx.listener({
                                    let id = id.clone();
                                    move |view, _, window, cx| view.pin_form(id.clone(), window, cx)
                                }),
                            ),
                        )
                        .when(!knowledge.status.claims.is_empty(), |bar| {
                            bar.child(button("assess-all", "Assess…", Button::Neutral).on_click(
                                cx.listener({
                                    let id = id.clone();
                                    move |view, _, window, cx| {
                                        view.assess_form(id.clone(), window, cx)
                                    }
                                }),
                            ))
                        }),
                )
            })
            .when(knowledge.status.claims.is_empty(), |body| {
                body.child(subtext(
                    "This evidence declares no claims. Command inputs are shown in Overview.",
                ))
            })
            .children(
                knowledge
                    .status
                    .claims
                    .iter()
                    .enumerate()
                    .map(|(index, claim)| {
                        let target = format!("{id}#{}", claim.id);
                        let definition = knowledge.definition.claim(&claim.id);
                        let request = definition.map(|definition| Excerpt {
                            id: id.clone(),
                            revision: None,
                            path: None,
                            select: definition.at.clone(),
                        });
                        surface()
                            .p_3()
                            .gap_2()
                            .child(
                                row()
                                    .flex_wrap()
                                    .child(
                                        div()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(claim.id.clone()),
                                    )
                                    .child(chip(claim.state.as_str(), claim_color(claim.state))),
                            )
                            .when_some(claim.note.clone(), |card, note| card.child(subtext(note)))
                            .when_some(definition, |card, definition| {
                                card.child(code(
                                    definition
                                        .at
                                        .as_ref()
                                        .map_or_else(|| "Whole subject".into(), selector),
                                ))
                            })
                            .when_some(claim.lines, |card, (first, last)| {
                                card.child(subtext(format!("Subject lines {first}–{last}")))
                            })
                            .when_some(claim.pinned_at, |card, time| {
                                card.child(subtext(format!(
                                    "Pinned {time}{}",
                                    claim
                                        .pinned_by
                                        .as_ref()
                                        .map_or_else(String::new, |by| format!(" · {by}"))
                                )))
                            })
                            .children(claim.reasons.iter().map(|reason| {
                                subtext(reason.message.clone()).text_color(rgb(AMBER))
                            }))
                            .children(
                                claim
                                    .notices
                                    .iter()
                                    .map(|notice| subtext(notice.message.clone())),
                            )
                            .child(
                                row()
                                    .flex_wrap()
                                    .when_some(request, |bar, request| {
                                        bar.child(
                                            button(
                                                ("claim-read", index),
                                                "Read claim",
                                                Button::Quiet,
                                            )
                                            .on_click(
                                                cx.listener(move |view, _, _, cx| {
                                                    view.show_excerpt(
                                                        request.clone(),
                                                        "Claim selection".into(),
                                                        cx,
                                                    )
                                                }),
                                            ),
                                        )
                                    })
                                    .when(self.editable(), |bar| {
                                        bar.child(
                                            button(
                                                ("pin-claim", index),
                                                "Pin claim…",
                                                Button::Neutral,
                                            )
                                            .on_click(
                                                cx.listener(move |view, _, window, cx| {
                                                    view.pin_form(target.clone(), window, cx)
                                                }),
                                            ),
                                        )
                                    }),
                            )
                            .children(claim.references.iter().enumerate().map(
                                |(ref_index, citation)| {
                                    let reference = &citation.reference;
                                    let pinned = citation.pinned_snapshot.map(|id| id.to_string());
                                    self.reference_card(
                                        &citation.id,
                                        reference,
                                        pinned,
                                        index * 1000 + ref_index,
                                        cx,
                                    )
                                },
                            ))
                    }),
            )
    }

    fn reference_card(
        &self,
        target_id: &str,
        reference: &Reference,
        pinned: Option<String>,
        index: usize,
        cx: &Context<Self>,
    ) -> Div {
        let id = target_id.to_owned();
        let request = Excerpt {
            id: id.clone(),
            revision: reference.revision().map(|revision| revision.to_string()),
            path: reference.path().map(str::to_owned),
            select: reference.selector().cloned(),
        };
        column()
            .gap_1()
            .border_t_1()
            .border_color(rgb(BORDER))
            .pt_2()
            .child(
                row()
                    .child(icon("graph", ACCENT, 12.))
                    .child(div().font_weight(FontWeight::MEDIUM).child(id.clone())),
            )
            .child(code(
                reference
                    .selector()
                    .map_or_else(|| "Whole subject".into(), selector),
            ))
            .when_some(reference.path(), |card, path| {
                card.child(code(path.to_owned()))
            })
            .when_some(request.revision.clone(), |card, revision| {
                card.child(code(format!("Fixed · {revision}")))
            })
            .when_some(pinned.clone(), |card, snapshot| {
                card.child(code(format!("Pinned · {snapshot}")))
            })
            .child(
                row()
                    .flex_wrap()
                    .child(
                        button(
                            ("read-ref", index),
                            if request.revision.is_some() {
                                "Read fixed"
                            } else {
                                "Read current"
                            },
                            Button::Quiet,
                        )
                        .on_click(cx.listener({
                            let request = request.clone();
                            move |view, _, _, cx| {
                                view.show_excerpt(request.clone(), "Citation / input".into(), cx)
                            }
                        })),
                    )
                    .when_some(
                        pinned.filter(|snapshot| request.revision.as_ref() != Some(snapshot)),
                        |bar, snapshot| {
                            let mut pinned_request = request;
                            pinned_request.revision = Some(snapshot);
                            bar.child(
                                button(("read-pin", index), "Read pinned", Button::Quiet).on_click(
                                    cx.listener(move |view, _, _, cx| {
                                        view.show_excerpt(
                                            pinned_request.clone(),
                                            "Pinned citation".into(),
                                            cx,
                                        )
                                    }),
                                ),
                            )
                        },
                    )
                    .child(
                        button(("focus-ref", index), "Focus source", Button::Quiet).on_click(
                            cx.listener(move |view, _, _, cx| {
                                view.navigate(Page::Graph, cx);
                                view.select(id.clone(), Tab::Overview, cx);
                            }),
                        ),
                    ),
            )
    }

    fn file_card(
        &self,
        title: &'static str,
        path: &Path,
        result: &anyhow::Result<Preview>,
        rendered: bool,
        cx: &Context<Self>,
    ) -> Div {
        let path = path.to_owned();
        surface()
            .p_3()
            .gap_2()
            .child(eyebrow(title.to_uppercase()))
            .child(code(path.display().to_string()))
            .child(
                row()
                    .flex_wrap()
                    .child(
                        button(
                            gpui::SharedString::from(format!("{title}:open")),
                            if rendered { "Open template" } else { "Open" },
                            Button::Neutral,
                        )
                        .on_click({
                            let path = path.clone();
                            move |_, _, cx| Self::edit_file(&path, cx)
                        }),
                    )
                    .child(
                        button(
                            gpui::SharedString::from(format!("{title}:reveal")),
                            if rendered {
                                "Reveal template"
                            } else {
                                "Reveal"
                            },
                            Button::Quiet,
                        )
                        .on_click(move |_, _, cx| cx.reveal_path(&path)),
                    ),
            )
            .child(match result {
                Err(error) => subtext(format!("{error:#}")),
                Ok(Preview::Text(text, truncated)) => column()
                    .gap_2()
                    .child(
                        button(
                            gpui::SharedString::from(format!("{title}:preview")),
                            "Read preview",
                            Button::Quiet,
                        )
                        .on_click(cx.listener({
                            let text = text.clone();
                            let truncated = *truncated;
                            move |view, _, _, cx| {
                                view.show_text(
                                    PanelText {
                                        title: title.into(),
                                        subtitle: if truncated {
                                            "First 64 KiB".into()
                                        } else {
                                            String::new()
                                        },
                                        text: text.clone(),
                                        error: false,
                                        actions: Vec::new(),
                                    },
                                    cx,
                                )
                            }
                        })),
                    )
                    .child(code(text.lines().take(10).collect::<Vec<_>>().join("\n"))),
                Ok(Preview::Directory(paths, truncated)) => column()
                    .gap_1()
                    .children(paths.iter().enumerate().map(|(index, path)| {
                        let path = path.clone();
                        let name = path
                            .file_name()
                            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
                        button((title, index), name, Button::Quiet)
                            .justify_start()
                            .overflow_hidden()
                            .on_click(move |_, _, cx| Self::edit_file(&path, cx))
                    }))
                    .when(*truncated, |item| {
                        item.child(subtext("Showing up to 250 entries."))
                    }),
            })
    }

    fn history(&self, id: &str, history: &model::History, cx: &Context<Self>) -> Div {
        column()
            .gap_3()
            .when(history.versions.is_empty(), |body| {
                body.child(subtext("No recorded versions on this selection."))
            })
            .when(!history.versions.is_empty(), |body| {
                body.child(
                    row()
                        .flex_wrap()
                        .child(
                            button("worktree-diff", "Diff working tree", Button::Neutral).on_click(
                                cx.listener({
                                    let id = id.to_owned();
                                    move |view, _, _, cx| view.show_diff(id.clone(), None, cx)
                                }),
                            ),
                        )
                        .child(
                            button("compare-versions", "Compare versions…", Button::Quiet)
                                .on_click(cx.listener({
                                    let id = id.to_owned();
                                    move |view, _, window, cx| {
                                        view.compare_form(id.clone(), window, cx)
                                    }
                                })),
                        ),
                )
            })
            .when(!history.versions.is_empty(), |body| {
                body.child(
                    column()
                        .border_t_1()
                        .border_color(rgb(BORDER))
                        .child(
                            row()
                                .h(px(25.))
                                .px_2()
                                .bg(rgb(CARD))
                                .child(eyebrow("Revision").w(px(78.)).flex_none())
                                .child(eyebrow("Operation / Branch").flex_1())
                                .child(eyebrow("Parents").w(px(48.)).flex_none()),
                        )
                        .children(history.versions.iter().enumerate().map(|(index, entry)| {
                            let record = &entry.record;
                            let revision = Revision {
                                id: id.to_owned(),
                                version: entry.version,
                                parents: record.parents.clone(),
                                conflict: record.kind == RecordKind::Conflict,
                                text: json(&serde_json::to_value(record).unwrap_or_default()),
                            };
                            let context = revision.clone();
                            row()
                                .id(("revision", index))
                                .h(px(39.))
                                .px_2()
                                .flex_none()
                                .gap_2()
                                .border_b_1()
                                .border_color(rgb(BORDER))
                                .bg(rgb(if index.is_multiple_of(2) { PANEL } else { RAIL }))
                                .hover(|s| s.bg(rgb(HOVER)))
                                .focus(|s| s.bg(rgb(ACCENT_BG)))
                                .tab_index(0)
                                .cursor_pointer()
                                .on_click(cx.listener(move |v, _, _, cx| {
                                    v.show_text(
                                        PanelText {
                                            title: "Immutable record".into(),
                                            subtitle: revision.version.to_string(),
                                            text: revision.text.clone(),
                                            error: false,
                                            actions: Vec::new(),
                                        },
                                        cx,
                                    )
                                }))
                                .on_mouse_down(
                                    MouseButton::Right,
                                    cx.listener(move |v, e: &gpui::MouseDownEvent, w, cx| {
                                        v.revision_menu(&context, e.position, w, cx)
                                    }),
                                )
                                .child(
                                    code(entry.version.short())
                                        .w(px(78.))
                                        .flex_none()
                                        .text_color(rgb(ACCENT))
                                        .truncate(),
                                )
                                .child(
                                    column()
                                        .flex_1()
                                        .child(
                                            div()
                                                .truncate()
                                                .text_color(rgb(
                                                    if record.kind == RecordKind::Conflict {
                                                        RED
                                                    } else {
                                                        TEXT
                                                    },
                                                ))
                                                .child(format!(
                                                    "{:?} · {}",
                                                    record.kind, record.branch
                                                )),
                                        )
                                        .when_some(record.at, |row, time| {
                                            row.child(eyebrow(time.to_string()).truncate())
                                        }),
                                )
                                .child(
                                    code(record.parents.len().to_string())
                                        .w(px(48.))
                                        .flex_none(),
                                )
                        })),
                )
            })
    }

    pub fn show_diff(&mut self, left: String, right: Option<String>, cx: &mut Context<Self>) {
        let subtitle = right
            .as_ref()
            .map_or_else(|| left.clone(), |right| format!("{left}  →  {right}"));
        self.fetch_text(
            "Evidence diff".into(),
            subtitle,
            move |root| Ok(format_diff(&model::diff(&root, &left, right.as_deref())?)),
            cx,
        );
    }

    fn coverage(&self, coverage: &model::Coverage, cx: &Context<Self>) -> Div {
        column()
            .gap_3()
            .child(
                surface()
                    .p_3()
                    .gap_2()
                    .child(eyebrow("SUBJECT COVERAGE"))
                    .child(match &coverage.subject {
                        Err(error) => subtext(format!("{error:#}")),
                        Ok(report) => column()
                            .gap_2()
                            .child(meter("Matched claims", report.ratio, MINT))
                            .child(meter(
                                "Matched, excluding broad claims",
                                report.narrow_ratio,
                                BLUE,
                            ))
                            .child(code(format!("Snapshot {}", report.snapshot)))
                            .when(report.working_differs, |item| {
                                item.child(
                                    subtext("Working subject differs from this snapshot.")
                                        .text_color(rgb(AMBER)),
                                )
                            })
                            .child(subtext(format!(
                                "{} broad ranges flagged",
                                report.broad.len()
                            )))
                            .child(
                                button("coverage-lines", "Inspect line ranges", Button::Neutral)
                                    .on_click(cx.listener({
                                        let lines = report
                                            .segments
                                            .iter()
                                            .map(|segment| {
                                                format!(
                                                    "{}–{}  {}",
                                                    segment.start,
                                                    segment.end,
                                                    segment.status.as_str()
                                                )
                                            })
                                            .collect::<Vec<_>>()
                                            .join("\n");
                                        let counts = json(
                                            &serde_json::to_value(&report.counts)
                                                .unwrap_or_default(),
                                        );
                                        let body = format!("{counts}\n\n{lines}");
                                        move |view, _, _, cx| {
                                            view.show_text(
                                                PanelText {
                                                    title: "Line coverage".into(),
                                                    subtitle: "Subject snapshot".into(),
                                                    text: body.clone(),
                                                    error: false,
                                                    actions: Vec::new(),
                                                },
                                                cx,
                                            )
                                        }
                                    })),
                            ),
                    }),
            )
            .child(
                surface()
                    .p_3()
                    .gap_2()
                    .child(eyebrow("USAGE BY OTHER CLAIMS"))
                    .child(match &coverage.usage {
                        Err(error) => subtext(format!("{error:#}")),
                        Ok(report) => column()
                            .gap_2()
                            .child(meter("Cited", report.ratio, ACCENT))
                            .child(meter("Cited by matched claims", report.matched_ratio, MINT))
                            .child(meter(
                                "Cited excluding broad references",
                                report.narrow_ratio,
                                BLUE,
                            ))
                            .child(subtext(format!(
                                "{} files counted · {} skipped",
                                report.files.len(),
                                report.skipped.len()
                            )))
                            .child(
                                button("usage-report", "Inspect usage", Button::Neutral).on_click(
                                    cx.listener({
                                        let data =
                                            json(&serde_json::to_value(report).unwrap_or_default());
                                        move |view, _, _, cx| {
                                            view.show_text(
                                                PanelText {
                                                    title: "Usage coverage".into(),
                                                    subtitle: "Citation selections".into(),
                                                    text: data.clone(),
                                                    error: false,
                                                    actions: Vec::new(),
                                                },
                                                cx,
                                            )
                                        }
                                    }),
                                ),
                            ),
                    }),
            )
    }

    fn assessments(
        &self,
        knowledge: &KnowledgeView,
        record: &anyhow::Result<Option<AssessmentFile>>,
        cx: &Context<Self>,
    ) -> Div {
        let file = record.as_ref().ok().and_then(Option::as_ref);
        let id = knowledge.id.clone();
        column()
            .gap_3()
            .child(subtext(
                "Assessment reports (.asse) record what was evaluated and the minimal specification required for external re-examination.",
            ))
            .when(self.editable(), |body| {
                body.child(
                    button("assess-citations", "Verify & record…", Button::Primary).on_click(
                        cx.listener({
                            let id = id.clone();
                            move |view, _, window, cx| view.assess_form(id.clone(), window, cx)
                        }),
                    ),
                )
            })
            .when_some(record.as_ref().err(), |body, error| {
                body.child(subtext(error.to_string()).text_color(rgb(RED)))
            })
            .when(file.is_none(), |body| {
                body.child(subtext("No .asse evaluation report recorded."))
            })
            .when_some(file, |body, file| {
                let current_snap = knowledge.status.snapshot.as_deref();
                let snap_matches = current_snap == Some(&file.snapshot.to_string());
                let (state_label, state_color) = if snap_matches {
                    ("Snapshot matches", MINT)
                } else {
                    ("Snapshot changed", AMBER)
                };
                body.child(
                    surface()
                        .p_3()
                        .gap_2()
                        .child(
                            row()
                                .child(chip(state_label, state_color))
                                .child(code(file.snapshot.short())),
                        )
                        .when(!file.has_observations(), |card| {
                            card.child(subtext("No checks performed"))
                        })
                        .when_some(file.coverage.as_ref(), |card, cov| {
                            card.child(subtext(format!(
                                "Coverage: {:.1}% backed ({:.1}% narrow, {} broad)",
                                cov.ratio() * 100.0,
                                cov.narrow_ratio() * 100.0,
                                cov.broad.len()
                            )))
                        })
                        .child(
                            row().child(
                                button("read-asse", "Read .asse", Button::Quiet).on_click(
                                    cx.listener({
                                        let id = id.clone();
                                        let snapshot = file.snapshot.to_string();
                                        move |view, _, _, cx| {
                                            let id = id.clone();
                                            view.fetch_text(
                                                "Assessment report (.asse)".into(),
                                                snapshot.clone(),
                                                move |root| {
                                                    let mut client =
                                                        evidence_client::Client::new(root);
                                                    let assess = client.register(Assess::default());
                                                    let AssessReport::Report(Some(report)) = client
                                                        .call(
                                                            assess,
                                                            AssessRequest::ReadReport {
                                                                target: id.clone(),
                                                            },
                                                        )?
                                                    else {
                                                        anyhow::bail!("No .asse file for {id}");
                                                    };
                                                    Ok(report.to_toml()?)
                                                },
                                                cx,
                                            );
                                        }
                                    }),
                                ),
                            ),
                        ),
                )
                .children(file.decision.iter().map(|dec| {
                    surface()
                        .p_3()
                        .gap_2()
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(dec.kind.clone()),
                        )
                        .child(subtext(format!("{} · {}", dec.provider, dec.timestamp)))
                        .child(code(dec.model.clone()))
                        .children(dec.evidence.iter().map(|entry| {
                            let (message, color) = match (entry.status, entry.label, entry.probabilities) {
                                (DecisionStatus::Assessed, Some(label), Some(probs)) => (
                                    format!("{label} · P(supported)={}", probs.supported),
                                    MUTED,
                                ),
                                _ => ("Refused".into(), AMBER),
                            };
                            column()
                                .gap_1()
                                .child(code(entry.key()))
                                .child(subtext(message).text_color(rgb(color)))
                        }))
                }))
            })
    }
}

fn selector(selection: &Selector) -> String {
    selection.to_string()
}

fn meter(label: &'static str, value: f64, color: u32) -> Div {
    column()
        .gap_1()
        .child(
            row()
                .justify_between()
                .child(subtext(label))
                .child(code(format!("{:.0}%", value * 100.))),
        )
        .child(
            div()
                .h(px(5.))
                .rounded_full()
                .bg(rgb(BORDER))
                .overflow_hidden()
                .child(
                    div()
                        .h_full()
                        .w(relative(value.clamp(0., 1.) as f32))
                        .bg(rgb(color)),
                ),
        )
}

fn format_diff(diff: &Difference) -> String {
    let mut output = Vec::new();
    if !diff.changes.is_empty() {
        output.push(format!("CHANGED  {}", diff.changes.join(" · ")));
    }
    if !diff.definition.is_empty() {
        output.push(format!("DEFINITION\n{}", diff.definition.join("\n")));
    }
    if let Some(subject) = &diff.subject {
        output.push(format!("SUBJECT\n{subject}"));
    }
    if !diff.claims.is_empty() {
        output.push(format!("CLAIMS\n{}", diff.claims.join("\n")));
    }
    if output.is_empty() {
        return "No differences.".into();
    }
    output.join("\n\n")
}
