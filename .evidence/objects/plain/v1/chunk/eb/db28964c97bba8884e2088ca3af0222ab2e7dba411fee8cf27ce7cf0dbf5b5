use std::path::PathBuf;

use anyhow::{Context as _, Result, bail, ensure};
use evidence_assess::{Assess, Provider};
use evidence_client::core::{AddOptions, Layer, Template};
use gpui::{
    AnyElement, Context, Focusable, FontWeight, Window, div, point, prelude::*, px, relative, rgb,
    rgba,
};

use crate::input::TextInput;
use crate::model::Operation;
use crate::screens::absolute_input;
use crate::theme::*;
use crate::workbench::{Field, Form, LibraryFilter, Modal, Workbench};

struct FormSpec<'a> {
    title: &'static str,
    subtitle: String,
    submit: &'static str,
    fields: &'a [(&'static str, &'static str, &'a str)],
    checks: Vec<(&'static str, bool)>,
    preview: bool,
    danger: bool,
}

impl Workbench {
    pub fn render_modal(&self, cx: &Context<Self>) -> AnyElement {
        let (title, subtitle, content, footer) = match self.modal.as_ref() {
            None => return div().into_any_element(),
            Some(Modal::Find) => {
                let results = self.workspace.as_ref().map_or_else(Vec::new, |workspace| {
                    self.search_results(workspace, LibraryFilter::All, true, cx)
                });
                (
                    "Find evidence".into(),
                    "Search the open project by title, ID, path, or tag.".into(),
                    column()
                        .gap_2()
                        .child(self.finder.clone())
                        .child(eyebrow(format!("{} RESULTS", results.len())))
                        .when(results.is_empty(), |item| {
                            item.child(subtext("No matches."))
                        })
                        .children(
                            results
                                .iter()
                                .take(24)
                                .map(|entry| self.library_row(entry, true, cx)),
                        )
                        .when(results.len() > 24, |item| {
                            item.child(subtext("Type to narrow the results."))
                        }),
                    row()
                        .justify_between()
                        .child(eyebrow("ENTER TO OPEN THE FIRST RESULT"))
                        .when(
                            results.is_empty() && !self.finder.read(cx).value().trim().is_empty(),
                            |bar| {
                                bar.child(
                                    button(
                                        "lookup-history",
                                        "Look up historical ID",
                                        Button::Neutral,
                                    )
                                    .on_click(cx.listener(
                                        |view, _, window, cx| {
                                            let id = view.finder.read(cx).value().trim().to_owned();
                                            view.dismiss(window, cx);
                                            view.navigate(crate::workbench::Page::Graph, cx);
                                            view.select(id, crate::model::Tab::History, cx);
                                        },
                                    )),
                                )
                            },
                        ),
                )
            }
            Some(Modal::Text(panel)) => {
                let text = panel.text.clone();
                let colored = panel.title == "Evidence diff";
                (
                    panel.title.clone(),
                    panel.subtitle.clone(),
                    column()
                        .gap_px()
                        .bg(rgb(BASE))
                        .border_1()
                        .border_color(rgb(BORDER))
                        .rounded(px(7.))
                        .p_3()
                        .when(panel.error, |body| body.text_color(rgb(RED)))
                        .children(panel.text.split('\n').map(|line| {
                            let color = match line.as_bytes().first() {
                                Some(b'+') if colored => MINT,
                                Some(b'-') if colored => RED,
                                Some(b'@') if colored => ACCENT,
                                _ if panel.error => RED,
                                _ => MUTED,
                            };
                            code(if line.is_empty() {
                                " ".into()
                            } else {
                                line.to_owned()
                            })
                            .text_color(rgb(color))
                        })),
                    row()
                        .justify_between()
                        .child(
                            button("copy-dialog", "Copy text", Button::Neutral)
                                .on_click(move |_, _, cx| Self::copy(text.clone(), cx)),
                        )
                        .child(
                            row().children(panel.actions.iter().map(|(label, operation)| {
                                let operation = operation.clone();
                                button(*label, *label, Button::Primary).on_click(cx.listener(
                                    move |view, _, window, cx| {
                                        view.confirm(operation.clone(), window, cx)
                                    },
                                ))
                            })),
                        ),
                )
            }
            Some(Modal::Compare { id, fields, error }) => (
                "Compare versions".into(),
                id.clone(),
                column()
                    .gap_3()
                    .children(fields.iter().map(|field| {
                        column()
                            .gap_1()
                            .child(eyebrow(field.title))
                            .child(field.input.clone())
                    }))
                    .when_some(error.clone(), |item, error| {
                        item.child(subtext(error).text_color(rgb(RED)))
                    }),
                row().justify_end().child(
                    button("submit-compare", "Compare", Button::Primary)
                        .on_click(cx.listener(|view, _, _, cx| view.submit_compare(cx))),
                ),
            ),
            Some(Modal::Form(form)) => {
                (
                    form.title.clone(),
                    form.subtitle.clone(),
                    column()
                        .gap_3()
                        .children(form.fields.iter().map(|field| {
                            column()
                                .gap_1()
                                .child(eyebrow(field.title))
                                .child(field.input.clone())
                        }))
                        .children(form.checks.iter().enumerate().map(
                            |(index, (label, checked))| {
                                let checked = *checked;
                                row()
                                    .id(("check", index))
                                    .cursor_pointer()
                                    .tab_index(0)
                                    .focus(|style| style.bg(rgb(HOVER)))
                                    .hover(|style| style.bg(rgb(HOVER)))
                                    .rounded(px(5.))
                                    .px_2()
                                    .py_1()
                                    .child(
                                        div()
                                            .size(px(17.))
                                            .rounded(px(4.))
                                            .border_1()
                                            .border_color(rgb(if checked {
                                                ACCENT
                                            } else {
                                                BORDER
                                            }))
                                            .bg(rgb(if checked { ACCENT_BG } else { BASE }))
                                            .text_color(rgb(ACCENT))
                                            .text_center()
                                            .child(if checked { "✓" } else { "" }),
                                    )
                                    .child(*label)
                                    .on_click(cx.listener(move |view, _, _, cx| {
                                        if let Some(Modal::Form(form)) = &mut view.modal {
                                            form.checks[index].1 = !form.checks[index].1;
                                        }
                                        cx.notify();
                                    }))
                            },
                        ))
                        .when_some(form.error.clone(), |item, error| {
                            item.child(subtext(error).text_color(rgb(RED)))
                        }),
                    row()
                        .justify_end()
                        .flex_wrap()
                        .child(
                            button("cancel-dialog", "Cancel", Button::Quiet).on_click(
                                cx.listener(|view, _, window, cx| view.dismiss(window, cx)),
                            ),
                        )
                        .when(form.preview, |bar| {
                            bar.child(
                                button("preview-dialog", "Preview", Button::Neutral)
                                    .on_click(cx.listener(|view, _, _, cx| view.submit(true, cx))),
                            )
                        })
                        .child(
                            button(
                                "submit-dialog",
                                form.submit,
                                if form.danger {
                                    Button::Danger
                                } else {
                                    Button::Primary
                                },
                            )
                            .on_click(cx.listener(|view, _, _, cx| view.submit(false, cx))),
                        ),
                )
            }
        };
        div()
            .id("modal-backdrop")
            .occlude()
            .absolute()
            .inset_0()
            .flex()
            .justify_center()
            .items_center()
            .bg(rgba(0x080910b8))
            .p_5()
            .child(
                column()
                    .w(relative(0.76))
                    .max_w(px(800.))
                    .max_h(relative(0.94))
                    .min_h_0()
                    .bg(rgb(RAIL))
                    .border_1()
                    .border_color(rgb(BORDER))
                    .rounded(px(12.))
                    .shadow_lg()
                    .child(
                        column()
                            .flex_none()
                            .p_4()
                            .gap_2()
                            .border_b_1()
                            .border_color(rgb(BORDER))
                            .child(
                                row()
                                    .justify_between()
                                    .child(
                                        div()
                                            .font_weight(FontWeight::BOLD)
                                            .text_size(px(19.))
                                            .child(title),
                                    )
                                    .child(
                                        button("close-dialog", "Close  Esc", Button::Quiet)
                                            .on_click(cx.listener(|view, _, window, cx| {
                                                view.dismiss(window, cx)
                                            })),
                                    ),
                            )
                            .when(!subtitle.is_empty(), |header| {
                                header.child(subtext(subtitle))
                            }),
                    )
                    .child(
                        column()
                            .id("modal-scroll")
                            .track_scroll(&self.modal_scroll)
                            .overflow_y_scroll()
                            .min_h_0()
                            .p_4()
                            .child(content),
                    )
                    .child(
                        footer
                            .flex_none()
                            .px_4()
                            .py_3()
                            .border_t_1()
                            .border_color(rgb(BORDER)),
                    ),
            )
            .into_any_element()
    }

    fn show_form(
        &mut self,
        spec: FormSpec<'_>,
        create: impl Fn(&[String], &[bool], bool) -> Result<Operation> + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy.is_some() || self.loading {
            return;
        }
        let fields = spec
            .fields
            .iter()
            .map(|(title, placeholder, value)| Field {
                title,
                input: cx.new(|cx| TextInput::new(placeholder, value, cx)),
            })
            .collect::<Vec<_>>();
        self.focus(window);
        if let Some(first) = fields.first() {
            first.input.read(cx).focus_handle(cx).focus(window);
        }
        self.panel_epoch += 1;
        self.modal_scroll.set_offset(point(px(0.), px(0.)));
        self.modal = Some(Modal::Form(Form {
            title: spec.title.into(),
            subtitle: spec.subtitle,
            fields,
            checks: spec.checks,
            submit: spec.submit,
            preview: spec.preview,
            create: Box::new(create),
            error: None,
            danger: spec.danger,
        }));
        cx.notify();
    }

    pub fn initialize_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_form(
            FormSpec {
                title: "Initialize project",
                subtitle: "Create an Evidence store in a directory.".into(),
                submit: "Initialize",
                fields: &[("DIRECTORY", "/path/to/project", "")],
                checks: vec![("Create a bare peer store", false)],
                preview: false,
                danger: false,
            },
            |values, checks, _| {
                Ok(Operation::Initialize(
                    absolute_input(&values[0])?,
                    checks[0],
                ))
            },
            window,
            cx,
        );
    }

    pub fn clone_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_form(FormSpec {
            title: "Clone peer", subtitle: "Create a working copy from a peer you trust. Core may run commands declared by the peer to restore and update the working copy.".into(),
            submit: "Clone and update",
            fields: &[("PEER URL OR PATH", "tcp://host:7467  or  /path/to/peer", ""),
                ("DESTINATION", "/path/to/new-working-copy", "")],
            checks: vec![], preview: false, danger: false,
        }, |values, _, _| Ok(Operation::Clone {
            remote: required(&values[0], "Enter a peer URL or path.")?,
            destination: absolute_input(&values[1])?,
        }), window, cx);
    }

    pub fn add_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.editable() || self.workspace.as_ref().is_some_and(|ws| ws.bare) {
            return;
        }
        self.show_form(FormSpec {
            title: "Add evidence",
            subtitle: "Create a .evid definition. Edit its citations, schema, and production settings in Files.".into(),
            submit: "Create definition",
            fields: &[
                ("SUBJECT", "File or directory relative to the project", ""),
                ("TEMPLATE", "authored, source, or derived", "authored"),
                ("EVIDENCE ID", "Optional · defaults to the subject name", ""),
                ("TITLE", "Optional display title", ""),
                ("DEFINITION PATH", "Optional · defaults to <subject>.evid", ""),
                ("PRODUCTION COMMAND", "JSON argv, e.g. [\"python3\", \"build.py\"]", ""),
                ("INPUTS", "Evidence IDs, separated by spaces", ""),
                ("INTERVAL", "Optional, e.g. 1h", ""),
                ("TAGS", "Tags separated by spaces", ""),
            ],
            checks: vec![("Use standard output as the subject", false)], preview: false, danger: false,
        }, |values, checks, _| {
            let subject = required(&values[0], "Enter a subject path.")?;
            let template = Template::parse(values[1].trim()).context("Choose authored, source, or derived.")?;
            let command = if values[5].trim().is_empty() { Vec::new() } else {
                serde_json::from_str(&values[5]).context("Enter the command as a JSON array of strings.")?
            };
            Ok(Operation::Add(Box::new(AddOptions {
                subject: PathBuf::from(subject),
                template, id: optional(&values[2]), title: optional(&values[3]),
                evid: optional(&values[4]).map(PathBuf::from), run: command, stdout: checks[0],
                inputs: values[6].split_whitespace().map(str::to_owned).collect(),
                interval: optional(&values[7]), tags: values[8].split_whitespace().map(str::to_owned).collect(),
            })))
        }, window, cx);
    }

    pub fn update_form(
        &mut self,
        target: Option<String>,
        branch: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.editable() {
            return;
        }
        let title = if branch.is_some() {
            "Fetch branch"
        } else {
            "Update evidence"
        };
        let subtitle = if branch.is_some() {
            "Receive records for the specified branch. Core applies records only to the current worktree branch."
        } else {
            "Update restores accepted snapshots and runs selected productions. Run commands only from a project you trust. Preview shows the current plan."
        };
        self.show_form(
            FormSpec {
                title,
                subtitle: subtitle.into(),
                submit: if branch.is_some() {
                    "Fetch branch"
                } else {
                    "Apply update"
                },
                fields: &[
                    (
                        "EVIDENCE ID OR PATH",
                        "Leave blank to update the project",
                        target.as_deref().unwrap_or(""),
                    ),
                    (
                        "BRANCH TO FETCH",
                        "Leave blank to use the current branch",
                        branch.as_deref().unwrap_or(""),
                    ),
                    ("PARALLEL JOBS", "Use the project setting", ""),
                ],
                checks: vec![
                    ("Work offline (local records only)", false),
                    ("Force the selected productions to run", false),
                    ("Keep dependents outside the selection", false),
                ],
                preview: true,
                danger: false,
            },
            |values, checks, preview| {
                let jobs = optional(&values[2])
                    .map(|value| value.parse::<usize>())
                    .transpose()
                    .context("Jobs must be a positive whole number.")?;
                ensure!(jobs != Some(0), "Jobs must be a positive whole number.");
                Ok(Operation::Update {
                    target: optional(&values[0]),
                    branch: optional(&values[1]),
                    jobs,
                    dry_run: preview,
                    offline: checks[0],
                    force: checks[1],
                    isolated: checks[2],
                })
            },
            window,
            cx,
        );
    }

    pub fn pin_form(&mut self, target: String, window: &mut Window, cx: &mut Context<Self>) {
        self.show_form(FormSpec {
            title: "Pin evidence",
            subtitle: format!("Record the currently resolved subject and references for {target}. Review the claim and citations before pinning."),
            submit: "Record pin", fields: &[], checks: vec![], preview: true, danger: false,
        }, move |_, _, preview| Ok(Operation::Pin { target: target.clone(), dry_run: preview }), window, cx);
    }

    pub fn branch_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_form(
            FormSpec {
                title: "Create branch",
                subtitle: "Start a new branch from the current recorded versions.".into(),
                submit: "Create branch",
                fields: &[("BRANCH NAME", "review-notes", "")],
                checks: vec![],
                preview: false,
                danger: false,
            },
            |values, _, _| {
                Ok(Operation::CreateBranch(required(
                    &values[0],
                    "Enter a branch name.",
                )?))
            },
            window,
            cx,
        );
    }

    pub fn resolve_form(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.show_form(FormSpec {
            title: "Resolve conflict", subtitle: format!("Resolve {id}. Use a recorded side, or leave the field blank to prepare the working definition for editing."),
            submit: "Resolve", fields: &[("RECORDED SIDE", "ours, theirs, or a parent version", "")],
            checks: vec![], preview: false, danger: false,
        }, move |values, _, _| Ok(Operation::Resolve { id: id.clone(), side: optional(&values[0]) }),
           window, cx);
    }

    pub fn compare_form(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        // Comparing is read-only. Reuse the native input panel without routing it through an operation.
        if self.busy.is_some() || self.loading {
            return;
        }
        let fields = [
            ("BASE VERSION", "Full or unambiguous short record ID"),
            (
                "TARGET VERSION",
                "Leave blank to compare with the current record",
            ),
        ]
        .into_iter()
        .map(|(title, placeholder)| Field {
            title,
            input: cx.new(|cx| TextInput::new(placeholder, "", cx)),
        })
        .collect::<Vec<_>>();
        fields[0].input.read(cx).focus_handle(cx).focus(window);
        self.panel_epoch += 1;
        self.modal_scroll.set_offset(point(px(0.), px(0.)));
        self.modal = Some(Modal::Compare {
            id,
            fields,
            error: None,
        });
        cx.notify();
    }

    pub fn config_form(&mut self, key: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        self.show_form(FormSpec {
            title: "Set configuration",
            subtitle: "Set a dotted key. Effective values are shown with their source in Project settings.".into(),
            submit: "Save value",
            fields: &[
                ("KEY", "execution.jobs", key.unwrap_or("")),
                ("VALUE", "TOML value or bare string", ""),
                ("LAYER", "project, local, or global", "project"),
            ],
            checks: vec![], preview: false, danger: false,
        }, |values, _, _| Ok(Operation::SetConfig {
            key: required(&values[0], "Enter a dotted key.")?, value: values[1].clone(),
            layer: match values[2].trim() {
                "project" => Layer::Project, "local" => Layer::Local, "global" => Layer::Global,
                _ => bail!("Choose project, local, or global."),
            },
        }), window, cx);
    }

    pub fn assess_form(&mut self, target: String, window: &mut Window, cx: &mut Context<Self>) {
        self.show_form(FormSpec {
            title: "Assess citations",
            subtitle: format!("Send selected claim and citation excerpts for {target} to an evaluator. Evidence applies its confidentiality policy. Credentials come from the environment."),
            submit: "Run assessment",
            fields: &[
                ("PROVIDER", "jev, openai, gemini, cloudflare, ollama, …", "jev"),
                ("ENDPOINT", "Optional full operation URL", ""),
                ("MODEL", "Optional model or deployment", ""),
                ("CREDENTIAL ENVIRONMENT VARIABLE", "Use the provider default", ""),
            ],
            checks: vec![("Allow confidential excerpts to be sent to the evaluator", false)],
            preview: false, danger: false,
        }, move |values, checks, _| {
            let provider = match values[0].trim() {
                "" | "jev" => Provider::Jev, "openai" => Provider::Openai,
                "gemini" => Provider::Gemini, "cloudflare" => Provider::Cloudflare,
                "foundry" => Provider::Foundry,
                "azure-openai" => Provider::AzureOpenai,
                "ollama" => Provider::Ollama,
                "vllm" => Provider::Vllm,
                "llama-cpp" => Provider::LlamaCpp,
                "system-one" => Provider::SystemOne,
                _ => bail!("Unknown assessment provider."),
            };
            Ok(Operation::Assess { target: target.clone(), settings: Assess {
                provider: Some(provider), endpoint: optional(&values[1]), model: optional(&values[2]),
                api_key_env: optional(&values[3]), allow_confidential: checks[0], ..Assess::default()
            } })
        }, window, cx);
    }

    pub fn confirm(&mut self, operation: Operation, window: &mut Window, cx: &mut Context<Self>) {
        let (subtitle, danger) = match &operation {
            Operation::Remove(id) => (format!("Remove the evidence definition for {id} and any member definitions. Subject files stay in the working tree."), true),
            Operation::Switch(name) => (format!("Switch the working copy to {name}. Core checks for working changes before replacing files."), false),
            Operation::Merge(name) => (format!("Merge recorded versions from {name} into the current branch. Any unresolved conflicts appear in Review queue."), false),
            Operation::DeleteBranch(name) => (format!("Remove the local branch {name}."), true),
            Operation::Revert { id, version } => (format!("Restore {id} from {version} by adding a new record."), true),
            Operation::Push(peer) => (format!("Send records and available shared objects to {peer}."), false),
            Operation::Gc => ("Verify records and objects and remove store objects Core considers unreachable.".into(), true),
            Operation::Replay { run, .. } => (format!("Resend the requests from assessment {run} to its recorded evaluator."), false),
            Operation::MigrateAssessments => ("Seal legacy confidential assessment runs referenced by local sidecars.".into(), false),
            Operation::Update { .. } => ("Apply the update to the current project. Core will evaluate the plan again against the current state and may run project commands.".into(), false),
            Operation::Pin { target, .. } => (format!("Record the versions {target} resolves to now."), false),
            _ => (String::new(), false),
        };
        self.show_form(
            FormSpec {
                title: operation.label(),
                subtitle,
                submit: operation.label(),
                fields: &[],
                checks: vec![],
                preview: false,
                danger,
            },
            move |_, _, _| Ok(operation.clone()),
            window,
            cx,
        );
    }
}

fn optional(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

fn required(text: &str, message: &'static str) -> Result<String> {
    optional(text).context(message)
}
