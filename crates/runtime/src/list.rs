//! `List` and `Form` in the iOS styles: inset grouped (the default), grouped and plain;
//! sections with headers and footers; rows with separators aligned on the row's text (after a
//! `Label` icon), trailing badges, `listRowBackground`, `listRowInsets` and
//! `listRowSeparator(.hidden)`. Metrics come from the theme.

use swiftpeek_interp::Value;
use swiftpeek_interp::value::NativeValue;
use swiftpeek_layout::{Alignment, Axis, Edges, FlexFrame, HAlign, Insets, Kind, VAlign};

use crate::build::{Builder, Env, ListStyle};
use crate::interact::Action;
use crate::style::{FontBase, FontDesc};
use crate::tree::{Draw, Fill, NodeId, ShapeKind, ViewNode};

/// A section of a list: its rows and optional header and footer.
struct SectionParts {
    rows: Vec<(Value, String)>,
    header: Option<Value>,
    footer: Option<Value>,
    path: String,
}

impl Builder<'_> {
    /// `List` / `Form`.
    pub(crate) fn list(&mut self, n: &NativeValue, env: &Env, p: &str, ty: &str) -> NodeId {
        let mut e = env.clone();
        e.in_list = true;
        e.scroll = None;
        let style = env.list_style;
        let mut items: Vec<(Value, String)> = Vec::new();
        if n.arg("data").is_some() {
            items = self.rows(n, p);
        } else if let Some(c) = n.arg("content").cloned() {
            let content = self.content_value(&c);
            self.flatten(&content, p, &mut items);
        }
        // Group loose rows into implicit sections.
        let mut sections: Vec<SectionParts> = Vec::new();
        let mut loose: Vec<(Value, String)> = Vec::new();
        for (item, ip) in items {
            let section = match &item {
                Value::Native(s) if &*s.ty == "Section" && &*s.member == "init" => Some(s.clone()),
                _ => None,
            };
            match section {
                Some(s) => {
                    if !loose.is_empty() {
                        let path = format!("{p}/section{}", sections.len());
                        sections.push(SectionParts {
                            rows: std::mem::take(&mut loose),
                            header: None,
                            footer: None,
                            path,
                        });
                    }
                    let mut rows = Vec::new();
                    if let Some(c) = s.arg("content").cloned() {
                        let content = self.content_value(&c);
                        self.flatten(&content, &ip, &mut rows);
                    }
                    sections.push(SectionParts {
                        rows,
                        header: s.arg("header").or_else(|| s.arg("title")).cloned(),
                        footer: s.arg("footer").cloned(),
                        path: ip,
                    });
                }
                None => loose.push((item, ip)),
            }
        }
        if !loose.is_empty() {
            let path = format!("{p}/section{}", sections.len());
            sections.push(SectionParts {
                rows: loose,
                header: None,
                footer: None,
                path,
            });
        }
        let m = self.theme.list;
        let margin = self.list_margin();
        let mut built = Vec::new();
        let count = sections.len();
        for (i, s) in sections.iter().enumerate() {
            built.push(self.section(s, &e, style, margin, (i == 0, i + 1 == count)));
        }
        // Sections carry the space above and below them; the list adds the bottom inset.
        let bottom = match style {
            ListStyle::Plain => 0.0,
            _ => m.content_inset,
        };
        let column = self.container(
            &format!("{p}/content"),
            "VStack",
            Kind::Stack {
                axis: Axis::Vertical,
                alignment: Alignment::new(HAlign::Leading, VAlign::Center),
                spacing: Some(0.0),
            },
            built,
        );
        // Rows are as wide as the list; an empty list still takes the proposed width.
        let column = if count > 0 {
            column
        } else {
            self.wrap(
                column,
                "empty",
                Kind::FlexFrame(FlexFrame {
                    max_width: Some(f32::INFINITY),
                    ..FlexFrame::default()
                }),
                Draw::None,
            )
        };
        let padded = self.padded(column, Insets::new(0.0, 0.0, bottom, 0.0));
        let offset = self.ui.scroll_offsets.get(p).copied().unwrap_or((0.0, 0.0));
        let scroll = self.container(
            p,
            ty,
            Kind::Scroll {
                horizontal: false,
                vertical: true,
                offset,
                anchor: (0.0, 0.0),
            },
            vec![padded],
        );
        let options = env.scroll.as_deref().cloned().unwrap_or_default();
        self.register_scroll(scroll, options, Insets::default());
        if let Some(node) = self.tree.nodes.get_mut(scroll) {
            node.draw = Draw::Clip(ShapeKind::Rect);
        }
        let style_name = match style {
            ListStyle::Plain => "plain",
            ListStyle::Grouped => "grouped",
            ListStyle::InsetGrouped => "insetGrouped",
        };
        self.prop(scroll, "style", style_name.to_owned());
        if env.hide_list_background {
            return scroll;
        }
        let bg = match style {
            ListStyle::Plain => env.color("systemBackground"),
            _ => env.color("systemGroupedBackground"),
        };
        self.behind_extended(scroll, Fill::Color(bg), Edges::ALL, "ListBackground")
    }

    /// Extra leading inset of a row's separator: the icon column of a `Label` row.
    fn text_offset(&self, id: NodeId) -> f32 {
        let mut cur = id;
        for _ in 0..10 {
            let Some(n) = self.tree.get(cur) else {
                return 0.0;
            };
            if n.name == "Label" && n.children.len() >= 2 {
                let m = self.theme.list;
                return m.icon_width + m.icon_spacing;
            }
            match n.children.first() {
                Some(&c)
                    if matches!(
                        n.layout,
                        Kind::Passthrough | Kind::Stack { .. } | Kind::Background { .. }
                    ) || n.name.starts_with(".frame") =>
                {
                    cur = c;
                }
                _ => return 0.0,
            }
        }
        0.0
    }

    /// `true` if `id` (through single-child modifiers) takes the size it is offered, like a
    /// `Color` or a shape: as a list row it fills the row.
    fn is_flexible_content(&self, id: NodeId) -> bool {
        let mut cur = id;
        for _ in 0..16 {
            let Some(n) = self.tree.get(cur) else {
                return false;
            };
            match (&n.layout, n.children.as_slice()) {
                (Kind::Flexible | Kind::Square, _) => return true,
                (Kind::Passthrough | Kind::Background { .. } | Kind::Overlay { .. }, [c, ..]) => {
                    cur = *c;
                }
                _ => return false,
            }
        }
        false
    }

    /// The secondary text of a row's `.badge(…)`.
    pub(crate) fn row_badge(&mut self, text: &str, env: &Env, path: &str) -> NodeId {
        let color = Fill::Color(env.color("secondaryLabel"));
        self.styled_text(text, env, &format!("{path}/badge"), None, None, Some(color))
    }

    /// One section: header, rows (on a card unless plain), footer, and the space around them.
    fn section(
        &mut self,
        s: &SectionParts,
        env: &Env,
        style: ListStyle,
        margin: f32,
        (first, last): (bool, bool),
    ) -> NodeId {
        let m = self.theme.list;
        let p = &s.path;
        let plain = style == ListStyle::Plain;
        // Rows; each separator is drawn over the bottom of the row above it, so separators add
        // no height (rows are 44 pt apart in SwiftUI).
        let mut cells: Vec<NodeId> = Vec::new();
        // Whether each row draws its own background, and whether the list shows through one.
        let mut backed: Vec<bool> = Vec::new();
        let mut see_through = false;
        let mut prev: Option<(f32, bool)> = None;
        for (row, rp) in &s.rows {
            self.row = crate::build::RowOpts::default();
            let built = self.build(row, env, rp);
            let opts = std::mem::take(&mut self.row);
            for (j, node) in built.into_iter().enumerate() {
                let flexible = opts.badge.is_none() && self.is_flexible_content(node);
                let v = m.flexible_row_vertical;
                let insets = opts.insets.unwrap_or(Insets::new(v, margin, v, margin));
                if let Some((leading, hidden)) = prev
                    && !hidden
                    && let Some(above) = cells.pop()
                {
                    let d = self.push(ViewNode::new(
                        format!("{rp}/separator{j}"),
                        "Divider",
                        Kind::Divider,
                        Draw::Divider(env.color("separator")),
                    ));
                    let trailing = if m.separator_trailing_inset {
                        margin
                    } else {
                        0.0
                    };
                    let d = self.padded(d, Insets::new(0.0, leading, 0.0, trailing));
                    let above =
                        self.overlaid(above, d, Alignment::new(HAlign::Leading, VAlign::Bottom));
                    cells.push(above);
                }
                let mut content = node;
                if flexible {
                    // A `Color` row fills the row's minimum height inside its padding.
                    let h = (m.row_min_height - insets.top - insets.bottom).max(0.0);
                    content = self.wrap(
                        content,
                        ".frame",
                        Kind::FlexFrame(FlexFrame {
                            min_height: Some(h),
                            ideal_height: Some(h),
                            ..FlexFrame::default()
                        }),
                        Draw::None,
                    );
                }
                if let Some(b) = &opts.badge {
                    let badge = self.row_badge(b, env, rp);
                    let sp = self.spacer(&format!("{rp}/badge"));
                    content = self.hstack(
                        &format!("{rp}/badged"),
                        vec![node, sp, badge],
                        None,
                        VAlign::Center,
                    );
                }
                let leading = insets.leading + self.text_offset(content);
                let padded = if opts.insets.is_some() {
                    self.padded(content, insets)
                } else {
                    self.wrap(
                        content,
                        ".padding",
                        Kind::RowPadding {
                            insets,
                            text: m.row_text_padding(env.dynamic_type),
                        },
                        Draw::None,
                    )
                };
                let mut cell = self.wrap(
                    padded,
                    "Row",
                    Kind::FlexFrame(FlexFrame {
                        min_height: Some(m.row_min_height),
                        max_width: Some(f32::INFINITY),
                        alignment: Alignment::new(HAlign::Leading, VAlign::Center),
                        ..FlexFrame::default()
                    }),
                    Draw::None,
                );
                // A row holding a link or a button reacts to taps on its whole width.
                if let Some(action) = self.row_action(node) {
                    self.make_tappable(cell, action);
                }
                // A row's own background replaces the card behind it.
                if let Some(bg) = &opts.background {
                    see_through |= matches!(bg, Fill::Color(c) if c.a < 1.0);
                    cell = self.behind(cell, ShapeKind::Rect, bg.clone(), "RowBackground");
                }
                backed.push(opts.background.is_some());
                cells.push(cell);
                prev = Some((leading, opts.separator_hidden));
            }
        }
        let card_fill = Fill::Color(env.color("secondarySystemGroupedBackground"));
        if see_through && !plain {
            for (cell, backed) in cells.iter_mut().zip(backed) {
                if !backed {
                    *cell = self.behind(*cell, ShapeKind::Rect, card_fill.clone(), "RowBackground");
                }
            }
        }
        let rows = self.container(
            &format!("{p}/rows"),
            "VStack",
            Kind::Stack {
                axis: Axis::Vertical,
                alignment: Alignment::new(HAlign::Leading, VAlign::Center),
                spacing: Some(0.0),
            },
            cells,
        );
        let body = if plain {
            rows
        } else {
            let radius = if style == ListStyle::Grouped {
                0.0
            } else {
                m.card_radius
            };
            let shape = ShapeKind::RoundedRect {
                radius,
                continuous: true,
            };
            let card = if see_through {
                rows
            } else {
                self.behind(rows, shape, card_fill, "SectionBackground")
            };
            self.wrap(card, ".clipShape", Kind::Passthrough, Draw::Clip(shape))
        };
        let mut parts = Vec::new();
        let mut caption_env = env.clone();
        caption_env.in_list = false;
        caption_env.foreground = Some(Fill::Color(env.color("secondaryLabel")));
        let has_header = s.header.is_some();
        if let Some(h) = &s.header {
            let mut he = caption_env.clone();
            if plain {
                he.font = FontDesc {
                    base: Some(FontBase::Style(m.plain_header_style)),
                    ..FontDesc::default()
                };
                he.foreground = Some(Fill::Color(env.color("label")));
            } else {
                he.font = FontDesc {
                    base: Some(FontBase::Style(m.header_style)),
                    ..FontDesc::default()
                };
                if m.header_uppercase {
                    he.uppercase = Some(true);
                }
            }
            let kids = self.section_part(h, &he, &format!("{p}/header"));
            for k in kids {
                parts.push(if plain {
                    let k = self.padded(k, Insets::new(0.0, margin, 0.0, margin));
                    let k = self.wrap(
                        k,
                        ".frame",
                        Kind::FlexFrame(FlexFrame {
                            min_height: Some(m.plain_header_height),
                            alignment: Alignment::new(HAlign::Leading, VAlign::Center),
                            ..FlexFrame::default()
                        }),
                        Draw::None,
                    );
                    self.full_width(k, HAlign::Leading)
                } else {
                    let (top, bottom) = m.header_padding;
                    self.padded(k, Insets::new(top, margin, bottom, margin))
                });
            }
        }
        parts.push(body);
        let has_footer = s.footer.is_some();
        if let Some(f) = &s.footer {
            let mut fe = caption_env;
            fe.font = FontDesc {
                base: Some(FontBase::Style(m.footer_style)),
                ..FontDesc::default()
            };
            let kids = self.section_part(f, &fe, &format!("{p}/footer"));
            let (top, bottom) = m.footer_padding;
            for k in kids {
                parts.push(self.padded(k, Insets::new(top, margin, bottom, margin)));
            }
        }
        let section = self.container(
            p,
            "Section",
            Kind::Stack {
                axis: Axis::Vertical,
                alignment: Alignment::new(HAlign::Leading, VAlign::Center),
                spacing: Some(0.0),
            },
            parts,
        );
        // Space above a header-less section and below a footer-less one that is not the last.
        let empty = (m.empty_header_footer * self.scale).ceil() / self.scale.max(1.0);
        let (above, below) = if plain {
            (0.0, 0.0)
        } else {
            (
                match (has_header, first) {
                    (true, _) => 0.0,
                    (false, true) => m.content_inset,
                    (false, false) => empty,
                },
                if has_footer || last { 0.0 } else { empty },
            )
        };
        let card_margin = match style {
            ListStyle::InsetGrouped => margin,
            _ => 0.0,
        };
        self.padded(section, Insets::new(above, card_margin, below, card_margin))
    }

    /// A section header or footer: a string or a view.
    /// The action of a row whose content is a navigation link or a button (through
    /// single-child wrappers).
    fn row_action(&self, mut node: NodeId) -> Option<Action> {
        for _ in 0..16 {
            let n = self.tree.get(node)?;
            if n.tappable {
                let r = self.actions.get(&n.id)?;
                return match &r.action {
                    a @ (Action::Push { .. } | Action::Run { .. }) => Some(a.clone()),
                    _ => None,
                };
            }
            match n.children.as_slice() {
                [only] => node = *only,
                _ => return None,
            }
        }
        None
    }

    pub(crate) fn section_part(&mut self, v: &Value, env: &Env, p: &str) -> Vec<NodeId> {
        match v {
            Value::Str(s) => vec![self.text_node(&s.clone(), env, p)],
            other => self.build_arg(other, env, p),
        }
    }
}
