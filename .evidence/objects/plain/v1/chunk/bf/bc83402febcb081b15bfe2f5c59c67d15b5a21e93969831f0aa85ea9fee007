//! A neighborhood of the selected evidence ID. Arrows point from grounds to users.

use evidence_client::core::{Edge, Relation};
use gpui::{
    AnyElement, Context, Div, FontWeight, PathBuilder, Pixels, Point, canvas, div, fill, point,
    prelude::*, px, relative, rgb,
};

use crate::model::{Tab, Workspace};
use crate::theme::*;
use crate::workbench::Workbench;

const PAGE_SIZE: usize = 4;
const CARD_WIDTH: f32 = 0.276;
const INSET: f32 = 0.036;
const FIRST: f32 = 60.;
const ROW_HEIGHT: f32 = 68.;
const NODE_HEIGHT: f32 = 54.;
const CENTER_Y: f32 = FIRST + 1.5 * ROW_HEIGHT + NODE_HEIGHT / 2.;

fn neighbor_y(count: usize, index: usize) -> f32 {
    CENTER_Y + (index as f32 - count.saturating_sub(1) as f32 / 2.) * ROW_HEIGHT
}

impl Workbench {
    pub fn graph(&self, workspace: &Workspace, cx: &Context<Self>) -> AnyElement {
        let Some(id) = self.selected.as_deref() else {
            return surface()
                .p_8()
                .gap_2()
                .child("This project has no evidence pairs yet")
                .child(subtext(
                    "Add a subject or clone a peer to start exploring its evidence.",
                ))
                .child(
                    button("graph-add", "Add evidence", Button::Primary)
                        .on_click(cx.listener(|view, _, window, cx| view.add_form(window, cx))),
                )
                .into_any_element();
        };
        let columns: [Vec<&Edge>; 2] = [false, true].map(|downstream| {
            workspace
                .neighbors(id, downstream)
                .iter()
                .filter(|edge| {
                    self.relation_filter
                        .is_none_or(|filter| edge.relation == filter)
                })
                .collect()
        });
        let starts = [0, 1].map(|col| {
            self.graph_page[col].min(columns[col].len().saturating_sub(1) / PAGE_SIZE) * PAGE_SIZE
        });
        let visible: [&[&Edge]; 2] = [0, 1].map(|col| {
            &columns[col][starts[col]..(starts[col] + PAGE_SIZE).min(columns[col].len())]
        });
        let center = workspace.rows.get(id);
        let title = center.map_or_else(|| id.to_owned(), |row| row.title.clone());

        column()
            .gap_3()
            .child(
                row()
                    .justify_between()
                    .flex_wrap()
                    .child(
                        row().gap_1().flex_wrap().children(
                            [
                                None,
                                Some(Relation::Claim),
                                Some(Relation::Input),
                                Some(Relation::Member),
                            ]
                            .into_iter()
                            .map(|filter| {
                                let active = self.relation_filter == filter;
                                let (label, color) = filter.map_or(("All links", DIM), relation);
                                button(
                                    label,
                                    label,
                                    if active {
                                        Button::Neutral
                                    } else {
                                        Button::Quiet
                                    },
                                )
                                .when(filter.is_some(), |item| item.child(dot(color, 6.)))
                                .when(active, |item| item.border_color(rgb(ACCENT)))
                                .on_click(cx.listener(
                                    move |view, _, _, cx| {
                                        view.relation_filter = filter;
                                        view.graph_page = [0, 0];
                                        cx.notify();
                                    },
                                ))
                            }),
                        ),
                    )
                    .when(!self.selection_history.is_empty(), |bar| {
                        bar.child(
                            button("graph-back", "Back", Button::Quiet)
                                .child(icon("left", DIM, 12.))
                                .on_click(cx.listener(|view, _, _, cx| view.go_back(cx))),
                        )
                    }),
            )
            .child(
                column()
                    .rounded(px(10.))
                    .border_1()
                    .border_color(rgb(BORDER))
                    .overflow_hidden()
                    .child(
                        div()
                            .relative()
                            .h(px(344.))
                            .bg(rgb(BASE))
                            .child(wires(visible))
                            .child(
                                div()
                                    .absolute()
                                    .top(px(18.))
                                    .left(relative(INSET))
                                    .w(relative(CARD_WIDTH))
                                    .child(eyebrow(format!("GROUNDS  /  {}", columns[0].len()))),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .top(px(18.))
                                    .left(relative((1. - CARD_WIDTH) / 2.))
                                    .w(relative(CARD_WIDTH))
                                    .child(eyebrow("IN FOCUS")),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .top(px(18.))
                                    .right(relative(INSET))
                                    .w(relative(CARD_WIDTH))
                                    .child(eyebrow(format!("USED BY  /  {}", columns[1].len()))),
                            )
                            .child(
                                column()
                                    .absolute()
                                    .top(px(CENTER_Y - 43.))
                                    .left(relative((1. - CARD_WIDTH) / 2.))
                                    .id("center-node")
                                    .h(px(86.))
                                    .w(relative(CARD_WIDTH))
                                    .px_3()
                                    .justify_center()
                                    .gap_1()
                                    .bg(rgb(ACCENT_BG))
                                    .border_1()
                                    .border_color(rgb(ACCENT_SOLID))
                                    .rounded(px(8.))
                                    .cursor_pointer()
                                    .on_click(cx.listener(|view, _, _, cx| {
                                        view.inspect = true;
                                        cx.notify();
                                    }))
                                    .child(
                                        eyebrow(center.map_or("UNAVAILABLE", |row| {
                                            match row.content {
                            evidence_client::core::format::ContentMode::Editable => "EDITABLE",
                            evidence_client::core::format::ContentMode::Produced => "PRODUCED",
                        }
                                        }))
                                        .text_color(rgb(ACCENT)),
                                    )
                                    .child(
                                        div()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_size(px(14.))
                                            .truncate()
                                            .child(title),
                                    )
                                    .child(code(id.to_owned()).truncate()),
                            )
                            .children([0, 1].into_iter().flat_map(|col| {
                                visible[col].iter().enumerate().map(move |(index, edge)| {
                                    graph_node(workspace, edge, col, visible[col].len(), index, cx)
                                })
                            }))
                            .children(
                                [0, 1]
                                    .into_iter()
                                    .filter(|col| columns[*col].is_empty())
                                    .map(|col| {
                                        div()
                                            .absolute()
                                            .top(px(CENTER_Y - 10.))
                                            .w(relative(CARD_WIDTH))
                                            .when(col == 0, |item| item.left(relative(INSET)))
                                            .when(col == 1, |item| item.right(relative(INSET)))
                                            .child(subtext(if col == 0 {
                                                "No matching grounds"
                                            } else {
                                                "No matching users"
                                            }))
                                    }),
                            ),
                    )
                    .when(
                        columns.iter().any(|column| column.len() > PAGE_SIZE),
                        |graph| {
                            graph.child(
                                row()
                                    .min_h(px(45.))
                                    .px_3()
                                    .py_1()
                                    .border_t_1()
                                    .border_color(rgb(BORDER))
                                    .bg(rgb(RAIL))
                                    .child(graph_pager(0, starts[0], columns[0].len(), cx))
                                    .child(div().flex_1())
                                    .child(graph_pager(1, starts[1], columns[1].len(), cx)),
                            )
                        },
                    ),
            )
            .child(
                row()
                    .gap_3()
                    .flex_wrap()
                    .child(subtext(
                        "Arrows point from grounds toward the evidence that uses them.",
                    ))
                    .child(
                        row()
                            .gap_1()
                            .child(div().text_color(rgb(DIM)).child("╌╌"))
                            .child(subtext("Fixed revision")),
                    ),
            )
            .into_any_element()
    }
}

fn graph_pager(col: usize, offset: usize, total: usize, cx: &Context<Workbench>) -> Div {
    if total <= PAGE_SIZE {
        return div();
    }
    let range = format!(
        "{}–{} of {}",
        offset + 1,
        (offset + PAGE_SIZE).min(total),
        total
    );
    row()
        .gap_1()
        .child(eyebrow(range))
        .when(offset > 0, |item| {
            item.child(
                button(("graph-prev", col), "‹", Button::Quiet).on_click(cx.listener(
                    move |view, _, _, cx| {
                        view.graph_page[col] = offset / PAGE_SIZE - 1;
                        cx.notify();
                    },
                )),
            )
        })
        .when(offset + PAGE_SIZE < total, |item| {
            item.child(
                button(("graph-next", col), "›", Button::Quiet).on_click(cx.listener(
                    move |view, _, _, cx| {
                        view.graph_page[col] = offset / PAGE_SIZE + 1;
                        cx.notify();
                    },
                )),
            )
        })
}

fn graph_node(
    workspace: &Workspace,
    edge: &Edge,
    col: usize,
    count: usize,
    index: usize,
    cx: &Context<Workbench>,
) -> AnyElement {
    let (relation, color) = relation(edge.relation);
    let node = workspace.rows.get(&edge.id);
    let title = node.map_or_else(|| edge.id.clone(), |row| row.title.clone());
    let id = edge.id.clone();
    let height = neighbor_y(count, index) - NODE_HEIGHT / 2.;
    let node_status = node.map_or(RED, |row| row.health.map_or(DIM, |state| health(state).1));
    column()
        .id(("graph-node", col * PAGE_SIZE + index))
        .absolute()
        .top(px(height))
        .when(col == 0, |item| item.left(relative(INSET)))
        .when(col == 1, |item| item.right(relative(INSET)))
        .w(relative(CARD_WIDTH))
        .h(px(NODE_HEIGHT))
        .justify_center()
        .px_2()
        .gap(px(3.))
        .rounded(px(7.))
        .border_1()
        .border_color(rgb(BORDER))
        .bg(rgb(CARD))
        .cursor_pointer()
        .hover(move |style| style.bg(rgb(HOVER)).border_color(rgb(color)))
        .focus(|style| style.border_color(rgb(ACCENT)))
        .tab_index(0)
        .on_click(cx.listener(move |view, _, _, cx| view.select(id.clone(), Tab::Overview, cx)))
        .child(
            row().gap_1().child(dot(node_status, 5.)).child(
                div()
                    .text_size(px(12.))
                    .font_weight(FontWeight::MEDIUM)
                    .truncate()
                    .child(title),
            ),
        )
        .child(
            div()
                .truncate()
                .text_size(px(10.))
                .text_color(rgb(color))
                .child(format!(
                    "{relation}{}",
                    if edge.fixed {
                        " · fixed"
                    } else if node.is_none() {
                        " · unavailable"
                    } else {
                        ""
                    }
                )),
        )
        .into_any_element()
}

fn wires(edges: [&[&Edge]; 2]) -> AnyElement {
    let edges = edges.map(|col| {
        col.iter()
            .map(|edge| (relation(edge.relation).1, edge.fixed))
            .collect::<Vec<_>>()
    });
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let mut y = bounds.top() + px(9.);
            while y < bounds.bottom() {
                let mut x = bounds.left() + px(9.);
                while x < bounds.right() {
                    window.paint_quad(fill(
                        gpui::Bounds::new(point(x, y), gpui::size(px(1.2), px(1.2))),
                        rgb(GRID),
                    ));
                    x += px(18.);
                }
                y += px(18.);
            }
            let at = |x, y| point(bounds.left() + bounds.size.width * x, bounds.top() + px(y));
            for (col, edges) in edges.iter().enumerate() {
                for (index, (color, fixed)) in edges.iter().enumerate() {
                    let neighbor = neighbor_y(edges.len(), index);
                    let (start, end) = if col == 0 {
                        (
                            at(INSET + CARD_WIDTH, neighbor),
                            at((1. - CARD_WIDTH) / 2., CENTER_Y),
                        )
                    } else {
                        (
                            at((1. + CARD_WIDTH) / 2., CENTER_Y),
                            at(1. - INSET - CARD_WIDTH, neighbor),
                        )
                    };
                    paint_wire(start, end, *color, *fixed, window);
                }
            }
        },
    )
    .absolute()
    .size_full()
    .into_any_element()
}

fn paint_wire(
    start: Point<Pixels>,
    end: Point<Pixels>,
    color: u32,
    fixed: bool,
    window: &mut gpui::Window,
) {
    let mut path = if fixed {
        PathBuilder::stroke(px(1.5)).dash_array(&[px(4.), px(4.)])
    } else {
        PathBuilder::stroke(px(1.5))
    };
    let stop = point(end.x - px(5.), end.y);
    let mid = (start.x + stop.x) * 0.5;
    path.move_to(start);
    path.cubic_bezier_to(stop, point(mid, start.y), point(mid, stop.y));
    if let Ok(path) = path.build() {
        window.paint_path(path, gpui::rgba((color << 8) | 184));
    }
    let mut arrow = PathBuilder::fill();
    arrow.move_to(end);
    arrow.line_to(point(end.x - px(5.), end.y - px(3.)));
    arrow.line_to(point(end.x - px(5.), end.y + px(3.)));
    arrow.close();
    if let Ok(path) = arrow.build() {
        window.paint_path(path, rgb(color));
    }
}
