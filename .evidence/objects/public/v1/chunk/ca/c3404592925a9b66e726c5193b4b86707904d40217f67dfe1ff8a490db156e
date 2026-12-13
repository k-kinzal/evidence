//! A trace of the selected Evidence ID. Arrows follow the flow from grounds to users.

use evidence_client::{Edge, Relation};
use gpui::{
    Context, Div, FontWeight, MouseButton, PathBuilder, canvas, div, point, prelude::*, px, rgb,
};

use crate::model::{Tab, Workspace};
use crate::theme::*;
use crate::workbench::Workbench;

const ROW_HEIGHT: f32 = 37.;
const LANE_WIDTH: f32 = 96.;
const TRUNK: f32 = 48.;

impl Workbench {
    pub fn graph_toolbar(&self, cx: &Context<Self>) -> Div {
        row().gap_1().children(
            [
                None,
                Some(Relation::Claim),
                Some(Relation::Input),
                Some(Relation::Definition),
            ]
            .into_iter()
            .map(|filter| {
                let (label, color) = filter.map_or(("All Links", DIM), relation);
                let active = self.relation_filter == filter;
                button(
                    label,
                    label,
                    if active {
                        Button::Neutral
                    } else {
                        Button::Quiet
                    },
                )
                .h(px(23.))
                .px_2()
                .when_some(filter, |item, _| item.child(dot(color, 5.)))
                .when(active, |item| {
                    item.bg(rgb(ACCENT_BG)).border_color(rgb(ACCENT_BG))
                })
                .on_click(cx.listener(move |v, _, _, cx| {
                    v.relation_filter = filter;
                    cx.notify();
                }))
            }),
        )
    }

    pub fn graph(&self, workspace: &Workspace, cx: &Context<Self>) -> Div {
        let Some(id) = self.selected.as_deref() else {
            return column()
                .p_5()
                .gap_2()
                .child("This project has no evidence yet.")
                .when(self.editable(), |body| {
                    body.child(
                        row().child(
                            button("first-knowledge", "Add Evidence…", Button::Neutral)
                                .on_click(cx.listener(|v, _, w, cx| v.add_form(w, cx))),
                        ),
                    )
                });
        };
        let trace: [Vec<&Edge>; 2] = [false, true].map(|downstream| {
            workspace
                .neighbors(id, downstream)
                .iter()
                .filter(|edge| {
                    self.relation_filter
                        .is_none_or(|filter| edge.relation == filter)
                })
                .collect()
        });
        let focus = workspace.rows.get(id);
        let id_owned = id.to_owned();

        column()
            .child(
                row()
                    .px_3()
                    .h(px(26.))
                    .flex_none()
                    .gap_3()
                    .bg(rgb(PANEL))
                    .border_b_1()
                    .border_color(rgb(BORDER))
                    .child(eyebrow("Trace").w(px(LANE_WIDTH)).flex_none())
                    .child(eyebrow("Evidence / Subject").flex_1())
                    .child(eyebrow("Relationship").w(px(116.)).flex_none()),
            )
            .child(section("Grounds", trace[0].len()))
            .when(trace[0].is_empty(), |body| {
                body.child(empty("No matching grounds"))
            })
            .children(trace[0].iter().enumerate().map(|(index, edge)| {
                Self::edge_row(workspace, edge, index, true, index != 0, true, cx)
            }))
            .child(
                row()
                    .id("focused-knowledge")
                    .h(px(45.))
                    .flex_none()
                    .px_3()
                    .gap_3()
                    .bg(rgb(ACCENT_BG))
                    .border_t_1()
                    .border_b_1()
                    .border_color(rgb(BORDER))
                    .tab_index(0)
                    .focus(|s| s.border_color(rgb(ACCENT)))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |v, e: &gpui::MouseDownEvent, w, cx| {
                            v.knowledge_menu(id_owned.clone(), e.position, w, cx);
                        }),
                    )
                    .on_click(cx.listener(|v, _, _, cx| {
                        v.inspect = true;
                        cx.notify();
                    }))
                    .child(lane(
                        None,
                        false,
                        !trace[0].is_empty(),
                        !trace[1].is_empty(),
                        45.,
                        true,
                    ))
                    .child(
                        column()
                            .flex_1()
                            .gap_px()
                            .child(div().truncate().font_weight(FontWeight::SEMIBOLD).child(
                                focus.map_or_else(|| id.to_owned(), |row| row.title.clone()),
                            ))
                            .child(code(id.to_owned()).truncate()),
                    )
                    .child(
                        eyebrow("Selected Evidence")
                            .w(px(116.))
                            .flex_none()
                            .text_color(rgb(ACCENT)),
                    ),
            )
            .child(
                row()
                    .h(px(27.))
                    .px_3()
                    .gap_3()
                    .flex_none()
                    .bg(rgb(PANEL))
                    .child(lane(
                        None,
                        false,
                        !trace[1].is_empty(),
                        !trace[1].is_empty(),
                        27.,
                        false,
                    ))
                    .child(eyebrow(format!("Used by   {}", trace[1].len())).text_color(rgb(MUTED))),
            )
            .children(trace[1].iter().enumerate().map(|(index, edge)| {
                Self::edge_row(
                    workspace,
                    edge,
                    index,
                    false,
                    true,
                    index + 1 != trace[1].len(),
                    cx,
                )
            }))
            .when(trace[1].is_empty(), |body| {
                body.child(empty("No matching users"))
            })
            .child(
                row()
                    .px_3()
                    .h(px(29.))
                    .gap_3()
                    .border_t_1()
                    .border_color(rgb(BORDER))
                    .bg(rgb(PANEL))
                    .child(div().flex_1())
                    .child(code("╌╌ Fixed revision").text_color(rgb(MUTED))),
            )
    }

    fn edge_row(
        workspace: &Workspace,
        edge: &Edge,
        index: usize,
        ground: bool,
        continues_before: bool,
        continues_after: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let target = workspace.rows.get(&edge.id);
        let own = edge.id.clone();
        let context_id = own.clone();
        let tab = if target.is_some() {
            Tab::Overview
        } else {
            Tab::History
        };
        let title = target.map_or_else(|| own.clone(), |row| row.title.clone());
        let (label, color) = relation(edge.relation);
        row()
            .id((if ground { "ground" } else { "user" }, index))
            .h(px(ROW_HEIGHT))
            .px_3()
            .gap_3()
            .flex_none()
            .cursor_pointer()
            .tab_index(0)
            .bg(rgb(if index.is_multiple_of(2) { BASE } else { PANEL }))
            .hover(|s| s.bg(rgb(HOVER)))
            .focus(|s| s.bg(rgb(ACCENT_BG)))
            .on_click(cx.listener(move |v, _, _, cx| {
                v.select(own.clone(), tab, cx);
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |v, e: &gpui::MouseDownEvent, w, cx| {
                    v.knowledge_menu(context_id.clone(), e.position, w, cx);
                }),
            )
            .child(lane(
                Some((color, edge.fixed)),
                ground,
                continues_before,
                continues_after,
                ROW_HEIGHT,
                false,
            ))
            .child(
                column()
                    .flex_1()
                    .gap_px()
                    .child(div().truncate().child(title))
                    .child(
                        code(target.map_or_else(
                            || "No working definition".to_owned(),
                            |row| row.subject.clone(),
                        ))
                        .text_size(px(10.))
                        .line_height(px(13.))
                        .truncate(),
                    ),
            )
            .child(
                column()
                    .w(px(116.))
                    .flex_none()
                    .child(div().text_size(px(11.)).text_color(rgb(color)).child(label))
                    .when(edge.fixed, |cell| cell.child(eyebrow("Fixed revision"))),
            )
    }
}

fn section(label: &'static str, count: usize) -> Div {
    row()
        .px_3()
        .gap_2()
        .h(px(27.))
        .flex_none()
        .child(eyebrow(format!("{label}   {count}")).text_color(rgb(MUTED)))
}

fn empty(label: &'static str) -> Div {
    subtext(label).px_3().py_2()
}

fn lane(
    edge: Option<(u32, bool)>,
    ground: bool,
    before: bool,
    after: bool,
    height: f32,
    focused: bool,
) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let at = |x, y| point(bounds.left() + px(x), bounds.top() + px(y));
            let y = height / 2.;
            let paint = |points: &[(f32, f32)], color, window: &mut gpui::Window| {
                let mut path = PathBuilder::stroke(px(1.35));
                if let Some((&(x, y), rest)) = points.split_first() {
                    path.move_to(at(x, y));
                    for &(x, y) in rest {
                        path.line_to(at(x, y));
                    }
                }
                if let Ok(path) = path.build() {
                    window.paint_path(path, rgb(color));
                }
            };
            if before || after {
                paint(
                    &[
                        (TRUNK, if before { 0. } else { y }),
                        (TRUNK, if after { height } else { y }),
                    ],
                    DIM,
                    window,
                );
            }
            if let Some((color, fixed)) = edge {
                let (start, end) = if ground { (13., TRUNK) } else { (TRUNK, 82.) };
                if fixed {
                    let mut x = start;
                    while x < end {
                        paint(&[(x, y), ((x + 3.5).min(end), y)], color, window);
                        x += 6.;
                    }
                } else {
                    paint(&[(start, y), (end, y)], color, window);
                }
                paint(
                    &[(end - 5., y - 4.), (end, y), (end - 5., y + 4.)],
                    color,
                    window,
                );
            } else if focused {
                paint(
                    &[
                        (TRUNK, y - 5.),
                        (TRUNK + 5., y),
                        (TRUNK, y + 5.),
                        (TRUNK - 5., y),
                        (TRUNK, y - 5.),
                    ],
                    ACCENT,
                    window,
                );
            }
        },
    )
    .w(px(LANE_WIDTH))
    .h(px(height))
    .flex_none()
}
