//! The geometric checks: touch targets, safe area, offscreen content, truncated text and
//! overlaps.

use swiftpeek_index::Severity;
use swiftpeek_layout::Rect;
use swiftpeek_runtime::visible::intersect;
use swiftpeek_runtime::{Draw, NodeId};

use crate::context::{Context, pt, short};
use crate::{Finding, MIN_TOUCH, OFFSCREEN, OVERLAP, SAFE_AREA, TEXT_TRUNCATED, TOUCH_TARGET};

/// Tolerance of size comparisons, in points.
const SLACK: f32 = 0.5;
/// Most candidates compared pairwise by the overlap check.
const MAX_PAIRWISE: usize = 1500;

#[allow(clippy::too_many_arguments)] // One call shape for every check.
fn finding(
    cx: &Context<'_>,
    code: &'static str,
    severity: Severity,
    node: NodeId,
    rect: Rect,
    tag: String,
    message: String,
    hint: &str,
) -> Finding {
    Finding {
        code,
        severity,
        message,
        hint: (!hint.is_empty()).then(|| hint.to_owned()),
        node,
        rect,
        tag,
        source: cx.source(node),
    }
}

/// Nodes a user can see or act on: text, symbols, images, placeholders, tappable views and
/// text fields.
fn is_content(cx: &Context<'_>, id: NodeId) -> bool {
    cx.node(id).is_some_and(|n| {
        n.tappable
            || matches!(
                n.draw,
                Draw::Text(_) | Draw::Symbol { .. } | Draw::Image { .. } | Draw::Placeholder { .. }
            )
            || matches!(n.name.as_str(), "TextField" | "SecureField" | "TextEditor")
    })
}

/// A button drawn with a system style (`.bordered`, `.borderedProminent`…): its size is the
/// system's control size (`.controlSize(.large)` makes it taller).
fn system_styled(cx: &Context<'_>, id: NodeId) -> bool {
    let mut stack = vec![(id, 0usize)];
    while let Some((i, depth)) = stack.pop() {
        let Some(n) = cx.node(i) else { continue };
        if n.name == "ButtonBackground" {
            return true;
        }
        if depth < 4 {
            stack.extend(n.children.iter().map(|&c| (c, depth + 1)));
        }
    }
    false
}

/// `hig.touch-target`: tappable views of the app smaller than 44 × 44 pt.
pub(crate) fn touch_targets(cx: &Context<'_>) -> Vec<Finding> {
    let mut out = Vec::new();
    for &id in &cx.order {
        let Some(n) = cx.node(id) else { continue };
        if !n.tappable
            || !cx.is(&cx.top, id)
            || cx.is(&cx.chrome, id)
            || cx.is(&cx.control, id)
            || cx.is(&cx.field, id)
            || cx.is(&cx.disabled, id)
            || system_styled(cx, id)
        {
            continue;
        }
        let Some(vis) = cx.visible(id) else { continue };
        // The hit area is the laid-out frame (a row half scrolled out is still 44 pt high);
        // in a list, the whole row reacts.
        let f = match cx.row.get(id).copied().flatten() {
            Some(row) => cx.frame(row),
            None => cx.frame(id),
        };
        if f.width + SLACK >= MIN_TOUCH && f.height + SLACK >= MIN_TOUCH {
            continue;
        }
        let size = format!("{}×{}", pt(f.width), pt(f.height));
        out.push(finding(
            cx,
            TOUCH_TARGET,
            Severity::Warning,
            id,
            vis,
            size.clone(),
            format!(
                "{} is {size} pt; touch targets should be at least 44×44 pt.",
                cx.describe(id)
            ),
            "Give it a larger hit area: `.padding()`, or `.frame(minWidth: 44, minHeight: 44)` with `.contentShape(Rectangle())`.",
        ));
    }
    out
}

/// `hig.safe-area`: text, symbols and controls under the Dynamic Island, the status bar or
/// the home indicator (scrolled content passes under bars by design and is left out).
pub(crate) fn safe_area(cx: &Context<'_>) -> Vec<Finding> {
    let mut out = Vec::new();
    let mut reported: Vec<NodeId> = Vec::new();
    let island = cx.island();
    let home = cx.home_indicator();
    let status = cx.status_bar();
    for &id in &cx.order {
        let Some(n) = cx.node(id) else { continue };
        let relevant = n.tappable
            || matches!(n.draw, Draw::Text(_) | Draw::Symbol { .. })
            || matches!(n.name.as_str(), "TextField" | "SecureField" | "TextEditor");
        if !relevant
            || !cx.is(&cx.top, id)
            || cx.is(&cx.chrome, id)
            || cx.is(&cx.scrolled, id)
            || cx.ancestor_in(&reported, id)
        {
            continue;
        }
        let Some(vis) = cx.visible(id) else { continue };
        if vis.width <= SLACK || vis.height <= SLACK {
            continue;
        }
        let overlap = |r: Option<Rect>| {
            r.and_then(|r| intersect(r, vis))
                .filter(|i| i.width > SLACK && i.height > SLACK)
        };
        let (what, tag, area) = if let Some((i, name)) =
            island.and_then(|(r, name)| overlap(Some(r)).map(|i| (i, name)))
        {
            (name, "island", i)
        } else if let Some(i) = overlap(Some(Rect::new(0.0, 0.0, cx.r.list.size.width, status))) {
            ("the status bar", "status bar", i)
        } else if let Some(i) =
            overlap(home).filter(|_| !cx.scroll_axes.get(id).is_some_and(|a| a.1))
        {
            // Content of a vertical scroll view passes under the home indicator by design.
            ("the home indicator", "home", i)
        } else {
            continue;
        };
        reported.push(id);
        out.push(finding(
            cx,
            SAFE_AREA,
            Severity::Warning,
            id,
            area,
            tag.to_owned(),
            format!("{} is drawn under {what}.", cx.describe(id)),
            "Keep content inside the safe area: remove `.ignoresSafeArea()` from it (keep it on the background only) or add padding.",
        ));
    }
    out
}

/// `hig.offscreen`: content that the screen cuts and no scroll view can bring into view.
pub(crate) fn offscreen(cx: &Context<'_>) -> Vec<Finding> {
    let mut out = Vec::new();
    let mut reported: Vec<NodeId> = Vec::new();
    let screen = cx.r.list.size;
    for &id in &cx.order {
        if !is_content(cx, id)
            || !cx.is(&cx.top, id)
            || cx.is(&cx.chrome, id)
            || cx.ancestor_in(&reported, id)
        {
            continue;
        }
        // The part the view's own clips let through; clipped away entirely: not the screen's
        // doing.
        let Some(f) = cx.shaped.get(id).copied().flatten() else {
            continue;
        };
        let (h, v) = cx.scroll_axes.get(id).copied().unwrap_or((false, false));
        let mut edges = Vec::new();
        let mut worst = 0.0f32;
        let mut note = |past: f32, edge: &'static str, axis_scrolls: bool| {
            if past > 1.0 && !axis_scrolls {
                edges.push(edge);
                worst = worst.max(past);
            }
        };
        note(-f.x, "left", h);
        note(f.max_x() - screen.width, "right", h);
        note(-f.y, "top", v);
        note(f.max_y() - screen.height, "bottom", v);
        if edges.is_empty() {
            continue;
        }
        reported.push(id);
        let vis = cx.visible(id);
        let (tag, text) = match vis {
            None => (
                "offscreen".to_owned(),
                format!("{} is entirely off screen", cx.describe(id)),
            ),
            Some(_) => (
                format!("{} pt", pt(worst.ceil())),
                format!(
                    "{} extends {} pt past the {} of the screen",
                    cx.describe(id),
                    pt(worst),
                    match edges.as_slice() {
                        [one] => format!("{one} edge"),
                        many => format!("{} edges", many.join(" and ")),
                    }
                ),
            ),
        };
        out.push(finding(
            cx,
            OFFSCREEN,
            Severity::Warning,
            id,
            vis.unwrap_or(f),
            tag,
            format!("{text} and no scroll view can bring it into view."),
            "Let it shrink or wrap (flexible frames, `.lineLimit(nil)`, `ViewThatFits`), or put it in a `ScrollView`.",
        ));
    }
    out
}

/// `hig.text-truncated`: text drawn with "…", and text cut by a clip (not by a scroll view
/// or the screen).
pub(crate) fn truncated(cx: &Context<'_>) -> Vec<Finding> {
    let mut out = Vec::new();
    for &id in &cx.order {
        let Some(n) = cx.node(id) else { continue };
        let Draw::Text(t) = &n.draw else { continue };
        if !cx.is(&cx.top, id) {
            continue;
        }
        let Some(vis) = cx.visible(id) else { continue };
        let text = short(&t.text, 40);
        if cx.r.truncated.contains(&id) {
            // A line limit asks for truncation; a frame too short for the paragraph does not.
            let (severity, why, hint) = match t.line_limit {
                Some(l) => (
                    Severity::Info,
                    format!("by its `.lineLimit({l})`"),
                    "Check that the visible part still makes sense, or allow more lines.",
                ),
                None if cx.is(&cx.chrome, id) => (
                    Severity::Info,
                    "to fit the bar".to_owned(),
                    "Use a shorter title.",
                ),
                None => (
                    Severity::Warning,
                    "because its frame is too short".to_owned(),
                    "Let the text grow: remove the fixed height or use `.fixedSize(horizontal: false, vertical: true)`.",
                ),
            };
            out.push(finding(
                cx,
                TEXT_TRUNCATED,
                severity,
                id,
                vis,
                "…".to_owned(),
                format!("Text “{text}” is truncated {why}."),
                hint,
            ));
            continue;
        }
        let Some(open) = cx.visible_scroll.get(id).copied().flatten() else {
            continue;
        };
        if open.width - vis.width > 1.0 || open.height - vis.height > 1.0 {
            out.push(finding(
                cx,
                TEXT_TRUNCATED,
                Severity::Warning,
                id,
                vis,
                "cut".to_owned(),
                format!(
                    "Text “{text}” is cut by a clip: {}×{} pt of its {}×{} pt are visible.",
                    pt(vis.width),
                    pt(vis.height),
                    pt(open.width),
                    pt(open.height)
                ),
                "Make the clipped frame larger, or remove `.clipped()` / `.clipShape` from around the text.",
            ));
        }
    }
    out
}

/// `hig.overlap`: texts drawn over other texts, and tappable views whose hit areas overlap.
pub(crate) fn overlaps(cx: &Context<'_>) -> Vec<Finding> {
    let mut texts: Vec<(NodeId, Rect, &str)> = Vec::new();
    let mut taps: Vec<(NodeId, Rect)> = Vec::new();
    for &id in &cx.order {
        let Some(n) = cx.node(id) else { continue };
        if !cx.is(&cx.top, id) || cx.is(&cx.chrome, id) {
            continue;
        }
        let Some(vis) = cx.visible(id) else { continue };
        if vis.width <= 1.0 || vis.height <= 1.0 {
            continue;
        }
        if let Draw::Text(t) = &n.draw
            && !t.text.trim().is_empty()
            && texts.len() < MAX_PAIRWISE
        {
            texts.push((id, vis, t.text.as_str()));
        }
        if n.tappable && !cx.is(&cx.control, id) && taps.len() < MAX_PAIRWISE {
            taps.push((id, vis));
        }
    }
    let mut out = Vec::new();
    let mut flagged: Vec<NodeId> = Vec::new();
    for (j, &(b, rb, tb)) in texts.iter().enumerate() {
        for &(a, ra, ta) in texts.iter().take(j) {
            // The same string twice is a deliberate effect (outline, shadow, glow).
            if ta == tb || flagged.contains(&b) {
                continue;
            }
            let Some(i) = intersect(ra, rb).filter(|i| i.width > 1.0 && i.height > 1.0) else {
                continue;
            };
            flagged.push(b);
            out.push(finding(
                cx,
                OVERLAP,
                Severity::Warning,
                b,
                i,
                "overlap".to_owned(),
                format!(
                    "{} is drawn over {} ({}×{} pt overlap).",
                    cx.describe(b),
                    cx.describe(a),
                    pt(i.width),
                    pt(i.height)
                ),
                "Lay them out in a stack instead of a `ZStack` / `.offset`, or add spacing.",
            ));
        }
    }
    for (j, &(b, rb)) in taps.iter().enumerate() {
        for &(a, ra) in taps.iter().take(j) {
            if flagged.contains(&b) || cx.is_ancestor(a, b) || cx.is_ancestor(b, a) {
                continue;
            }
            let Some(i) = intersect(ra, rb).filter(|i| i.width * i.height > 4.0) else {
                continue;
            };
            flagged.push(b);
            out.push(finding(
                cx,
                OVERLAP,
                Severity::Warning,
                b,
                i,
                "overlap".to_owned(),
                format!(
                    "The hit areas of {} and {} overlap ({}×{} pt); taps there go to the one on top.",
                    cx.describe(a),
                    cx.describe(b),
                    pt(i.width),
                    pt(i.height)
                ),
                "Separate the controls (spacing, padding) so each tap has one clear target.",
            ));
        }
    }
    out.sort_by_key(|f| cx.order.iter().position(|&o| o == f.node));
    out
}
