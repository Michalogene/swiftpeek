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
    "_markdown",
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
            // `_markdown(text, blocks)`: its parts, as `(text, style, link)`.
            _ => {
                let pieces = match (first, args.get(1).map(|(_, v)| v)) {
                    (Value::Str(s), Some(Value::Bool(true))) => crate::markdown::parse_blocks(s),
                    (Value::Str(s), _) => crate::markdown::parse_inline(s),
                    _ => Vec::new(),
                };
                let part = |p: crate::markdown::Piece| {
                    let link = p.link.map_or(Value::Nil, |l| Value::str(&l));
                    Value::tuple(vec![
                        (None, Value::str(&p.text)),
                        (None, Value::Int(i64::from(p.style))),
                        (None, link),
                    ])
                };
                Value::array(pieces.into_iter().map(part).collect())
            }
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
