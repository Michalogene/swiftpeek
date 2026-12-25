//! Texts with several styles (ADR-0037): Markdown, `Text + Text`, `Text("\(Text("4").bold())")`,
//! `AttributedString`, images among the words. A text is read as a list of [`Part`]s, each in
//! its own environment, then drawn as one paragraph with [`TextRun`]s.

use std::rc::Rc;

use swiftpeek_interp::markdown::{BOLD, CODE, ITALIC, LINK, STRIKE, styles, unmarked};
use swiftpeek_interp::value::NativeValue;
use swiftpeek_interp::{Interp, Value};
use swiftpeek_layout::{Kind, VAlign};
use swiftpeek_text::Design;

use crate::build::{Builder, Env, member_name, quote, struct_field};
use crate::tree::{Draw, Fill, NodeId, TextDraw, TextRun, ViewNode, num};

/// Texts in texts in texts…
const MAX_DEPTH: usize = 200;

/// A part of a text with one style.
pub(crate) struct Part {
    text: String,
    env: Env,
    background: Option<Fill>,
}

impl Part {
    fn run(&self, end: usize) -> TextRun {
        TextRun {
            end,
            font: self.env.font_spec(),
            fill: self.env.foreground_fill(),
            underline: self.env.underline,
            strikethrough: self.env.strikethrough,
            line_fills: self.env.line_fills.clone(),
            line_patterns: self.env.line_patterns,
            background: self.background.clone(),
        }
    }
}

/// `env` with the style of a Markdown mark.
fn marked_env(env: &Env, style: u8) -> Env {
    let mut e = env.clone();
    if style & BOLD != 0 {
        e.font.weight = Some(e.font.weight.unwrap_or(400.0).max(700.0));
    }
    if style & ITALIC != 0 {
        e.font.italic = true;
    }
    if style & CODE != 0 {
        e.font.design = Some(Design::Monospaced);
    }
    if style & STRIKE != 0 {
        e.strikethrough = true;
    }
    if style & LINK != 0 {
        e.foreground = Some(Fill::Color(e.accent()));
    }
    e
}

/// The modifiers of `Text` that change how it is drawn.
fn is_text_style(member: &str) -> bool {
    matches!(
        member,
        "font"
            | "fontWeight"
            | "fontDesign"
            | "bold"
            | "italic"
            | "monospaced"
            | "monospacedDigit"
            | "strikethrough"
            | "underline"
            | "kerning"
            | "tracking"
            | "foregroundColor"
            | "foregroundStyle"
            | "textCase"
    )
}

impl Builder<'_> {
    /// A `Text` value.
    pub(crate) fn text_view(&mut self, n: &NativeValue, env: &Env, path: &str) -> NodeId {
        let mut parts = Vec::new();
        self.parts_of_text(n, env, path, 0, &mut parts);
        self.paragraph(parts, env, path)
    }

    /// A text leaf. The Markdown marks of a localized string are drawn.
    pub(crate) fn text_node(&mut self, text: &str, env: &Env, path: &str) -> NodeId {
        let mut parts = Vec::new();
        self.parts_of_string(text, env, path, 0, &mut parts);
        self.paragraph(parts, env, path)
    }

    fn parts_of_string(
        &mut self,
        text: &str,
        env: &Env,
        path: &str,
        depth: usize,
        out: &mut Vec<Part>,
    ) {
        for (piece, style) in styles(text) {
            let styled = (style != 0).then(|| marked_env(env, style));
            let env = styled.as_ref().unwrap_or(env);
            let mut from = 0;
            for (i, c) in piece.char_indices() {
                let Some(Value::Native(inner)) = self.interp.text_in_text(c).cloned() else {
                    continue;
                };
                out.extend(part(piece.get(from..i), env));
                from = i + c.len_utf8();
                if depth < MAX_DEPTH {
                    self.parts_of_text(&inner, env, path, depth + 1, out);
                }
            }
            out.extend(part(piece.get(from..), env));
        }
    }

    fn parts_of_text(
        &mut self,
        n: &NativeValue,
        env: &Env,
        path: &str,
        depth: usize,
        out: &mut Vec<Part>,
    ) {
        if depth >= MAX_DEPTH {
            return;
        }
        if let Some(recv) = &n.recv {
            let changed = is_text_style(&n.member).then(|| {
                let mut e = env.clone();
                self.environment_change(n, env, &mut e, path);
                e
            });
            let inner = changed.as_ref().unwrap_or(env);
            let rhs = (&*n.member == "+").then(|| n.arg("rhs")).flatten();
            for v in std::iter::once(recv).chain(rhs) {
                match v {
                    Value::Native(t) => self.parts_of_text(t, inner, path, depth + 1, out),
                    other => {
                        let text = text_of_value(self.interp, other);
                        out.extend(part(Some(&text), inner));
                    }
                }
            }
            return;
        }
        if let Some(a) = n.arg("attributed")
            && let Some(Value::Array(parts)) = struct_field(a, "_parts")
        {
            for p in parts.iter() {
                self.attributed_part(p, env, path, out);
            }
            return;
        }
        let text = base_text(self.interp, n);
        // `Text(verbatim:)` and texts without marks are one part.
        self.parts_of_string(&text, env, path, depth, out);
    }

    /// A part of an `AttributedString` (`_AttributedPart` of the prelude).
    fn attributed_part(&mut self, p: &Value, env: &Env, path: &str, out: &mut Vec<Part>) {
        let (Some(Value::Str(text)), Some(attributes)) =
            (struct_field(p, "text"), struct_field(p, "attributes"))
        else {
            return;
        };
        let attribute = |name: &str| {
            struct_field(attributes, name)
                .filter(|v| !matches!(v, Value::Nil))
                .cloned()
        };
        let mut e = env.clone();
        for (field, modifier) in [
            ("font", "font"),
            ("foregroundColor", "foregroundColor"),
            ("kern", "kerning"),
            ("tracking", "tracking"),
            ("underlineStyle", "underline"),
            ("strikethroughStyle", "strikethrough"),
        ] {
            let Some(v) = attribute(field) else {
                continue;
            };
            let part = |name: &str| match &v {
                Value::Native(style) => style.arg(name).cloned(),
                _ => None,
            };
            let named = ["color", "pattern"].map(|name| (Rc::from(name), part(name)));
            let mut args = vec![(Rc::from("_"), v)];
            args.extend(named.into_iter().filter_map(|(l, v)| Some((l, v?))));
            let n = NativeValue {
                ty: Rc::from("Text"),
                member: Rc::from(modifier),
                recv: None,
                args,
                site: None,
            };
            let outer = e.clone();
            self.environment_change(&n, &outer, &mut e, path);
        }
        let mut style = 0;
        if let Some(intent) = attribute("inlinePresentationIntent")
            && let Some(Value::Int(bits)) = struct_field(&intent, "rawValue")
        {
            for (bit, mark) in [(1, ITALIC), (2, BOLD), (4, CODE), (32, STRIKE)] {
                if bits & bit != 0 {
                    style |= mark;
                }
            }
        }
        if attribute("link").is_some() && attribute("foregroundColor").is_none() {
            style |= LINK;
        }
        let background = attribute("backgroundColor").and_then(|c| self.fill_of(&c, env));
        out.push(Part {
            text: unmarked(text),
            env: marked_env(&e, style),
            background,
        });
    }

    /// Draws the parts of a text whose own environment is `env`.
    fn paragraph(&mut self, mut parts: Vec<Part>, env: &Env, path: &str) -> NodeId {
        for p in &mut parts {
            match p.env.uppercase {
                Some(true) => p.text = p.text.to_uppercase(),
                Some(false) => p.text = p.text.to_lowercase(),
                None => {}
            }
        }
        if parts.iter().any(|p| {
            p.text
                .chars()
                .any(|c| self.interp.image_in_text(c).is_some())
        }) {
            return self.text_with_images(parts, env, path);
        }
        let mut text = String::new();
        let mut runs: Vec<TextRun> = Vec::new();
        for p in &parts {
            text.push_str(&p.text);
            let run = p.run(text.len());
            match runs.last_mut() {
                Some(last)
                    if *last
                        == (TextRun {
                            end: last.end,
                            ..run.clone()
                        }) =>
                {
                    last.end = run.end;
                }
                _ => runs.push(run),
            }
        }
        // One style: it is the one of the text.
        let own = Part {
            text: String::new(),
            env: env.clone(),
            background: None,
        };
        let whole = match runs.as_slice() {
            [only] if only.background.is_none() => runs.pop(),
            _ => None,
        }
        .unwrap_or_else(|| own.run(0));
        let mut n = ViewNode::new(
            format!("{path}:Text"),
            "Text",
            Kind::Leaf,
            Draw::Text(TextDraw {
                text: text.clone(),
                font: whole.font,
                fill: whole.fill.clone(),
                align: env.resolved_text_align(),
                line_limit: env.line_limit,
                min_scale: env.min_scale,
                underline: whole.underline,
                strikethrough: whole.strikethrough,
                line_fills: whole.line_fills.clone(),
                line_patterns: whole.line_patterns,
                runs: runs.clone(),
            }),
        );
        n.props.push((String::new(), quote(&text)));
        if !runs.is_empty() {
            n.props
                .push(("styled".to_owned(), describe_runs(&text, &runs, &whole)));
        }
        self.push(n)
    }

    /// A text with images in it: its parts in a row, on one baseline (the images do not flow
    /// from line to line with the words).
    fn text_with_images(&mut self, parts: Vec<Part>, env: &Env, path: &str) -> NodeId {
        let mut kids = Vec::new();
        let mut row: Vec<Part> = Vec::new();
        let mut plain = String::new();
        let mut at = 0;
        for p in parts {
            let mut from = 0;
            for (i, c) in p.text.char_indices() {
                let Some(image) = self.interp.image_in_text(c).cloned() else {
                    plain.push(c);
                    continue;
                };
                row.extend(part(p.text.get(from..i), &p.env));
                from = i + c.len_utf8();
                if !row.is_empty() {
                    let words = std::mem::take(&mut row);
                    kids.push(self.paragraph(words, env, &format!("{path}/{}", at + i)));
                }
                kids.extend(self.build(&image, &p.env, &format!("{path}/{}/image", at + i)));
            }
            at += p.text.len();
            row.extend(part(p.text.get(from..), &p.env));
        }
        if !row.is_empty() {
            kids.push(self.paragraph(row, env, &format!("{path}/end")));
        }
        let id = self.hstack(
            &format!("{path}:Text"),
            kids,
            Some(0.0),
            VAlign::FirstBaseline,
        );
        if let Some(n) = self.tree.nodes.get_mut(id) {
            n.name = "Text".to_owned();
            n.props = vec![(String::new(), quote(plain.trim()))];
        }
        id
    }
}

fn part(text: Option<&str>, env: &Env) -> Option<Part> {
    text.filter(|t| !t.is_empty()).map(|t| Part {
        text: t.to_owned(),
        env: env.clone(),
        background: None,
    })
}

/// `"Rain" bold, " today"`: the parts of a text and what each changes of the style `base`.
fn describe_runs(text: &str, runs: &[TextRun], base: &TextRun) -> String {
    let mut from = 0;
    let mut out = Vec::new();
    for r in runs {
        let mut s = quote(text.get(from..r.end).unwrap_or_default());
        from = r.end;
        let mut add = |on: bool, what: &str| {
            if on {
                s.push(' ');
                s.push_str(what);
            }
        };
        let (f, b) = (&r.font, &base.font);
        add(
            (f.size - b.size).abs() > 0.01,
            &format!("{} pt", num(f.size)),
        );
        add(
            (f.weight - b.weight).abs() > 0.5,
            &if f.weight >= 700.0 && f.weight < 800.0 {
                "bold".to_owned()
            } else {
                format!("weight {}", num(f.weight))
            },
        );
        add(f.italic && !b.italic, "italic");
        add(
            f.design != b.design,
            match f.design {
                Design::Monospaced => "monospaced",
                Design::Rounded => "rounded",
                Design::Serif => "serif",
                Design::Default => "default design",
            },
        );
        add(r.underline, "underline");
        add(r.strikethrough, "strikethrough");
        add(r.fill != base.fill, &r.fill.describe());
        add(r.background.is_some(), "highlighted");
        out.push(s);
    }
    out.join(", ")
}

/// The string a `Text` shows for a value.
pub(crate) fn text_of_value(interp: &mut Interp, v: &Value) -> String {
    match v {
        Value::Str(s) => plain(interp, s, 0),
        Value::Native(n) if &*n.ty == "Text" => text_content(interp, n),
        other => interp.display_string(other),
    }
}

/// The string of a `Text` native (all initializers, concatenations, modified texts), without
/// its styles.
pub(crate) fn text_content(interp: &mut Interp, n: &NativeValue) -> String {
    content_at(interp, n, 0)
}

fn content_at(interp: &mut Interp, n: &NativeValue, depth: usize) -> String {
    if depth >= MAX_DEPTH {
        return String::new();
    }
    let Some(recv) = n.recv.as_ref() else {
        let text = base_text(interp, n);
        return plain(interp, &text, depth);
    };
    let rhs = (&*n.member == "+").then(|| n.arg("rhs")).flatten();
    let mut out = String::new();
    for v in std::iter::once(recv).chain(rhs) {
        match v {
            Value::Native(t) => out.push_str(&content_at(interp, t, depth + 1)),
            other => out.push_str(&text_of_value(interp, other)),
        }
    }
    out
}

/// `text` without marks, the texts in it written.
fn plain(interp: &mut Interp, text: &str, depth: usize) -> String {
    let text = unmarked(text);
    if text.is_ascii() || !text.chars().any(|c| interp.text_in_text(c).is_some()) {
        return text;
    }
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match interp.text_in_text(c).cloned() {
            Some(Value::Native(n)) => out.push_str(&content_at(interp, &n, depth + 1)),
            _ => out.push(c),
        }
    }
    out
}

/// What an initializer of `Text` shows, with the marks of a localized text.
fn base_text(interp: &mut Interp, n: &NativeValue) -> String {
    for key in ["content", "key", "verbatim", "attributed"] {
        if let Some(v) = n.arg(key) {
            return match v {
                Value::Str(s) => s.to_string(),
                Value::Struct(_) if let Some(Value::Array(parts)) = struct_field(v, "_parts") => {
                    parts
                        .iter()
                        .filter_map(|p| match struct_field(p, "text") {
                            Some(Value::Str(s)) => Some(&**s),
                            _ => None,
                        })
                        .collect()
                }
                other => match interp.inline_image(other) {
                    Some(c) => c.to_string(),
                    None => interp.display_string(other),
                },
            };
        }
    }
    if let (Some(input), Some(format)) = (n.arg("input"), n.arg("format")) {
        return interp.format_value(input, format);
    }
    if let (Some(date), Some(style)) = (n.arg("date"), n.arg("style")) {
        // `Text(date, style:)`: `.time` "9:41 AM", `.date` "June 9, 2025".
        let formatted = match member_name(Some(style)).as_deref() {
            Some("time") => interp.format_date(date, None, Some("shortened")),
            Some("date") => interp.format_date(date, Some("long"), None),
            _ => None,
        };
        return formatted.unwrap_or_else(|| interp.format_value(date, style));
    }
    if let Some(interval) = n.arg("timerInterval") {
        let down = !matches!(n.arg("countsDown"), Some(Value::Bool(false)));
        if let Some(text) = interp.timer_text(interval, down) {
            return text;
        }
    }
    if let Some(v) = n.args.first().map(|a| &a.1) {
        return match interp.inline_image(v) {
            Some(c) => c.to_string(),
            None => interp.display_string(v),
        };
    }
    String::new()
}
