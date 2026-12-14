//! Matching SwiftPeek's frames with the simulator's, and the verdict for each view.
//!
//! Views are matched by identifier. An identifier used several times (inside a `ForEach`)
//! is matched in reading order: both sides are sorted by `y`, then `x`.

use swiftpeek_layout::Rect;

use crate::ours::OurFrame;
use crate::reference::RefFrame;

/// How close the frames must be.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tolerance {
    /// Every coordinate (ARCHITECTURE §6: ±0.5 pt).
    pub strict: f32,
    /// Views that draw text or symbols: x and width may differ by this many points…
    pub text_abs: f32,
    /// …or by this fraction of the width, whichever is larger (Inter is not SF Pro; the
    /// symbols are not SF Symbols). `y` and height stay strict: line heights must match.
    pub text_rel: f32,
}

impl Default for Tolerance {
    fn default() -> Self {
        Self {
            strict: 0.5,
            text_abs: 3.0,
            text_rel: 0.06,
        }
    }
}

/// What the comparison found for one view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Verdict {
    /// Within the strict tolerance.
    Exact,
    /// Within the text tolerance (x and width), strict on y and height.
    Text,
    /// Outside the tolerance.
    Drift,
    /// A drift (or a missing view) listed with its reason in the accepted drifts
    /// (`fixtures/conformance/accepted.txt`): not counted as a problem.
    Accepted,
    /// The simulator has the view, SwiftPeek does not.
    MissingOurs,
    /// SwiftPeek shows the view, the simulator did not record it.
    MissingReference,
    /// SwiftPeek has the view but nothing of it is on screen, and the simulator did not
    /// record it (a lazy row SwiftUI never created): not a drift.
    Offscreen,
}

impl Verdict {
    /// Every verdict, in report order.
    pub const ALL: [Self; 7] = [
        Self::Exact,
        Self::Text,
        Self::Drift,
        Self::Accepted,
        Self::MissingOurs,
        Self::MissingReference,
        Self::Offscreen,
    ];

    /// Name in reports.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Exact => "exact",
            Self::Text => "text",
            Self::Drift => "drift",
            Self::Accepted => "accepted",
            Self::MissingOurs => "missing-swiftpeek",
            Self::MissingReference => "missing-simulator",
            Self::Offscreen => "offscreen",
        }
    }
}

/// One compared view.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// Identifier.
    pub id: String,
    /// The simulator's frame.
    pub reference: Option<Rect>,
    /// SwiftPeek's frame.
    pub ours: Option<Rect>,
    /// The view draws text or symbols (text tolerance on x and width).
    pub text: bool,
    /// Verdict.
    pub verdict: Verdict,
    /// The probe and the accessibility frame of the simulator disagree by more than 1 pt:
    /// the reference frame may not be the view's (a container's identifier applies to its
    /// children's accessibility elements).
    pub ax_differs: bool,
    /// Why the drift is accepted ([`Verdict::Accepted`]).
    pub reason: Option<String>,
}

impl Entry {
    /// SwiftPeek minus simulator: `[x, y, width, height]`.
    #[must_use]
    pub fn delta(&self) -> Option<[f32; 4]> {
        let (o, r) = (self.ours?, self.reference?);
        Some([o.x - r.x, o.y - r.y, o.width - r.width, o.height - r.height])
    }
}

/// Compares the frames of one preview.
#[must_use]
pub fn compare(reference: &[RefFrame], ours: &[OurFrame], tol: &Tolerance) -> Vec<Entry> {
    let mut ids: Vec<&str> = Vec::new();
    for id in ours
        .iter()
        .map(|o| o.id.as_str())
        .chain(reference.iter().map(|r| r.id.as_str()))
    {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    let mut out = Vec::new();
    for id in ids {
        let mut refs: Vec<&RefFrame> = reference.iter().filter(|r| r.id == id).collect();
        let mut mine: Vec<&OurFrame> = ours.iter().filter(|o| o.id == id).collect();
        refs.sort_by(|a, b| reading_order(a.frame, b.frame));
        mine.sort_by(|a, b| reading_order(a.frame, b.frame));
        let text = mine.iter().any(|o| o.text);
        for i in 0..refs.len().max(mine.len()) {
            let r = refs.get(i);
            let o = mine.get(i);
            let verdict = match (r, o) {
                (Some(r), Some(o)) => judge(r.frame, o.frame, o.text, tol),
                (Some(_), None) => Verdict::MissingOurs,
                (None, Some(o)) if o.visible => Verdict::MissingReference,
                _ => Verdict::Offscreen,
            };
            out.push(Entry {
                id: id.to_owned(),
                reference: r.map(|r| r.frame),
                ours: o.map(|o| o.frame),
                text: o.map_or(text, |o| o.text),
                verdict,
                ax_differs: r.is_some_and(|r| r.ax.is_some_and(|ax| !close(ax, r.frame, 1.0))),
                reason: None,
            });
        }
    }
    out
}

/// The verdict for two frames of the same view.
#[must_use]
pub fn judge(reference: Rect, ours: Rect, text: bool, tol: &Tolerance) -> Verdict {
    if close(ours, reference, tol.strict) {
        return Verdict::Exact;
    }
    if text {
        let within = |d: f32, t: f32| d.abs() <= t + 1e-3;
        let slack = tol
            .text_abs
            .max(tol.text_rel * reference.width.max(ours.width));
        if within(ours.y - reference.y, tol.strict)
            && within(ours.height - reference.height, tol.strict)
            && within(ours.x - reference.x, slack)
            && within(ours.width - reference.width, slack)
        {
            return Verdict::Text;
        }
    }
    Verdict::Drift
}

fn close(a: Rect, b: Rect, t: f32) -> bool {
    let t = t + 1e-3;
    (a.x - b.x).abs() <= t
        && (a.y - b.y).abs() <= t
        && (a.width - b.width).abs() <= t
        && (a.height - b.height).abs() <= t
}

fn reading_order(a: Rect, b: Rect) -> std::cmp::Ordering {
    a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x))
}

/// One accepted drift: a view of a fixture (an id ending in `*` matches a prefix), on every
/// device or on one, with the reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcceptRule {
    /// Fixture path under `fixtures/` (`layout/L12_SafeArea.swift`).
    pub file: String,
    /// Identifier, or a prefix followed by `*`.
    pub id: String,
    /// Device id, or `None` for every device.
    pub device: Option<String>,
    /// Why the drift is accepted.
    pub reason: String,
}

/// The accepted drifts (`fixtures/conformance/accepted.txt`): drifts that are understood and
/// not fixed (the bundled Inter is not SF Pro, symbol metrics, a documented decision). With
/// them, `cargo xtask conformance compare --fail-on-drift` fails only on new drifts.
///
/// One rule per line: `<file> <id> [<device>] <reason>`; `#` starts a comment.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Accepted {
    /// The rules, in file order.
    pub rules: Vec<AcceptRule>,
}

impl Accepted {
    /// Parses the list (malformed lines are skipped: the list only ever relaxes verdicts).
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let mut rules = Vec::new();
        for line in text.lines() {
            let line = line.split('#').next().unwrap_or("").trim();
            let mut parts = line.splitn(3, char::is_whitespace);
            let (Some(file), Some(id), Some(rest)) = (parts.next(), parts.next(), parts.next())
            else {
                continue;
            };
            let rest = rest.trim();
            let (device, reason) = match rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
                Some((d, r)) => (Some(d.trim().to_owned()), r.trim()),
                None => (None, rest),
            };
            if reason.is_empty() {
                continue;
            }
            rules.push(AcceptRule {
                file: file.to_owned(),
                id: id.to_owned(),
                device,
                reason: reason.to_owned(),
            });
        }
        Self { rules }
    }

    /// The reason a drift of view `id` in `file` on `device` is accepted.
    #[must_use]
    pub fn reason(&self, device: &str, file: &str, id: &str) -> Option<&str> {
        self.rules
            .iter()
            .find(|r| {
                r.file == file
                    && r.device.as_deref().is_none_or(|d| d == device)
                    && match r.id.strip_suffix('*') {
                        Some(prefix) => id.starts_with(prefix),
                        None => r.id == id,
                    }
            })
            .map(|r| r.reason.as_str())
    }
}
