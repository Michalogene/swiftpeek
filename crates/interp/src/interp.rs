//! The interpreter state: limits (fuel, depth), lazily initialized globals and statics,
//! diagnostics, deterministic sources (clock, UUIDs, random numbers) and print output.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use swiftpeek_api::{Api, Ty};
use swiftpeek_index::{Category, Diagnostic, Severity};
use swiftpeek_syntax::{Span, ast};

use crate::program::{FileId, Program, TypeDef};
use crate::value::{OpaqueValue, Scope, Str, Value};

/// Limits that keep evaluation bounded (ARCHITECTURE §4.3: fuel and recursion limits).
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// Evaluation steps per entry point (a body, a closure call from the runtime).
    pub fuel: u64,
    /// Maximum nesting of expression / statement evaluation (interpreter recursion).
    pub max_depth: u32,
    /// Maximum nesting of function calls.
    pub max_calls: u32,
    /// Maximum number of elements of a collection.
    pub max_elements: usize,
    /// Maximum length of a string in bytes.
    pub max_string: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            fuel: 2_000_000,
            max_depth: 1_000,
            max_calls: 200,
            max_elements: 1 << 20,
            max_string: 16 << 20,
        }
    }
}

/// Deterministic environment of an evaluation (ARCHITECTURE §4.3, determinism).
#[derive(Debug, Clone)]
pub struct Config {
    /// `Date()`, in seconds since 1970-01-01 UTC. Default: Monday 2025-06-09 09:41:00 UTC.
    pub now: f64,
    /// Seed of `.random`, `shuffled()`, `randomElement()`.
    pub seed: u64,
    /// `light` or `dark` (`@Environment(\.colorScheme)`).
    pub color_scheme: String,
    /// The `DynamicTypeSize` member `@Environment(\.dynamicTypeSize)` reads (`large`…).
    pub dynamic_type: String,
    /// The `ContentSizeCategory` member `@Environment(\.sizeCategory)` reads.
    pub size_category: String,
    /// `compact` or `regular` (`@Environment(\.horizontalSizeClass)`).
    pub horizontal_size_class: String,
    /// Size of the screen in points (`UIScreen.main.bounds`).
    pub screen: (f64, f64),
    /// Pixels per point (`UIScreen.main.scale`).
    pub screen_scale: f64,
    /// `compact` or `regular` (`@Environment(\.verticalSizeClass)`).
    pub vertical_size_class: String,
    /// The locale numbers and dates are formatted in (`@Environment(\.locale)`,
    /// `Locale.current`).
    pub locale: &'static crate::locale::Locale,
    /// `@Environment(\.layoutDirection)` is `rightToLeft`.
    pub right_to_left: bool,
    /// Limits.
    pub limits: Limits,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            now: 1_749_462_060.0,
            seed: 0x5eed_5eed_5eed_5eed,
            color_scheme: "light".to_owned(),
            dynamic_type: "large".to_owned(),
            size_category: "large".to_owned(),
            horizontal_size_class: "compact".to_owned(),
            screen: (402.0, 874.0),
            screen_scale: 3.0,
            vertical_size_class: "regular".to_owned(),
            locale: &crate::locale::EN_US,
            right_to_left: false,
            limits: Limits::default(),
        }
    }
}

/// Non-local control flow and faults.
#[derive(Debug)]
pub(crate) enum Flow {
    Return(Value),
    Break(Option<Str>),
    Continue(Option<Str>),
    Fallthrough,
    Throw(Value),
    /// `a?.b` met `nil`: unwinds to the top of the optional chain.
    NilChain,
    Fault(Box<Fault>),
}

/// A runtime trap: reported as a diagnostic, its value becomes a placeholder.
#[derive(Debug, Clone)]
pub(crate) struct Fault {
    pub(crate) code: &'static str,
    pub(crate) message: String,
    pub(crate) file: FileId,
    pub(crate) span: Span,
}

pub(crate) type R<T> = Result<T, Flow>;

/// Evaluation context of a piece of code.
#[derive(Debug, Clone)]
pub(crate) struct Ctx {
    pub(crate) scope: Rc<Scope>,
    pub(crate) file: FileId,
    /// Enclosing type (static members, nested types, `Self`).
    pub(crate) ty: Option<Rc<TypeDef>>,
    /// Declared result type of the enclosing function (contextual type of `return`).
    pub(crate) ret: Option<Rc<Ty>>,
}

impl Ctx {
    pub(crate) fn child(&self) -> Ctx {
        Ctx {
            scope: Scope::child(&self.scope),
            file: self.file,
            ty: self.ty.clone(),
            ret: self.ret.clone(),
        }
    }
}

/// A Swift interpreter over a [`Program`].
#[derive(Debug)]
pub struct Interp {
    pub(crate) prog: Rc<Program>,
    pub(crate) api: &'static Api,
    pub(crate) config: Config,
    fuel: u64,
    depth: u32,
    pub(crate) calls: u32,
    /// The static member about to be looked up is called: a method wins over a property of
    /// the same name.
    pub(crate) calling: bool,
    /// Property observers running: declaring type, property, object (0 for a struct).
    pub(crate) observing: BTreeSet<(Str, Str, u64)>,
    pub(crate) statics: BTreeMap<(Str, Str), Value>,
    pub(crate) statics_busy: BTreeSet<(Str, Str)>,
    pub(crate) globals: BTreeMap<Str, Value>,
    pub(crate) globals_busy: BTreeSet<Str>,
    pub(crate) closures: BTreeMap<(FileId, u32, u32), Rc<ast::Closure>>,
    diags: Vec<Diagnostic>,
    seen: BTreeSet<(&'static str, FileId, u32, u32)>,
    pub(crate) output: String,
    pub(crate) next_object: u64,
    pub(crate) next_uuid: u64,
    pub(crate) rng: u64,
    pub(crate) root: Rc<Scope>,
    /// Steps consumed since the interpreter was created (statistics).
    pub(crate) steps: u64,
    /// Virtual time elapsed since the session started, in seconds (`Task.sleep` advances it).
    pub(crate) clock: f64,
    /// Deferred work (`Task { }`, `DispatchQueue.main.async`) waiting for the runtime.
    pub(crate) jobs: Vec<crate::host::Job>,
    /// Repeating timers: they tick when the session moves its clock forward.
    pub(crate) ticks: Vec<crate::observe::Ticks>,
    /// Compiled regular expressions, by pattern and flags.
    /// Images inside strings, with their description ([`Self::inline_image`]).
    pub(crate) inline_images: Vec<(String, Value)>,
    /// The `Text`s inside strings, and where they are by their description.
    pub(crate) inline_texts: Vec<Value>,
    pub(crate) inline_text_index: std::collections::HashMap<String, u32>,
    pub(crate) live_preview: Option<crate::LivePreview>,
    pub(crate) regexes: BTreeMap<(Str, Str), Rc<Result<crate::regex::Regex, String>>>,
    pub(crate) next_ticks: i64,
    /// The publishers of `@Published` properties and of `objectWillChange` in use, by object
    /// and name.
    pub(crate) published: BTreeMap<(u64, Str), Value>,
    /// Values published for `onReceive` actions, by subscription.
    pub(crate) received: Vec<(String, Value)>,
    /// The `EnvironmentValues` when nothing set one.
    pub(crate) env_defaults: Option<Value>,
    /// The `EnvironmentValues` of the subtree being evaluated (`None` until it is read).
    pub(crate) env_values: Option<Value>,
    /// The model context each `@Model` object was found in, by object.
    pub(crate) model_contexts: BTreeMap<u64, Value>,
    /// Requests to the runtime (`dismiss()`, `openURL(_:)`).
    pub(crate) requests: Vec<crate::host::HostRequest>,
    /// The custom layout method running (`subview.sizeThatFits` answers and placements).
    pub(crate) layout_run: Option<crate::geometry::LayoutRun>,
    /// The `Canvas` renderer running (`resolved.measure(in:)` answers).
    pub(crate) canvas_run: Option<crate::canvas::CanvasRun>,
    /// Virtual time after which the running task is cancelled (`None` outside tasks).
    pub(crate) task_deadline: Option<f64>,
    /// The running task was cancelled (`Task.isCancelled`).
    pub(crate) cancelled: bool,
    /// The Swift symbols generated for the project's asset catalogs.
    pub(crate) asset_symbols: Rc<AssetSymbols>,
    /// State of `drand48` (48 bits).
    rand48: u64,
    /// Reads a resource file of the project (the engine itself reads no file).
    resources: Option<ResourceReader>,
    /// Gives the numbers of colors and the sizes of images.
    pub(crate) styles: Option<StyleReader>,
}

/// Gives the bytes of a resource of the bundle by its path in it (`Data/seed.json`).
#[derive(Clone)]
pub struct ResourceReader(pub Rc<ReadResource>);

/// Path in the bundle → bytes of the resource.
type ReadResource = dyn Fn(&str) -> Option<Vec<u8>>;

impl std::fmt::Debug for ResourceReader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ResourceReader")
    }
}

/// What the engine knows of colors and images, for the code that reads their numbers
/// (`color.resolve(in:)`, `uiColor.getRed(…)`, `uiImage.size`).
#[derive(Clone)]
pub struct StyleReader {
    /// Red, green, blue and opacity of a color value in a light or dark appearance.
    pub color: Rc<ReadColor>,
    /// Size in points of an image value.
    pub image: Rc<ReadImage>,
}

/// A color value and whether the appearance is dark → red, green, blue, opacity.
pub type ReadColor = dyn Fn(&Value, bool) -> Option<[f64; 4]>;

/// An image value → its size in points.
pub type ReadImage = dyn Fn(&Value) -> Option<(f64, f64)>;

impl std::fmt::Debug for StyleReader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("StyleReader")
    }
}

/// The Swift symbols Xcode generates for a project's asset catalogs (Stage 14a): static
/// members `Color.brandPrimary`, `ColorResource.brandPrimary`, `ShapeStyle.brandPrimary`
/// and `ImageResource.logo`, by symbol, with the asset name each stands for.
/// The type of a namespaced asset folder value (`ImageResource.Fountain`).
pub(crate) const ASSET_NAMESPACE: &str = "_AssetNamespace";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AssetSymbols {
    /// Color symbols → color asset names. Assets in folders that provide a namespace are
    /// also keyed `Folder.symbol` (`Fountain.terracotta`).
    pub colors: BTreeMap<String, String>,
    /// Image symbols → image asset names.
    pub images: BTreeMap<String, String>,
    /// Resource files of the bundle (`seed.json`, `Data/seed.json`), for
    /// `Bundle.url(forResource:withExtension:)` (Stage 14b).
    pub files: BTreeSet<String>,
    /// The project's fonts: family and PostScript name (`UIFont.familyNames`).
    pub fonts: Vec<(String, String)>,
}

impl Interp {
    /// An interpreter over `program`.
    #[must_use]
    pub fn new(program: Rc<Program>, config: Config) -> Self {
        let fuel = config.limits.fuel;
        let rng = config.seed;
        Self {
            prog: program,
            api: swiftpeek_api::api(),
            config,
            fuel,
            depth: 0,
            calls: 0,
            calling: false,
            observing: BTreeSet::new(),
            statics: BTreeMap::new(),
            statics_busy: BTreeSet::new(),
            globals: BTreeMap::new(),
            globals_busy: BTreeSet::new(),
            closures: BTreeMap::new(),
            diags: Vec::new(),
            seen: BTreeSet::new(),
            output: String::new(),
            next_object: 1,
            next_uuid: 1,
            rng,
            root: Scope::root(),
            steps: 0,
            clock: 0.0,
            jobs: Vec::new(),
            ticks: Vec::new(),
            inline_images: Vec::new(),
            inline_texts: Vec::new(),
            inline_text_index: std::collections::HashMap::new(),
            live_preview: None,
            regexes: BTreeMap::new(),
            next_ticks: 0,
            published: BTreeMap::new(),
            received: Vec::new(),
            env_defaults: None,
            env_values: None,
            model_contexts: BTreeMap::new(),
            requests: Vec::new(),
            layout_run: None,
            canvas_run: None,
            task_deadline: None,
            cancelled: false,
            asset_symbols: Rc::new(AssetSymbols::default()),
            rand48: 0x1234_abcd_330e,
            resources: None,
            styles: None,
        }
    }

    /// Declares the symbols generated for the project's assets (`Color(.brandPrimary)`,
    /// `Image(.logo)`); a project declaration of the same name still wins.
    pub fn set_asset_symbols(&mut self, symbols: AssetSymbols) {
        self.asset_symbols = Rc::new(symbols);
    }

    /// Sets what reads the resource files of the bundle (`Data(contentsOf:)`).
    pub fn set_style_reader(&mut self, reader: StyleReader) {
        self.styles = Some(reader);
    }

    /// Sets how resource files are read.
    pub fn set_resource_reader(&mut self, reader: ResourceReader) {
        self.resources = Some(reader);
    }

    /// The bytes of the bundle resource a file URL or path names.
    pub(crate) fn resource(&self, url: &str) -> Option<Vec<u8>> {
        let path = url.strip_prefix("file://").unwrap_or(url);
        let name = path.strip_prefix(crate::foundation::BUNDLE_ROOT)?;
        let name = crate::url::decode(name.trim_start_matches('/'))?;
        let reader = self.resources.as_ref()?;
        (reader.0)(&name)
    }

    /// `Data(contentsOf:)`: a resource of the bundle, else the error of Foundation for a
    /// missing file or, for a web address, for a device without network.
    pub(crate) fn read_resource(&mut self, v: &Value, span: Span, ctx: &Ctx) -> R<Value> {
        let url = match v {
            Value::Native(n) => crate::url::absolute(n),
            Value::Str(s) => s.to_string(),
            _ => return Ok(Value::Nil),
        };
        if let Some(bytes) = self.resource(&url) {
            self.check_str(bytes.len(), ctx.file, span)?;
            return Ok(Value::data(&bytes));
        }
        let e = if url.starts_with("http") {
            self.prelude_call("_offline", Vec::new(), span, ctx)?
        } else {
            let name = url.rsplit('/').next().unwrap_or(&url);
            self.prelude_call("_missingFile", vec![Value::str(name)], span, ctx)?
        };
        Err(Flow::Throw(e))
    }

    /// `srand48(seed)`.
    pub(crate) fn seed48(&mut self, seed: i64) {
        let low = u64::from_ne_bytes(seed.to_ne_bytes()) & 0xffff_ffff;
        self.rand48 = (low << 16) | 0x330e;
    }

    /// The next 48 bits of the `drand48` family (the generator POSIX specifies).
    pub(crate) fn next48(&mut self) -> u64 {
        self.rand48 =
            self.rand48.wrapping_mul(0x0005_deec_e66d).wrapping_add(0xb) & 0xffff_ffff_ffff;
        self.rand48
    }

    /// The value of a generated asset symbol `name` looked up on type `ty` (`None`: any
    /// type): a `Color("asset")` for color symbols on color-like types, the asset name for
    /// image symbols on image-like types (what `Image(_ name:)` takes).
    pub(crate) fn asset_static(&self, ty: Option<&str>, name: &str) -> Option<Value> {
        let color_type = ty.is_none_or(|t| {
            matches!(
                t,
                "Color" | "UIColor" | "ColorResource" | "ShapeStyle" | "CGColor" | "NSColor"
            )
        });
        let image_type = ty.is_none_or(|t| {
            matches!(
                t,
                "String" | "ImageResource" | "UIImage" | "Image" | "NSImage"
            )
        });
        if color_type && let Some(asset) = self.asset_symbols.colors.get(name) {
            return Some(Value::native(
                "Color",
                "init",
                None,
                vec![(Rc::from("name"), Value::Str(Rc::from(asset.as_str())))],
            ));
        }
        if image_type && let Some(asset) = self.asset_symbols.images.get(name) {
            return Some(Value::Str(Rc::from(asset.as_str())));
        }
        // A folder that provides a namespace: its symbols are `Folder.symbol`.
        let prefix = format!("{name}.");
        let under = |m: &BTreeMap<String, String>| {
            m.range(prefix.clone()..)
                .next()
                .is_some_and(|(k, _)| k.starts_with(&prefix))
        };
        if (color_type && under(&self.asset_symbols.colors))
            || (image_type && under(&self.asset_symbols.images))
        {
            return Some(Value::native(
                ASSET_NAMESPACE,
                "init",
                None,
                vec![
                    (Rc::from("ty"), Value::Str(Rc::from(ty.unwrap_or("")))),
                    (Rc::from("path"), Value::Str(Rc::from(name))),
                ],
            ));
        }
        None
    }

    /// The program.
    #[must_use]
    pub fn program(&self) -> &Rc<Program> {
        &self.prog
    }

    /// The current date: the configured `now` plus the virtual time elapsed.
    pub(crate) fn now(&self) -> f64 {
        self.config.now + self.clock
    }

    /// Gives a new fuel budget (the runtime calls this before each body evaluation).
    pub fn refuel(&mut self) {
        self.fuel = self.config.limits.fuel;
    }

    /// Text printed by `print`.
    #[must_use]
    pub fn output(&self) -> &str {
        &self.output
    }

    /// Steps evaluated so far.
    #[must_use]
    pub fn steps(&self) -> u64 {
        self.steps
    }

    /// Runtime diagnostics, sorted by file, position and code.
    #[must_use]
    pub fn diagnostics(&self) -> Vec<Diagnostic> {
        let mut out = self.diags.clone();
        out.sort_by(|a, b| {
            a.file
                .cmp(&b.file)
                .then(a.range.cmp(&b.range))
                .then(a.code.cmp(b.code))
                .then(a.message.cmp(&b.message))
        });
        out
    }

    /// The file key and line / column range of `span` in `file`.
    #[must_use]
    pub fn location(&self, file: FileId, span: Span) -> Option<(String, swiftpeek_syntax::Range)> {
        self.prog
            .file(file)
            .map(|unit| (unit.key.clone(), unit.parsed.range(span)))
    }

    /// Records a diagnostic once per (code, place).
    pub(crate) fn diag(
        &mut self,
        file: FileId,
        span: Span,
        code: &'static str,
        severity: Severity,
        message: String,
    ) {
        if !self.seen.insert((code, file, span.start, span.end)) {
            return;
        }
        let message = crate::program::display_name(&message).into_owned();
        let (key, range) = match self.prog.file(file) {
            Some(unit) => (unit.key.clone(), Some(unit.parsed.range(span))),
            None => (String::new(), None),
        };
        self.diags.push(Diagnostic {
            code,
            severity,
            category: Category::Runtime,
            message,
            file: key,
            range,
            hint: None,
        });
    }

    /// A warning.
    pub(crate) fn warn(&mut self, file: FileId, span: Span, code: &'static str, message: String) {
        self.diag(file, span, code, Severity::Warning, message);
    }

    /// An opaque value with a warning.
    pub(crate) fn opaque(
        &mut self,
        file: FileId,
        span: Span,
        code: &'static str,
        message: String,
    ) -> Value {
        let message = crate::program::display_name(&message).into_owned();
        self.warn(file, span, code, message.clone());
        Value::Opaque(Rc::new(OpaqueValue {
            reason: message,
            file,
            span,
        }))
    }

    /// An opaque value without a new diagnostic (the cause was reported already).
    pub(crate) fn silent_opaque(file: FileId, span: Span, reason: &str) -> Value {
        Value::Opaque(Rc::new(OpaqueValue {
            reason: crate::program::display_name(reason).into_owned(),
            file,
            span,
        }))
    }

    /// A fault.
    pub(crate) fn fault(
        &self,
        file: FileId,
        span: Span,
        code: &'static str,
        message: impl Into<String>,
    ) -> Flow {
        Flow::Fault(Box::new(Fault {
            code,
            message: message.into(),
            file,
            span,
        }))
    }

    /// Reports a fault and returns the placeholder that replaces its value.
    pub(crate) fn report_fault(&mut self, fault: &Fault) -> Value {
        self.diag(
            fault.file,
            fault.span,
            fault.code,
            Severity::Error,
            fault.message.clone(),
        );
        Self::silent_opaque(fault.file, fault.span, &fault.message)
    }

    /// Turns the escaping flow of an entry point into a value: faults become placeholders,
    /// stray `return`/`break` give their value or `Void`.
    pub(crate) fn settle(&mut self, result: R<Value>, file: FileId, span: Span) -> Value {
        match result {
            Ok(v) | Err(Flow::Return(v)) => v,
            Err(Flow::Fault(f)) => self.report_fault(&f),
            Err(Flow::Throw(e)) => {
                let text = crate::describe::description(&e);
                let fault = Fault {
                    code: "runtime.fault",
                    message: format!("Uncaught error: {text}."),
                    file,
                    span,
                };
                self.report_fault(&fault)
            }
            Err(Flow::NilChain) => Value::Nil,
            Err(Flow::Break(_) | Flow::Continue(_) | Flow::Fallthrough) => Value::Void,
        }
    }

    /// One evaluation step: consumes fuel.
    pub(crate) fn tick(&mut self, file: FileId, span: Span) -> R<()> {
        self.steps += 1;
        if self.fuel == 0 {
            return Err(self.fault(
                file,
                span,
                "runtime.fuel",
                "Evaluation took too many steps (infinite loop?); the view renders as a placeholder.",
            ));
        }
        self.fuel -= 1;
        Ok(())
    }

    /// Consumes `n` steps at once (collection operations).
    pub(crate) fn burn(&mut self, n: usize, file: FileId, span: Span) -> R<()> {
        let n = u64::try_from(n).unwrap_or(u64::MAX);
        self.steps = self.steps.saturating_add(n);
        if self.fuel < n {
            self.fuel = 0;
            return Err(self.fault(
                file,
                span,
                "runtime.fuel",
                "Evaluation took too many steps (infinite loop?); the view renders as a placeholder.",
            ));
        }
        self.fuel -= n;
        Ok(())
    }

    /// Enters one level of evaluation nesting.
    pub(crate) fn enter(&mut self, file: FileId, span: Span) -> R<()> {
        self.tick(file, span)?;
        if self.depth >= self.config.limits.max_depth {
            return Err(self.fault(
                file,
                span,
                "runtime.recursion",
                "Evaluation nested too deeply (unbounded recursion?); the view renders as a placeholder.",
            ));
        }
        self.depth += 1;
        Ok(())
    }

    /// Leaves one level of evaluation nesting.
    pub(crate) fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    /// Checks a collection size against the limits.
    pub(crate) fn check_len(&self, len: usize, file: FileId, span: Span) -> R<()> {
        if len > self.config.limits.max_elements {
            return Err(self.fault(
                file,
                span,
                "runtime.limit",
                format!(
                    "A collection grew beyond {} elements.",
                    self.config.limits.max_elements
                ),
            ));
        }
        Ok(())
    }

    /// Checks a string size against the limits.
    pub(crate) fn check_str(&self, len: usize, file: FileId, span: Span) -> R<()> {
        if len > self.config.limits.max_string {
            return Err(self.fault(
                file,
                span,
                "runtime.limit",
                format!(
                    "A string grew beyond {} bytes.",
                    self.config.limits.max_string
                ),
            ));
        }
        Ok(())
    }

    /// A shared copy of the closure syntax at `span` of `file`.
    pub(crate) fn closure_code(
        &mut self,
        file: FileId,
        closure: &ast::Closure,
    ) -> Rc<ast::Closure> {
        let key = (file, closure.span.start, closure.span.end);
        Rc::clone(
            self.closures
                .entry(key)
                .or_insert_with(|| Rc::new(closure.clone())),
        )
    }

    /// A context at the top level of `file`.
    pub(crate) fn file_ctx(&self, file: FileId) -> Ctx {
        Ctx {
            scope: Rc::clone(&self.root),
            file,
            ty: None,
            ret: None,
        }
    }

    /// A context for code declared in type `ty` (method bodies, initial values).
    pub(crate) fn type_ctx(&self, file: FileId, ty: Option<Rc<TypeDef>>) -> Ctx {
        Ctx {
            scope: Scope::child(&self.root),
            file,
            ty,
            ret: None,
        }
    }

    /// Next deterministic pseudo-random number (splitmix64).
    pub(crate) fn next_random(&mut self) -> u64 {
        self.rng = self.rng.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.rng;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
}
