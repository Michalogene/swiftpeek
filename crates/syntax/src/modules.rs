//! Module support table and the module stub registry skeleton (ARCHITECTURE §4.2).
//!
//! Every module SwiftPeek knows about is listed with its level of support and, for unsupported
//! modules, the well-known symbols that later stages map to meaningful stubs (a `Map` renders as
//! a labelled placeholder, `UIPasteboard` becomes an in-memory no-op, …) instead of "unknown
//! identifier". Stage 2 only *describes* the stubs; Stage 7 implements their behaviour.

/// How well SwiftPeek supports a module.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModuleSupport {
    /// Interpreted natively (SwiftUI, Foundation subset, Observation).
    Supported,
    /// A subset is supported; the rest is stubbed.
    Partial,
    /// Not rendered: well-known symbols are stubbed, everything else is a placeholder.
    Unsupported,
    /// Not in the table (third-party or unknown module).
    Unknown,
    /// Another module of the same project (e.g. a SwiftPM target under `Sources/`).
    Local,
}

/// What kind of symbol a stub stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StubKind {
    /// A view: rendered as a labelled placeholder of the proposed size.
    View,
    /// A type or value: constructible, members return inert values.
    Type,
    /// A property wrapper or attached macro (`@Model`, `@Query`).
    Attribute,
    /// A view modifier: ignored.
    Modifier,
}

/// A well-known symbol of an unsupported module.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StubSymbol {
    /// Symbol name as written in Swift (without `@` or leading `.`).
    pub name: &'static str,
    /// What it is.
    pub kind: StubKind,
}

/// A module and its support level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModuleInfo {
    /// Module name.
    pub name: &'static str,
    /// Support level.
    pub support: ModuleSupport,
    /// One-line note for diagnostics and `docs/compatibility.md`.
    pub note: &'static str,
    /// Stubbed symbols (unsupported and partial modules).
    pub stubs: &'static [StubSymbol],
}

const fn view(name: &'static str) -> StubSymbol {
    StubSymbol {
        name,
        kind: StubKind::View,
    }
}

const fn ty(name: &'static str) -> StubSymbol {
    StubSymbol {
        name,
        kind: StubKind::Type,
    }
}

const fn attr(name: &'static str) -> StubSymbol {
    StubSymbol {
        name,
        kind: StubKind::Attribute,
    }
}

const fn modifier(name: &'static str) -> StubSymbol {
    StubSymbol {
        name,
        kind: StubKind::Modifier,
    }
}

/// The module table, sorted by name.
pub const MODULES: &[ModuleInfo] = &[
    ModuleInfo {
        name: "AVFoundation",
        support: ModuleSupport::Unsupported,
        note: "media playback is not simulated",
        stubs: &[ty("AVPlayer"), ty("AVAudioPlayer"), ty("AVAudioSession")],
    },
    ModuleInfo {
        name: "AVKit",
        support: ModuleSupport::Unsupported,
        note: "media playback is not simulated",
        stubs: &[view("VideoPlayer"), ty("AVPlayer")],
    },
    ModuleInfo {
        name: "Charts",
        support: ModuleSupport::Partial,
        note: "charts are drawn statically (marks, axes, legend); vectorized plots, selection \
               and scrolling are not simulated",
        stubs: &[
            ty("AreaPlot"),
            ty("BarPlot"),
            ty("LinePlot"),
            ty("PointPlot"),
            ty("RectanglePlot"),
            ty("RulePlot"),
            ty("SectorPlot"),
            ty("ChartProxy"),
            modifier("chartAngleSelection"),
            modifier("chartScrollPosition"),
            modifier("chartGesture"),
        ],
    },
    ModuleInfo {
        name: "Combine",
        support: ModuleSupport::Partial,
        note: "ObservableObject and @Published are supported; publishers are inert",
        stubs: &[
            ty("AnyCancellable"),
            ty("PassthroughSubject"),
            ty("CurrentValueSubject"),
            ty("Just"),
        ],
    },
    ModuleInfo {
        name: "CoreData",
        support: ModuleSupport::Unsupported,
        note: "persistence is not simulated",
        stubs: &[
            attr("FetchRequest"),
            ty("NSManagedObject"),
            ty("NSManagedObjectContext"),
            ty("NSPersistentContainer"),
            ty("NSFetchRequest"),
        ],
    },
    ModuleInfo {
        name: "CoreLocation",
        support: ModuleSupport::Unsupported,
        note: "location services are not simulated",
        stubs: &[
            ty("CLLocationCoordinate2D"),
            ty("CLLocation"),
            ty("CLLocationManager"),
        ],
    },
    ModuleInfo {
        name: "Dispatch",
        support: ModuleSupport::Supported,
        note: "queued work runs on the virtual clock",
        stubs: &[],
    },
    ModuleInfo {
        name: "Foundation",
        support: ModuleSupport::Supported,
        note: "deterministic subset (dates, UUIDs, data, JSON, decimals, units, formatters, localization \
               defaults); no network and an empty disk",
        stubs: &[],
    },
    ModuleInfo {
        name: "MapKit",
        support: ModuleSupport::Unsupported,
        note: "maps render as placeholders",
        stubs: &[
            view("Map"),
            ty("Marker"),
            ty("Annotation"),
            ty("MapPolyline"),
            ty("MapCameraPosition"),
            ty("MKCoordinateRegion"),
            ty("MKCoordinateSpan"),
            // Re-exported from CoreLocation.
            ty("CLLocationCoordinate2D"),
            modifier("mapStyle"),
            modifier("mapControls"),
        ],
    },
    ModuleInfo {
        name: "OSLog",
        support: ModuleSupport::Supported,
        note: "log calls are accepted and do nothing",
        stubs: &[],
    },
    ModuleInfo {
        name: "Observation",
        support: ModuleSupport::Supported,
        note: "@Observable and @Bindable are supported",
        stubs: &[],
    },
    ModuleInfo {
        name: "PhotosUI",
        support: ModuleSupport::Unsupported,
        note: "the photo picker is not simulated",
        stubs: &[view("PhotosPicker"), ty("PhotosPickerItem")],
    },
    ModuleInfo {
        name: "SafariServices",
        support: ModuleSupport::Unsupported,
        note: "web content is not rendered",
        stubs: &[ty("SFSafariViewController")],
    },
    ModuleInfo {
        name: "StoreKit",
        support: ModuleSupport::Unsupported,
        note: "purchases are not simulated",
        stubs: &[
            view("ProductView"),
            view("StoreView"),
            view("SubscriptionStoreView"),
            ty("Product"),
            modifier("storeButton"),
        ],
    },
    ModuleInfo {
        name: "SwiftData",
        support: ModuleSupport::Unsupported,
        note: "persistence is not simulated; models behave as plain classes",
        stubs: &[
            attr("Model"),
            attr("Query"),
            attr("Attribute"),
            attr("Relationship"),
            ty("ModelContainer"),
            ty("ModelContext"),
            ty("FetchDescriptor"),
            ty("SortDescriptor"),
            modifier("modelContainer"),
        ],
    },
    ModuleInfo {
        name: "SwiftUI",
        support: ModuleSupport::Supported,
        note: "the SwiftPeek runtime",
        stubs: &[],
    },
    ModuleInfo {
        name: "Synchronization",
        support: ModuleSupport::Partial,
        note: "`Mutex` runs its closure; atomics are not modelled",
        stubs: &[ty("Atomic"), ty("AtomicLazyReference")],
    },
    ModuleInfo {
        name: "UIKit",
        support: ModuleSupport::Unsupported,
        note: "UIKit views are not rendered; UIKit color names used from SwiftUI are supported",
        stubs: &[
            ty("UIImage"),
            ty("UIColor"),
            ty("UIFont"),
            ty("UIApplication"),
            ty("UIDevice"),
            ty("UIScreen"),
            ty("UIPasteboard"),
            ty("UIImpactFeedbackGenerator"),
            ty("UINotificationFeedbackGenerator"),
            ty("UISelectionFeedbackGenerator"),
            view("UIViewRepresentable"),
            view("UIViewControllerRepresentable"),
        ],
    },
    ModuleInfo {
        name: "WebKit",
        support: ModuleSupport::Unsupported,
        note: "web content is not rendered",
        stubs: &[view("WebView"), ty("WKWebView")],
    },
    ModuleInfo {
        name: "os",
        support: ModuleSupport::Supported,
        note: "log calls are accepted and do nothing; locks run their closure",
        stubs: &[],
    },
];

/// Information about `name`; unknown modules get [`ModuleSupport::Unknown`] and no stubs.
#[must_use]
pub fn module_info(name: &str) -> ModuleInfo {
    MODULES
        .binary_search_by(|m| m.name.cmp(name))
        .ok()
        .and_then(|i| MODULES.get(i))
        .copied()
        .unwrap_or(ModuleInfo {
            name: "",
            support: ModuleSupport::Unknown,
            note: "unknown module",
            stubs: &[],
        })
}

/// The stub for `symbol` in module `module`, if the registry has one.
#[must_use]
pub fn stub_in(module: &str, symbol: &str) -> Option<StubSymbol> {
    module_info(module)
        .stubs
        .iter()
        .find(|s| s.name == symbol)
        .copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_is_sorted_and_unique() {
        for pair in MODULES.windows(2) {
            assert!(
                pair[0].name < pair[1].name,
                "{} / {}",
                pair[0].name,
                pair[1].name
            );
        }
    }

    #[test]
    fn lookups() {
        assert_eq!(module_info("SwiftUI").support, ModuleSupport::Supported);
        assert_eq!(module_info("MapKit").support, ModuleSupport::Unsupported);
        assert_eq!(module_info("Combine").support, ModuleSupport::Partial);
        assert_eq!(module_info("Kingfisher").support, ModuleSupport::Unknown);
        assert_eq!(
            stub_in("MapKit", "Map").map(|s| s.kind),
            Some(StubKind::View)
        );
        assert_eq!(
            stub_in("SwiftData", "Model").map(|s| s.kind),
            Some(StubKind::Attribute)
        );
        assert!(stub_in("SwiftUI", "Text").is_none());
    }

    #[test]
    fn supported_modules_have_no_stubs_and_unsupported_ones_do() {
        for m in MODULES {
            match m.support {
                ModuleSupport::Supported => assert!(m.stubs.is_empty(), "{}", m.name),
                ModuleSupport::Unsupported | ModuleSupport::Partial => {
                    assert!(!m.stubs.is_empty(), "{}", m.name);
                }
                ModuleSupport::Unknown | ModuleSupport::Local => panic!("{}", m.name),
            }
        }
    }
}
