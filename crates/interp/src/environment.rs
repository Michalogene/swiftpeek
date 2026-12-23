//! `EnvironmentValues` (ADR-0031): what `@Environment(\.key)` reads. The keys of the project
//! and the values set by `.environment(_:_:)` live in a value of the prelude's struct
//! `EnvironmentValues`, which the runtime passes down the tree; what the device says
//! (`\.colorScheme`, `\.locale`…) comes from the session.

use std::rc::Rc;

use swiftpeek_syntax::Span;
use swiftpeek_syntax::ast::{ExprKind, KeyPathComponent};

use crate::interp::{Ctx, Interp, R};
use crate::program::{FileId, StoredProp, Wrapper};
use crate::value::{BindingValue, PathComp, Str, StructValue, Value};

/// The struct of the prelude.
const VALUES: &str = "EnvironmentValues";

impl Interp {
    /// The value of an `@Environment(\.key)` property.
    pub(crate) fn environment_value(&mut self, prop: &StoredProp, ctx: &Ctx) -> Value {
        let key = prop
            .wrapper_attr
            .as_ref()
            .and_then(|a| a.args.as_ref())
            .and_then(|args| args.first())
            .map(|a| &a.value);
        let path: Vec<Str> = match key.map(|e| &e.kind) {
            Some(ExprKind::KeyPath(kp)) => kp
                .components
                .iter()
                .filter_map(|c| match c {
                    KeyPathComponent::Property(p) => Some(Str::from(p.name.as_str())),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        };
        if let Some((name, rest)) = path.split_first() {
            let mut v = self.environment_named(name, prop.file, prop.span, ctx);
            for member in rest {
                let r = self.get_member(&v, member, prop.span, ctx, None);
                v = self.settle(r, prop.file, prop.span);
            }
            return v;
        }
        // `@Environment(Model.self)`: an object injected by `.environment(model)`.
        if let Some(e) = key
            && let Ok(v) = self.eval(e, ctx, None)
            && let Some(ty) = self.type_name_of(&v)
        {
            return crate::host::env_object_marker(&ty);
        }
        self.opaque(
            prop.file,
            prop.span,
            "runtime.unsupported",
            format!(
                "`@Environment` object `{}` is injected by the runtime (later stage); it renders as a placeholder.",
                prop.name
            ),
        )
    }

    /// The value of `\.name`: what the tree sets, else the project's default, else the
    /// device's answer.
    pub(crate) fn environment_named(
        &mut self,
        name: &str,
        file: FileId,
        span: Span,
        ctx: &Ctx,
    ) -> Value {
        let values = self.environment_values();
        if let Some(v) = self.environment_override(&values, name) {
            return v;
        }
        if self.has_instance_member(&values, name) {
            let r = self.get_member(&values, name, span, ctx, None);
            return self.settle(r, file, span);
        }
        self.device_value(name).unwrap_or_else(|| {
            self.opaque(
                file,
                span,
                "runtime.unsupported",
                format!(
                    "Environment value `\\.{name}` is not modelled yet; it renders as a placeholder."
                ),
            )
        })
    }

    /// The `EnvironmentValues` of the subtree being built.
    pub(crate) fn environment_values(&mut self) -> Value {
        if let Some(v) = self.env_values.as_ref().or(self.env_defaults.as_ref()) {
            return v.clone();
        }
        let ctx = self.file_ctx(0);
        let r = self.prelude_value(VALUES, Vec::new(), Span::default(), &ctx);
        let v = self.settle(r, 0, Span::default());
        self.env_defaults = Some(v.clone());
        v
    }

    /// A value set for a key the struct does not declare.
    pub(crate) fn environment_override(&self, values: &Value, name: &str) -> Option<Value> {
        let Value::Struct(s) = values else {
            return None;
        };
        let Some(Value::Dict(d)) = s.fields.get(s.ty.field_index("_values")?) else {
            return None;
        };
        match d.get(&Value::str(name))? {
            Value::Array(l) => l.first().cloned(),
            _ => None,
        }
    }

    /// What the device or the app answers for a key of SwiftUI; `None` for an unknown one.
    pub(crate) fn device_value(&mut self, name: &str) -> Option<Value> {
        let native = |ty: &str, member: &str| Value::native(ty, member, None, Vec::new());
        Some(match name {
            "dismiss" => native("DismissAction", "init"),
            "openURL" => native("OpenURLAction", "init"),
            // Requests to the system: accepted, and nothing happens.
            "openWindow" | "dismissWindow" | "dismissSearch" | "requestReview" | "openSettings"
            | "rename" | "resetFocus" => native("_SystemAction", "init"),
            "colorScheme" | "systemColorScheme" => native("ColorScheme", &self.config.color_scheme),
            "horizontalSizeClass" => {
                native("UserInterfaceSizeClass", &self.config.horizontal_size_class)
            }
            "verticalSizeClass" => {
                native("UserInterfaceSizeClass", &self.config.vertical_size_class)
            }
            "dynamicTypeSize" => native("DynamicTypeSize", &self.config.dynamic_type),
            "sizeCategory" => native("ContentSizeCategory", &self.config.size_category),
            "layoutDirection" => native(
                "LayoutDirection",
                if self.config.right_to_left {
                    "rightToLeft"
                } else {
                    "leftToRight"
                },
            ),
            "widgetFamily" => native("WidgetFamily", "systemMedium"),
            "widgetRenderingMode" => native("WidgetRenderingMode", "fullColor"),
            "showsWidgetContainerBackground" => Value::Bool(true),
            "showsWidgetLabel" | "isActivityFullscreen" | "isActivityUpdateReduced" => {
                Value::Bool(false)
            }
            "scenePhase" => native("ScenePhase", "active"),
            "locale" => native("Locale", "current"),
            "calendar" => native("Calendar", "current"),
            "timeZone" => native("TimeZone", "current"),
            "colorSchemeContrast" => native("ColorSchemeContrast", "standard"),
            "displayScale" => Value::Double(3.0),
            "pixelLength" => Value::Double(1.0 / 3.0),
            "isEnabled" | "supportsImagePlayground" => Value::Bool(name == "isEnabled"),
            "isPresented"
            | "isSearching"
            | "isFocused"
            | "isScrollEnabled"
            | "isTabBarShowingSections"
            | "supportsMultipleWindows"
            | "autocorrectionDisabled"
            | "accessibilityEnabled"
            | "accessibilityReduceMotion"
            | "accessibilityReduceTransparency"
            | "accessibilityDifferentiateWithoutColor"
            | "accessibilityInvertColors"
            | "accessibilityShowButtonShapes"
            | "accessibilityVoiceOverEnabled"
            | "accessibilitySwitchControlEnabled"
            | "isLuminanceReduced" => Value::Bool(name == "isScrollEnabled"),
            "redactionReasons" => Value::Set(Rc::new(crate::value::List(Vec::new()))),
            "lineSpacing" | "defaultMinListRowHeight" => {
                Value::Double(if name == "lineSpacing" { 0.0 } else { 44.0 })
            }
            "presentationMode" => {
                let ctx = self.file_ctx(0);
                let args = vec![
                    ("isPresented", Value::Bool(false)),
                    ("_dismiss", native("DismissAction", "init")),
                ];
                let r = self.prelude_value("PresentationMode", args, Span::default(), &ctx);
                let mode = self.settle(r, 0, Span::default());
                Value::Binding(Rc::new(BindingValue::Constant(mode)))
            }
            "editMode"
            | "refresh"
            | "legibilityWeight"
            | "font"
            | "lineLimit"
            | "undoManager"
            | "searchSuggestionsPlacement"
            | "headerProminence" => Value::Nil,
            _ => return None,
        })
    }

    /// Makes `values` (from [`Self::environment_with`]) the environment of what is evaluated
    /// next; returns the one before, to put back after the subtree.
    pub fn set_environment(&mut self, values: Option<Value>) -> Option<Value> {
        std::mem::replace(&mut self.env_values, values)
    }

    /// `values` (the defaults when `None`) with the value at `key` (a key path) changed.
    pub fn environment_with(&mut self, values: Option<&Value>, key: &Value, new: Value) -> Value {
        let Value::KeyPath(kp) = key else {
            return values.cloned().unwrap_or(Value::Nil);
        };
        self.change_environment(values, &kp.comps, &mut |_, slot| {
            *slot = new.clone();
            Ok(Value::Void)
        })
    }

    /// `values` with `\.name` set.
    pub fn environment_set(&mut self, values: Option<&Value>, name: &str, new: Value) -> Value {
        let key = Value::KeyPath(Rc::new(crate::value::KeyPathValue {
            root: None,
            comps: vec![PathComp::Member(Str::from(name))],
        }));
        self.environment_with(values, &key, new)
    }

    /// `values` with the value at `key` passed to `transform` (`transformEnvironment`).
    pub fn environment_transformed(
        &mut self,
        values: Option<&Value>,
        key: &Value,
        transform: &Value,
    ) -> Value {
        let Value::KeyPath(kp) = key else {
            return values.cloned().unwrap_or(Value::Nil);
        };
        let transform = transform.clone();
        self.change_environment(values, &kp.comps, &mut |interp, slot| {
            let args = vec![slot.clone()];
            if let Some(v) = interp.call_closure_inout(&transform, args, 0) {
                *slot = v;
            }
            Ok(Value::Void)
        })
    }

    fn change_environment(
        &mut self,
        values: Option<&Value>,
        comps: &[PathComp],
        change: &mut dyn FnMut(&mut Interp, &mut Value) -> R<Value>,
    ) -> Value {
        let mut values = match values {
            Some(v) => v.clone(),
            None => {
                let before = self.env_values.take();
                let fresh = self.environment_values();
                self.env_values = before;
                fresh
            }
        };
        let Some((PathComp::Member(name), rest)) = comps.split_first() else {
            return values;
        };
        let path: Vec<PathComp> = if self.has_instance_member(&values, name) {
            comps.to_vec()
        } else {
            // A key of SwiftUI: kept by name, in an array (its value may be `nil`).
            let key = Value::Str(Rc::clone(name));
            let current = self
                .environment_override(&values, name)
                .or_else(|| self.device_value(name))
                .unwrap_or(Value::Nil);
            let slot = vec![PathComp::Member(Str::from("_values")), PathComp::Index(key)];
            let mut first = Some(Value::array(vec![current]));
            let ctx = self.file_ctx(0);
            let _ = self.modify_at(&mut values, &slot, Span::default(), &ctx, &mut |_, s| {
                if let Some(v) = first.take() {
                    *s = v;
                }
                Ok(Value::Void)
            });
            let mut path = slot;
            path.push(PathComp::Unwrap { forced: false });
            path.push(PathComp::Index(Value::Int(0)));
            path.extend(rest.iter().cloned());
            path
        };
        let ctx = self.file_ctx(0);
        let r = self.modify_at(&mut values, &path, Span::default(), &ctx, change);
        let _ = self.settle(r, 0, Span::default());
        values
    }

    /// `v` (a view, a modifier, a style) with its `@Environment` properties read again, the
    /// ones inside its property wrappers included, and its queries run: the runtime calls it
    /// with the environment of the place where `v` is used.
    pub fn refresh_environment(&mut self, v: &Value) -> Value {
        let Value::Struct(s) = v else {
            return v.clone();
        };
        let def = Rc::clone(&s.ty);
        if !def.reads_environment {
            return v.clone();
        }
        let mut fields = s.fields.clone();
        for (i, prop) in def.stored.iter().enumerate() {
            let fresh = match prop.wrapper {
                Some(Wrapper::Environment) => {
                    let owner = self
                        .prog
                        .types
                        .get(&prop.owner)
                        .cloned()
                        .or_else(|| Some(Rc::clone(&def)));
                    let ctx = self.type_ctx(prop.file, owner);
                    // An injected object stays.
                    Some(self.environment_value(prop, &ctx))
                        .filter(|fresh| !matches!(fresh, Value::Opaque(_)))
                }
                Some(Wrapper::Custom) => fields
                    .get(i)
                    .cloned()
                    .map(|inner| self.refresh_environment(&inner)),
                Some(Wrapper::Query) => self.run_query(&def, prop, &fields, i),
                _ => None,
            };
            if let (Some(slot), Some(fresh)) = (fields.get_mut(i), fresh) {
                *slot = fresh;
            }
        }
        Value::Struct(Rc::new(StructValue { ty: def, fields }))
    }
}
