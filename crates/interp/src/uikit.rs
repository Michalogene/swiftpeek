//! The UIKit values that need the engine: the numbers of a color, the size of an image, the
//! colors of a `dynamicProvider`.

use std::rc::Rc;

use swiftpeek_syntax::Span;

use crate::geometry::size_value;
use crate::interp::Interp;
use crate::stdlib::Args;
use crate::value::{NativeValue, Str, Value};

/// The internal functions of this module the prelude calls.
pub(crate) const BUILTINS: &[&str] = &[
    "_rgba",
    "_isDark",
    "_plainMarkdown",
    "_openURL",
    "_screenSize",
    "_screenScale",
];

impl Interp {
    /// Calls one of [`BUILTINS`].
    pub(crate) fn uikit_builtin(&mut self, name: &str, args: &Args) -> Value {
        let first = args.first().map_or(&Value::Nil, |(_, v)| v);
        match name {
            "_rgba" => {
                let dark = self.is_dark(args.get(1).map(|(_, v)| v));
                let c = self
                    .styles
                    .as_ref()
                    .and_then(|s| (s.color)(first, dark))
                    .unwrap_or([0.0, 0.0, 0.0, 1.0]);
                Value::array(c.into_iter().map(Value::Double).collect())
            }
            "_isDark" => Value::Bool(self.is_dark(None)),
            "_openURL" => {
                let url = crate::describe::description(first);
                self.requests.push(crate::host::HostRequest::OpenUrl(url));
                Value::Void
            }
            "_screenSize" => {
                let (w, h) = self.config.screen;
                size_value(w, h)
            }
            "_screenScale" => Value::Double(self.config.screen_scale),
            _ => match first {
                Value::Str(s) => Value::str(&plain_markdown(s)),
                other => other.clone(),
            },
        }
    }

    /// Whether the appearance is dark in `environment` (default: around the view evaluated).
    fn is_dark(&mut self, environment: Option<&Value>) -> bool {
        let values = match environment {
            Some(v @ Value::Struct(_)) => v.clone(),
            _ => self.environment_values(),
        };
        let scheme = self
            .environment_override(&values, "colorScheme")
            .or_else(|| self.device_value("colorScheme"));
        matches!(scheme, Some(Value::Native(n)) if &*n.member == "dark")
    }

    /// The colors a `UIColor(dynamicProvider:)` gives in the light and dark appearances (a
    /// value the engine resolves without running code).
    pub(crate) fn dynamic_color(&mut self, provider: &Value) -> Vec<(Str, Value)> {
        let ctx = self.file_ctx(0);
        ["light", "dark"]
            .into_iter()
            .map(|style| {
                let case = vec![Value::str(style)];
                let traits = self.prelude_call("_traits", case, Span::default(), &ctx);
                let traits = self.settle(traits, 0, Span::default());
                let color = self.call_closure(provider, vec![traits]);
                (Rc::from(style), color)
            })
            .collect()
    }

    /// Members of registry values only the engine knows (`uiImage.size`).
    pub(crate) fn styled_member(&self, n: &NativeValue, v: &Value, name: &str) -> Option<Value> {
        if &*n.ty != "UIImage" || name != "size" {
            return None;
        }
        let (w, h) = self.styles.as_ref().and_then(|s| (s.image)(v))?;
        Some(size_value(w, h))
    }
}

/// `s` without the marks of inline Markdown: `**bold**`, `_italic_`, `` `code` ``,
/// `[text](url)`.
fn plain_markdown(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        let next = chars.get(i + 1).copied();
        let before = i.checked_sub(1).and_then(|j| chars.get(j)).copied();
        match c {
            '\\' if next.is_some_and(|n| n.is_ascii_punctuation()) => {
                out.extend(next);
                i += 1;
            }
            '*' | '`' => {
                // A mark touches a word; `2 * 3` keeps its star.
                let lone =
                    before.is_none_or(char::is_whitespace) && next.is_none_or(char::is_whitespace);
                if lone {
                    out.push(c);
                }
            }
            '_' => {
                let word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
                if word(before) && word(next) {
                    out.push(c);
                }
            }
            '~' if next == Some('~') => i += 1,
            '[' => {
                let rest = chars.get(i + 1..).unwrap_or_default();
                let close = rest.iter().position(|&c| c == ']');
                let link = close.and_then(|end| {
                    if rest.get(end + 1) != Some(&'(') {
                        return None;
                    }
                    let tail = rest.get(end + 2..)?;
                    let stop = tail.iter().position(|&c| c == ')')?;
                    Some((end, end + 2 + stop))
                });
                match link {
                    Some((end, stop)) => {
                        let text: String = rest.iter().take(end).collect();
                        out.push_str(&plain_markdown(&text));
                        i += 1 + stop;
                    }
                    None => out.push(c),
                }
            }
            _ => out.push(c),
        }
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::plain_markdown;

    #[test]
    fn markdown_marks_are_removed() {
        assert_eq!(plain_markdown("**Bold** and _it_"), "Bold and it");
        assert_eq!(plain_markdown("2 * 3 snake_case"), "2 * 3 snake_case");
        assert_eq!(
            plain_markdown("See [the *site*](https://a.b)!"),
            "See the site!"
        );
        assert_eq!(plain_markdown("[x] `code` \\*"), "[x] code *");
        assert_eq!(plain_markdown("[open](never"), "[open](never");
    }
}
