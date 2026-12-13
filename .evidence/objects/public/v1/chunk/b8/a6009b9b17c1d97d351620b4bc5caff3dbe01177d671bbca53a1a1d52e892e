use evidence_client::{ClaimState, Currency, Relation};
use gpui::{
    AnyElement, Div, ElementId, FontWeight, PathBuilder, SharedString, Stateful, canvas, div,
    point, prelude::*, px, rgb,
};

pub(crate) const BASE: u32 = 0x15191f;
pub(crate) const RAIL: u32 = 0x1c2129;
pub(crate) const PANEL: u32 = 0x1b2027;
pub(crate) const CARD: u32 = 0x262d37;
pub(crate) const HOVER: u32 = 0x2d3745;
pub(crate) const BORDER: u32 = 0x343e4b;
pub(crate) const POPUP: u32 = 0x252d38;
pub(crate) const TEXT: u32 = 0xe7ecf2;
pub(crate) const MUTED: u32 = 0xb1bccb;
pub(crate) const DIM: u32 = 0x8c9aab;
pub(crate) const ACCENT: u32 = 0x8cbdff;
pub(crate) const ACCENT_SOLID: u32 = 0x83b6fc;
pub(crate) const ACCENT_BG: u32 = 0x203d5b;
pub(crate) const MINT: u32 = 0x85d9aa;
pub(crate) const AMBER: u32 = 0xf0c489;
pub(crate) const RED: u32 = 0xff9d9f;
pub(crate) const BLUE: u32 = 0x82caea;

pub(crate) fn mono() -> SharedString {
    if cfg!(target_os = "macos") {
        "Menlo"
    } else {
        "monospace"
    }
    .into()
}

pub(crate) fn row() -> Div {
    div().flex().items_center().gap_2().min_w_0()
}

pub(crate) fn column() -> Div {
    div().flex().flex_col().min_w_0()
}

pub(crate) fn eyebrow(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(10.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(DIM))
        .child(text.into())
}

pub(crate) fn subtext(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(12.))
        .line_height(px(18.))
        .text_color(rgb(MUTED))
        .child(text.into())
}

pub(crate) fn code(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(11.))
        .line_height(px(18.))
        .font_family(mono())
        .text_color(rgb(MUTED))
        .child(text.into())
}

pub(crate) fn chip(text: impl Into<SharedString>, color: u32) -> Div {
    row()
        .gap(px(5.))
        .w_auto()
        .flex_none()
        .px(px(7.))
        .py(px(2.))
        .rounded(px(4.))
        .bg(gpui::rgba((color << 8) | 27))
        .text_color(rgb(color))
        .text_size(px(11.))
        .child(text.into())
}

pub(crate) fn dot(color: u32, size: f32) -> Div {
    div()
        .flex_none()
        .size(px(size))
        .rounded_full()
        .bg(rgb(color))
}

pub(crate) fn surface() -> Div {
    column()
        .gap_3()
        .p_4()
        .bg(rgb(PANEL))
        .border_1()
        .border_color(rgb(BORDER))
        .rounded(px(3.))
}

pub(crate) fn divide() -> Div {
    div().flex_none().h(px(1.)).w_full().bg(rgb(BORDER))
}

#[derive(Clone, Copy)]
pub(crate) enum Button {
    Primary,
    Neutral,
    Quiet,
    Danger,
}

pub(crate) fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    kind: Button,
) -> Stateful<Div> {
    let (color, background, hovered, border) = match kind {
        Button::Primary => (0x102339, ACCENT_SOLID, 0xa7ceff, ACCENT_SOLID),
        Button::Neutral => (TEXT, CARD, HOVER, BORDER),
        Button::Quiet => (MUTED, RAIL, HOVER, RAIL),
        Button::Danger => (RED, CARD, HOVER, BORDER),
    };
    row()
        .id(id)
        .justify_center()
        .flex_none()
        .h(px(28.))
        .px_3()
        .rounded(px(4.))
        .border_1()
        .border_color(rgb(border))
        .bg(rgb(background))
        .text_color(rgb(color))
        .text_size(px(12.))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(move |style| style.bg(rgb(hovered)))
        .focus(|style| style.border_color(rgb(ACCENT)))
        .tab_index(0)
        .child(label.into())
}

pub(crate) fn health(health: Currency) -> (&'static str, u32) {
    match health {
        Currency::Ok => ("Current", MINT),
        Currency::Due => ("Due", BLUE),
        Currency::Suspect => ("Suspect", BLUE),
        Currency::Stale => ("Needs review", AMBER),
        Currency::Modified => ("Modified", AMBER),
        Currency::Failed => ("Failed", RED),
        Currency::Missing => ("Missing", RED),
        Currency::Broken => ("Broken", RED),
    }
}

pub(crate) fn claim_color(health: ClaimState) -> u32 {
    match health.as_str() {
        "matched" => MINT,
        "suspect" => BLUE,
        "stale" | "unpinned" => AMBER,
        _ => RED,
    }
}

pub(crate) fn relation(relation: Relation) -> (&'static str, u32) {
    match relation {
        Relation::Claim => ("Citation", 0xbdb0fa),
        Relation::Input => ("Input", MINT),
        Relation::Definition => ("Definition", BLUE),
    }
}

pub(crate) fn icon(name: &'static str, color: u32, size: f32) -> AnyElement {
    let paths: &[&[(f32, f32)]] = match name {
        "graph" => &[
            &[(3., 4.), (7., 4.), (9., 8.), (13., 8.)],
            &[(3., 12.), (7., 12.), (9., 8.)],
            &[(2., 2.5), (4., 4.), (2., 5.5), (0.8, 4.), (2., 2.5)],
            &[(2., 10.5), (4., 12.), (2., 13.5), (0.8, 12.), (2., 10.5)],
            &[(13., 6.5), (15., 8.), (13., 9.5), (11.5, 8.), (13., 6.5)],
        ],
        "file" => &[
            &[
                (3., 1.5),
                (9., 1.5),
                (13., 5.5),
                (13., 14.5),
                (3., 14.5),
                (3., 1.5),
            ],
            &[(9., 1.5), (9., 5.5), (13., 5.5)],
            &[(5.5, 9.), (10.5, 9.)],
            &[(5.5, 11.5), (10.5, 11.5)],
        ],
        "review" => &[
            &[(5., 3.), (2., 3.), (2., 14.), (14., 14.), (14., 7.)],
            &[(5., 7.), (8., 10.), (14., 3.)],
        ],
        "branch" => &[
            &[(4., 4.), (4., 12.)],
            &[(4., 9.), (9., 9.), (12., 6.), (12., 4.)],
            &[(4., 1.), (5.5, 2.5), (4., 4.), (2.5, 2.5), (4., 1.)],
            &[(4., 12.), (5.5, 13.5), (4., 15.), (2.5, 13.5), (4., 12.)],
            &[(12., 1.), (13.5, 2.5), (12., 4.), (10.5, 2.5), (12., 1.)],
        ],
        "query" => &[
            &[(1.5, 3.), (14.5, 3.), (14.5, 13.), (1.5, 13.), (1.5, 3.)],
            &[(4., 5.5), (6.5, 8.), (4., 10.5)],
            &[(8., 10.5), (12., 10.5)],
        ],
        "activity" => &[&[
            (1., 8.),
            (4., 8.),
            (6., 3.),
            (9., 13.),
            (11., 8.),
            (15., 8.),
        ]],
        "settings" => &[
            &[(2., 4.), (14., 4.)],
            &[(5., 2.), (5., 6.)],
            &[(2., 8.), (14., 8.)],
            &[(11., 6.), (11., 10.)],
            &[(2., 12.), (14., 12.)],
            &[(7., 10.), (7., 14.)],
        ],
        "folder" => &[&[
            (1.5, 4.),
            (6., 4.),
            (8., 6.),
            (14.5, 6.),
            (14.5, 13.),
            (1.5, 13.),
            (1.5, 4.),
        ]],
        "search" => &[
            &[
                (2., 5.),
                (5., 2.),
                (8.5, 2.),
                (11.5, 5.),
                (11.5, 8.5),
                (8.5, 11.5),
                (5., 11.5),
                (2., 8.5),
                (2., 5.),
            ],
            &[(10.5, 10.5), (14.5, 14.5)],
        ],
        "chevron" => &[&[(6., 4.), (10., 8.), (6., 12.)]],
        "refresh" => &[
            &[
                (12.5, 5.5),
                (10., 3.),
                (5., 3.),
                (2.5, 5.5),
                (2.5, 10.5),
                (5., 13.),
                (10., 13.),
                (13.5, 9.5),
            ],
            &[(13., 1.5), (13., 6.), (8.5, 6.)],
        ],
        "inspector" => &[
            &[(1.5, 3.), (14.5, 3.), (14.5, 13.), (1.5, 13.), (1.5, 3.)],
            &[(9.5, 3.), (9.5, 13.)],
        ],
        "left" => &[&[(10., 4.), (6., 8.), (10., 12.)]],
        "lock" => &[
            &[(3., 7.), (13., 7.), (13., 14.), (3., 14.), (3., 7.)],
            &[
                (5., 7.),
                (5., 4.),
                (6.5, 2.),
                (9.5, 2.),
                (11., 4.),
                (11., 7.),
            ],
            &[(8., 10.), (8., 12.)],
        ],
        "alert" => &[
            &[(8., 1.5), (15., 14.), (1., 14.), (8., 1.5)],
            &[(8., 6.), (8., 9.5)],
            &[(8., 11.), (8., 12.)],
        ],
        _ => &[],
    };
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let mut path = PathBuilder::stroke(px(1.25));
            let at = |(x, y)| {
                point(
                    bounds.left() + px(x * size / 16.),
                    bounds.top() + px(y * size / 16.),
                )
            };
            for points in paths {
                if let Some((start, rest)) = points.split_first() {
                    path.move_to(at(*start));
                    for point in rest {
                        path.line_to(at(*point));
                    }
                }
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, rgb(color));
            }
        },
    )
    .size(px(size))
    .flex_none()
    .into_any_element()
}
