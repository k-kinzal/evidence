use evidence_assess::{AssessmentFile, AssessmentOutcome, Assessments};
use std::collections::BTreeMap;
use std::path::Path;

use evidence_client::core::{
    PairView,
    distributed::{Difference, RecordKind},
    format::{Reference, Selector},
};
use gpui::{AnyElement, Context, Div, FontWeight, div, prelude::*, px, relative, rgb};

use crate::model::{self, Detail, Excerpt, Operation, Preview, Tab, Workspace};
use crate::screens::json;
use crate::theme::*;
use crate::workbench::{Page, PanelText, Workbench};

impl Workbench {
    pub fn inspector(&self, workspace: &Workspace, width: f32, cx: &Context<Self>) -> AnyElement {
        let Some(id) = self.selected.as_deref() else {
            return div().into_any_element();
        };
        let pair = workspace.rows.get(id);
        let title = pair.map_or_else(|| id.to_owned(), |row| row.title.clone());
        column()
            .w(px(width))
            .h_full()
            .flex_none()
            .min_h_0()
            .bg(rgb(RAIL))
            .border_l_1()
            .border_color(rgb(BORDER))
            .child(
                column()
                    .p_4()
                    .gap_2()
                    .flex_none()
                    .child(
                        row()
                            .justify_between()
                            .child(eyebrow("PAIR INSPECTOR"))
                            .child(button("copy-id", "Copy ID", Button::Quiet).on_click({
                                let id = id.to_owned();
                                move |_, _, cx| Self::copy(id.clone(), cx)
                            })),
                    )
                    .child(
                        div()
                            .text_size(px(20.))
                            .line_height(px(24.))
                            .font_weight(FontWeight::BOLD)
                            .child(title),
                    )
                    .child(code(id.to_owned()))
                    .child(
                        row()
                            .flex_wrap()
                            .when_some(pair, |bar, pair| {
                                let (label, color) = match &self.detail {
                                    Some(Ok(Detail::Pair { pair, .. })) => {
                                        health(pair.status.health)
                                    }
                                    _ => pair.health.map_or(("Pending", DIM), health),
                                };
                                bar.child(chip(label, color))
                                    .child(chip(pair.content.as_str(), ACCENT))
                            })
                            .when(pair.is_none(), |bar| {
                                bar.child(chip("No working definition", AMBER))
                            }),
                    ),
            )
            .child(
                row()
                    .gap_1()
                    .flex_wrap()
                    .px_3()
                    .pb_3()
                    .flex_none()
                    .children(Tab::ALL.into_iter().map(|tab| {
                        let active = self.tab == tab;
                        let id = id.to_owned();
                        button(
                            tab.label(),
                            tab.label(),
                            if active {
                                Button::Neutral
                            } else {
                                Button::Quiet
                            },
                        )
                        .h(px(26.))
                        .w(relative(0.32))
                        .px_1()
                        .when(active, |item| {
                            item.text_color(rgb(ACCENT)).border_color(rgb(ACCENT))
                        })
                        .on_click(
                            cx.listener(move |view, _, _, cx| view.select(id.clone(), tab, cx)),
                        )
                    })),
            )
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
                            button(
                                "all-branches",
                                if self.all_branches {
                                    "All branches"
                                } else {
                                    "Current branch"
                                },
                                Button::Neutral,
                            )
                            .on_click(cx.listener(|view, _, _, cx| {
                                view.all_branches = !view.all_branches;
                                view.clear_detail();
                                view.load_detail(cx);
                                cx.notify();
                            })),
                        )
                    })
                    .child(match self.detail.as_ref() {
                        None => subtext("Loading details…"),
                        Some(Err(error)) => surface()
                            .child(chip("Details unavailable", AMBER))
                            .child(subtext(format!("{error:#}"))),
                        Some(Ok(Detail::Pair {
                            pair,
                            cited_requirements,
                        })) => match self.tab {
                            Tab::Overview => self.pair_overview(pair, cx),
                            Tab::Claims => self.claims(pair, cited_requirements, cx),
                            _ => div(),
                        },
                        Some(Ok(Detail::Assessments { pair, file })) => {
                            self.assessments(pair, file, cx)
                        }
                        Some(Ok(Detail::Files {
                            subject_path,
                            definition_path,
                            subject,
                            definition,
                        })) => column()
                            .gap_3()
                            .child(self.file_card("Working subject", subject_path, subject, cx))
                            .child(self.file_card(
                                "Evidence definition",
                                definition_path,
                                definition,
                                cx,
                            )),
                        Some(Ok(Detail::History(history))) => self.history(id, history, cx),
                        Some(Ok(Detail::Coverage(report))) => self.coverage(report, cx),
                    }),
            )
            .into_any_element()
    }

    fn pair_overview(&self, pair: &PairView, cx: &Context<Self>) -> Div {
        let id = pair.id.clone();
        let definition = &pair.definition;
        let state = definition.state.as_ref();
        column()
            .gap_4()
            .when_some(definition.description.clone(), |body, description| {
                body.child(subtext(description))
            })
            .when(!definition.tags.is_empty(), |body| {
                body.child(
                    row()
                        .flex_wrap()
                        .children(definition.tags.iter().map(|tag| chip(tag.clone(), DIM))),
                )
            })
            .child(
                column()
                    .gap_2()
                    .child(eyebrow("SUBJECT"))
                    .child(code(pair.subject.clone())),
            )
            .child(
                column()
                    .gap_2()
                    .child(eyebrow("EVIDENCE DEFINITION"))
                    .child(code(pair.evid.clone())),
            )
            .when_some(pair.status.snapshot.clone(), |body, snapshot| {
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
                            .when_some(pending.replay.as_ref(), |card, replay| {
                                card.child(subtext(format!(
                                    "Replay requires {}",
                                    replay.inputs.join(", ")
                                )))
                            }),
                    )
                },
            )
            .when_some(
                state
                    .and_then(|state| state.content.as_ref())
                    .and_then(|content| content.storage),
                |body, storage| {
                    let (label, color) = match storage {
                        evidence_client::core::format::SnapshotStorage::Plain => {
                            ("Plain snapshot", MINT)
                        }
                        evidence_client::core::format::SnapshotStorage::Encrypted => {
                            ("Encrypted snapshot", ACCENT)
                        }
                    };
                    body.child(row().child(chip(label, color)))
                },
            )
            .when(pair.working_differs, |body| {
                body.child(
                    subtext("Working subject differs from the adopted snapshot.")
                        .text_color(rgb(AMBER)),
                )
            })
            .when(!pair.status.reasons.is_empty(), |body| {
                body.child(
                    surface()
                        .p_3()
                        .gap_2()
                        .child(eyebrow("NEEDS ATTENTION"))
                        .children(
                            pair.status
                                .reasons
                                .iter()
                                .map(|reason| subtext(reason.message.clone())),
                        ),
                )
            })
            .children(
                pair.status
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
            .when(!definition.productions.is_empty(), |body| {
                body.child(
                    column().gap_2().child(eyebrow("PRODUCTIONS")).children(
                        definition
                            .productions
                            .iter()
                            .enumerate()
                            .map(|(index, production)| {
                                let command =
                                    serde_json::to_string(&production.run).unwrap_or_default();
                                let state = pair
                                    .status
                                    .productions
                                    .iter()
                                    .find(|state| state.name == production.name);
                                surface()
                                    .p_3()
                                    .gap_2()
                                    .child(
                                        row()
                                            .flex_wrap()
                                            .child(
                                                div()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .child(production.name.clone()),
                                            )
                                            .when(production.is_acquisition(), |bar| {
                                                bar.child(chip("Acquisition", MINT))
                                            }),
                                    )
                                    .child(code(command))
                                    .when_some(production.interval.as_ref(), |card, interval| {
                                        card.child(subtext(format!("Interval {interval}")))
                                    })
                                    .when(!production.reconstruct.is_empty(), |card| {
                                        card.child(
                                            column()
                                                .gap_1()
                                                .child(eyebrow("RECONSTRUCTION COMMAND"))
                                                .child(code(
                                                    serde_json::to_string(&production.reconstruct)
                                                        .unwrap_or_default(),
                                                )),
                                        )
                                    })
                                    .when_some(state, |card, state| {
                                        card.when_some(state.succeeded_at, |item, at| {
                                            item.child(subtext(format!("Succeeded {at}")))
                                        })
                                        .when_some(state.failed_at, |item, at| {
                                            item.child(
                                                subtext(format!("Failed {at}"))
                                                    .text_color(rgb(RED)),
                                            )
                                        })
                                        .children(
                                            state
                                                .reasons
                                                .iter()
                                                .map(|reason| subtext(reason.message.clone())),
                                        )
                                    })
                                    .children(production.inputs.iter().enumerate().map(
                                        |(ref_index, input)| {
                                            self.reference_card(
                                                input,
                                                None,
                                                None,
                                                index * 1000 + ref_index,
                                                cx,
                                            )
                                        },
                                    ))
                            }),
                    ),
                )
            })
            .when(!definition.primary.is_empty(), |body| {
                body.child(
                    column().gap_2().child(eyebrow("PRIMARY RANGES")).children(
                        definition
                            .primary
                            .iter()
                            .enumerate()
                            .map(|(index, primary)| {
                                let selection = primary.select.clone();
                                let request = Excerpt {
                                    id: id.clone(),
                                    revision: None,
                                    path: None,
                                    select: Some(selection.clone()),
                                };
                                surface()
                                    .p_3()
                                    .gap_1()
                                    .child(code(selector(&selection)))
                                    .when_some(primary.note.clone(), |card, note| {
                                        card.child(subtext(note))
                                    })
                                    .child(
                                        button(("primary", index), "Read range", Button::Quiet)
                                            .on_click(cx.listener(move |view, _, _, cx| {
                                                view.show_excerpt(
                                                    request.clone(),
                                                    "Primary range".into(),
                                                    cx,
                                                )
                                            })),
                                    )
                            }),
                    ),
                )
            })
            .when_some(pair.membership.as_ref(), |body, membership| {
                body.child(
                    surface()
                        .p_3()
                        .child(eyebrow("LIST MEMBER"))
                        .child(subtext(format!(
                            "{} · {}",
                            membership.parent, membership.key
                        ))),
                )
            })
            .when(self.editable(), |body| {
                body.child(row().child(
                    button("remove-pair", "Remove definition…", Button::Danger).on_click(
                        cx.listener(move |view, _, window, cx| {
                            view.confirm(Operation::Remove(id.clone()), window, cx);
                        }),
                    ),
                ))
            })
    }

    fn claims(
        &self,
        pair: &PairView,
        cited_requirements: &BTreeMap<String, Vec<Option<String>>>,
        cx: &Context<Self>,
    ) -> Div {
        let id = pair.id.clone();
        column().gap_3()
            .when(self.editable(), |body| body.child(row().flex_wrap()
                .child(button("pin-all", "Pin pair…", Button::Primary)
                    .on_click(cx.listener({
                        let id = id.clone();
                        move |view, _, window, cx| view.pin_form(id.clone(), window, cx)
                    })))
                .when(!pair.status.claims.is_empty(), |bar| bar.child(button("assess-all", "Assess…", Button::Neutral)
                    .on_click(cx.listener({
                        let id = id.clone();
                        move |view, _, window, cx| view.assess_form(id.clone(), window, cx)
                    }))))))
            .when(pair.status.claims.is_empty(), |body| body.child(subtext(
                "This pair declares no claims. Primary ranges and production inputs are shown in Overview.")))
            .children(pair.status.claims.iter().enumerate().map(|(index, claim)| {
                let target = format!("{id}#{}", claim.id);
                let authored = claim.generated_by.is_none();
                let definition = pair.definition.claim(&claim.id).map(|(claim, _)| claim);
                let request = definition.map(|definition| Excerpt {
                    id: id.clone(), revision: None, path: None, select: Some(definition.select.clone()),
                });
                surface().p_3().gap_2()
                    .child(row().flex_wrap().child(div().font_weight(FontWeight::SEMIBOLD).child(claim.id.clone()))
                        .child(chip(claim.health.as_str(), claim_color(claim.health))))
                    .when_some(claim.generated_by.clone(), |card, name| card.child(subtext(format!("Generated by {name}"))))
                    .when_some(claim.note.clone(), |card, note| card.child(subtext(note)))
                    .when_some(definition, |card, definition| card.child(code(selector(&definition.select))))
                    .when_some(claim.lines, |card, (first, last)| card.child(subtext(format!("Subject lines {first}–{last}"))))
                    .when_some(claim.pinned_at, |card, time| card.child(subtext(format!(
                        "Pinned {time}{}", claim.pinned_by.as_ref().map_or_else(String::new, |by| format!(" · {by}"))
                    ))))
                    .children(claim.reasons.iter().map(|reason| subtext(reason.message.clone()).text_color(rgb(AMBER))))
                    .children(claim.notices.iter().map(|notice| subtext(notice.message.clone())))
                    .child(row().flex_wrap()
                        .when_some(request, |bar, request| bar.child(button(("claim-read", index), "Read claim", Button::Quiet)
                            .on_click(cx.listener(move |view, _, _, cx| view.show_excerpt(
                                request.clone(), "Claim selection".into(), cx)))))
                        .when(authored && self.editable(), |bar| bar.child(button(("pin-claim", index), "Pin claim…", Button::Neutral)
                            .on_click(cx.listener(move |view, _, window, cx| view.pin_form(target.clone(), window, cx))))))
                    .when_some(definition, |card, definition| card
                        .children(definition.evidence.iter().enumerate().map(|(ref_index, reference)| {
                            let pinned = pair.definition.state.as_ref()
                                .and_then(|state| state.pins.get(&claim.id))
                                .and_then(|pin| pin.evidence.iter().find(|item| item.key == reference.key()))
                                .map(|pin| pin.snapshot.to_string());
                            let requirement = cited_requirements.get(&claim.id)
                                .and_then(|requirements| requirements.get(ref_index))
                                .and_then(Option::as_deref);
                            self.reference_card(reference, pinned, requirement, index * 1000 + ref_index, cx)
                        })))
            }))
    }

    fn reference_card(
        &self,
        reference: &Reference,
        pinned: Option<String>,
        requirement: Option<&str>,
        index: usize,
        cx: &Context<Self>,
    ) -> Div {
        let id = reference.id().to_owned();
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
            .when_some(requirement, |card, requirement| {
                card.child(subtext(format!("Satisfies {requirement}")))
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
                            "Open",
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
                            "Reveal",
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
            .children(history.versions.iter().enumerate().map(|(index, entry)| {
                let version = entry.version.to_string();
                let hash = format!("{id}@{version}");
                let compare = entry
                    .record
                    .parents
                    .first()
                    .map(|parent| format!("{id}@{parent}"));
                let record = &entry.record;
                let attention = record.kind == RecordKind::Conflict;
                let kind = format!("{:?}", record.kind);
                let record_json = json(&serde_json::to_value(record).unwrap_or_default());
                surface()
                    .p_3()
                    .gap_2()
                    .child(
                        row()
                            .flex_wrap()
                            .child(chip(kind, if attention { RED } else { ACCENT }))
                            .child(code(entry.version.short())),
                    )
                    .child(subtext(format!(
                        "{}{}",
                        record.branch,
                        record
                            .at
                            .map_or_else(String::new, |time| format!(" · {time}"))
                    )))
                    .when_some(record.author.clone(), |item, author| {
                        item.child(subtext(author))
                    })
                    .when(record.deleted, |item| {
                        item.child(chip("Deleted definition", AMBER))
                    })
                    .when_some(record.local_only.clone(), |item, message| {
                        item.child(subtext(message).text_color(rgb(AMBER)))
                    })
                    .when(!record.parents.is_empty(), |item| {
                        item.child(code(format!(
                            "Parents {}",
                            record
                                .parents
                                .iter()
                                .map(|parent| parent.short())
                                .collect::<Vec<_>>()
                                .join(", ")
                        )))
                    })
                    .when(!entry.changes.is_empty(), |item| {
                        item.child(subtext(entry.changes.join(" · ")))
                    })
                    .child(
                        row()
                            .flex_wrap()
                            .child(button(("record", index), "Record", Button::Quiet).on_click(
                                cx.listener({
                                    let version = version.clone();
                                    move |view, _, _, cx| {
                                        view.show_text(
                                            PanelText {
                                                title: "Immutable record".into(),
                                                subtitle: version.clone(),
                                                text: record_json.clone(),
                                                error: false,
                                                actions: Vec::new(),
                                            },
                                            cx,
                                        )
                                    }
                                }),
                            ))
                            .when(compare.is_some() || attention, |bar| {
                                bar.child(
                                    button(
                                        ("parent-diff", index),
                                        if attention {
                                            "Conflict diff"
                                        } else {
                                            "Diff parent"
                                        },
                                        Button::Neutral,
                                    )
                                    .on_click(cx.listener(
                                        move |view, _, _, cx| {
                                            if attention {
                                                view.show_diff(hash.clone(), None, cx);
                                            } else if let Some(compare) = &compare {
                                                view.show_diff(
                                                    compare.clone(),
                                                    Some(hash.clone()),
                                                    cx,
                                                );
                                            }
                                        },
                                    )),
                                )
                            })
                            .when(self.editable() && !attention, |bar| {
                                bar.child(
                                    button(("revert", index), "Revert…", Button::Quiet).on_click(
                                        cx.listener({
                                            let id = id.to_owned();
                                            move |view, _, window, cx| {
                                                view.confirm(
                                                    Operation::Revert {
                                                        id: id.clone(),
                                                        version: version.clone(),
                                                    },
                                                    window,
                                                    cx,
                                                )
                                            }
                                        }),
                                    ),
                                )
                            }),
                    )
            }))
            .child(eyebrow("LOCAL RUNS & PINS"))
            .child(match &history.events {
                Ok(events) if events.is_empty() => subtext("No local run or pin events."),
                Ok(events) => column()
                    .gap_2()
                    .children(events.iter().rev().enumerate().map(|(index, event)| {
                        let data = json(&serde_json::to_value(event).unwrap_or_default());
                        surface()
                            .p_3()
                            .gap_1()
                            .child(
                                row()
                                    .child(chip(event.operation.clone(), ACCENT))
                                    .child(subtext(event.status.clone())),
                            )
                            .child(code(event.at.clone()))
                            .when_some(event.production.clone(), |card, name| {
                                card.child(subtext(name))
                            })
                            .when_some(event.message.clone(), |card, message| {
                                card.child(subtext(message))
                            })
                            .child(
                                button(("run-report", index), "Details", Button::Quiet).on_click(
                                    cx.listener(move |view, _, _, cx| {
                                        view.show_text(
                                            PanelText {
                                                title: "Run or pin event".into(),
                                                subtitle: String::new(),
                                                text: data.clone(),
                                                error: false,
                                                actions: Vec::new(),
                                            },
                                            cx,
                                        )
                                    }),
                                ),
                            )
                    })),
                Err(error) => subtext(format!("{error:#}")),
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
                            .child(meter("Matched or primary", report.ratio, MINT))
                            .child(meter("Matched claims", report.evidence_ratio, ACCENT))
                            .child(meter(
                                "Matched or primary, excluding broad claims",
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
                                        let unresolved = report
                                            .unresolved_primary
                                            .iter()
                                            .chain(&report.unresolved_scope)
                                            .cloned()
                                            .collect::<Vec<_>>()
                                            .join("\n");
                                        let counts = json(
                                            &serde_json::to_value(&report.counts)
                                                .unwrap_or_default(),
                                        );
                                        let body = format!("{counts}\n\n{lines}\n{unresolved}");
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
            .child(
                surface()
                    .p_3()
                    .gap_2()
                    .child(eyebrow("REQUIREMENTS"))
                    .child(match &coverage.requirements {
                        Err(error) => subtext(format!("{error:#}")),
                        Ok(report) if report.requirements.is_empty() => {
                            subtext("No requirements declared.")
                        }
                        Ok(report) => column()
                            .gap_2()
                            .child(meter("Matched", report.ratio, MINT))
                            .children(report.requirements.iter().enumerate().map(
                                |(index, requirement)| {
                                    column()
                                        .gap_1()
                                        .border_t_1()
                                        .border_color(rgb(BORDER))
                                        .pt_2()
                                        .child(
                                            row()
                                                .flex_wrap()
                                                .child(code(requirement.id.clone()))
                                                .child(chip(requirement.state.as_str(), AMBER)),
                                        )
                                        .when_some(requirement.note.clone(), |card, note| {
                                            card.child(subtext(note))
                                        })
                                        .children(requirement.claims.iter().enumerate().map(
                                            |(ref_index, claim)| {
                                                let target = claim.id.clone();
                                                button(
                                                    ("requirement", index * 1000 + ref_index),
                                                    format!(
                                                        "{}#{}{}",
                                                        claim.id,
                                                        claim.claim,
                                                        if claim.same_version {
                                                            ""
                                                        } else {
                                                            " · other version"
                                                        }
                                                    ),
                                                    Button::Quiet,
                                                )
                                                .overflow_hidden()
                                                .on_click(cx.listener(move |view, _, _, cx| {
                                                    view.select(target.clone(), Tab::Claims, cx);
                                                }))
                                            },
                                        ))
                                },
                            )),
                    }),
            )
    }

    fn assessments(
        &self,
        pair: &PairView,
        record: &anyhow::Result<Option<AssessmentFile>>,
        cx: &Context<Self>,
    ) -> Div {
        let file = record.as_ref().ok().and_then(Option::as_ref);
        column()
            .gap_3()
            .child(subtext(
                "Assessment records show what an evaluator was asked and how it answered.",
            ))
            .when(self.editable() && !pair.status.claims.is_empty(), |body| {
                body.child(
                    button("assess-citations", "Assess citations…", Button::Primary).on_click(
                        cx.listener({
                            let id = pair.id.clone();
                            move |view, _, window, cx| view.assess_form(id.clone(), window, cx)
                        }),
                    ),
                )
            })
            .when_some(record.as_ref().err(), |body, error| {
                body.child(subtext(error.to_string()).text_color(rgb(RED)))
            })
            .when(file.is_none_or(|file| file.runs.is_empty()), |body| {
                body.child(subtext("No assessment runs recorded."))
            })
            .children(
                file.into_iter()
                    .flat_map(|file| file.runs.iter().rev())
                    .enumerate()
                    .map(|(index, run)| {
                        let id = pair.id.clone();
                        let run_id = run.id;
                        surface()
                            .p_3()
                            .gap_2()
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(run.method.kind.clone()),
                            )
                            .child(subtext(format!("{} · {}", run.method.evaluator, run.at)))
                            .when_some(run.method.model.clone(), |item, model| {
                                item.child(code(model))
                            })
                            .child(
                                row()
                                    .child(chip(format!("{:?}", run.storage), ACCENT))
                                    .child(code(run.id.short())),
                            )
                            .children(run.results.iter().map(|result| {
                                let (message, color) = match &result.outcome {
                                    AssessmentOutcome::Assessed { value } => {
                                        (value.to_string(), MUTED)
                                    }
                                    AssessmentOutcome::Refused => ("Refused".into(), AMBER),
                                    AssessmentOutcome::Failed { error } => (error.clone(), RED),
                                };
                                column()
                                    .gap_1()
                                    .child(code(result.target.claim.clone()))
                                    .child(subtext(message).text_color(rgb(color)))
                            }))
                            .child(
                                row()
                                    .flex_wrap()
                                    .child(
                                        button(
                                            ("assess-run", index),
                                            "Read archive",
                                            Button::Quiet,
                                        )
                                        .on_click(
                                            cx.listener({
                                                let id = id.clone();
                                                move |view, _, _, cx| {
                                                    let id = id.clone();
                                                    view.fetch_text(
                                                        "Assessment archive".into(),
                                                        run_id.to_string(),
                                                        move |root| {
                                                            let project =
                                                                evidence_client::Client::new(root)
                                                                    .project()?;
                                                            let pair = project.find(&id)?;
                                                            let archive =
                                                                Assessments::new(&project)
                                                                    .archive(pair, run_id)?;
                                                            Ok(json(&serde_json::to_value(
                                                                archive,
                                                            )?))
                                                        },
                                                        cx,
                                                    );
                                                }
                                            }),
                                        ),
                                    )
                                    .when(self.editable(), |bar| {
                                        bar.child(
                                            button(
                                                ("replay-run", index),
                                                "Replay…",
                                                Button::Neutral,
                                            )
                                            .on_click(
                                                cx.listener(move |view, _, window, cx| {
                                                    view.confirm(
                                                        Operation::Replay {
                                                            target: id.clone(),
                                                            run: run_id,
                                                        },
                                                        window,
                                                        cx,
                                                    );
                                                }),
                                            ),
                                        )
                                    }),
                            )
                    }),
            )
    }
}

fn selector(selection: &Selector) -> String {
    serde_json::to_string(selection).unwrap_or_default()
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
