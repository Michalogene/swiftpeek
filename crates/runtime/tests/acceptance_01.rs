//! v0.1 acceptance scenario 1 (`fixtures/acceptance/01_two_screen_app/EXPECTED.md`), driven
//! headlessly through [`Session`]: typing, taps by accessibility identifier and by text,
//! navigation push and pop, state owned by the pushed screen, light and dark frames.

#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::float_cmp)]

use std::path::{Path, PathBuf};

use swiftpeek_index::{ProjectIndex, Severity};
use swiftpeek_runtime::{Assets, Key, RenderOptions, Rendered, Scheme, Session};

fn app_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/acceptance/01_two_screen_app")
}

fn open(file: &str, scheme: Scheme) -> Session {
    let mut index = ProjectIndex::new(app_dir());
    index.refresh();
    let assets = Assets::scan(index.root());
    let options = RenderOptions {
        scheme,
        ..RenderOptions::default()
    };
    Session::open(&index, file, 0, options, assets).unwrap()
}

/// `true` if the node found by `locator` is shown disabled.
fn disabled(r: &Rendered, locator: &str) -> bool {
    r.prop(locator, "disabled").as_deref() == Some("true")
}

fn rows(r: &Rendered) -> Vec<String> {
    r.visible()
        .into_iter()
        .filter(|&i| r.tree.nodes[i].name == "NavigationLink")
        .map(|i| r.text_of(i))
        .collect()
}

fn no_warnings(r: &Rendered) {
    let bad: Vec<_> = r
        .diagnostics
        .iter()
        .filter(|d| d.severity >= Severity::Warning)
        .collect();
    assert!(bad.is_empty(), "{bad:#?}");
}

fn scenario(scheme: Scheme) {
    let mut s = open("ContentView.swift", scheme);
    let r = s.render();
    no_warnings(&r);
    // Initial look.
    assert!(r.shows_text("Tasks"), "large title");
    assert!(r.shows_text("NEW TASK") && r.shows_text("TASKS (2)"));
    assert_eq!(rows(&r), ["Buy milk", "Call Alice"]);
    assert!(disabled(&r, "#addButton"), "Add starts disabled");
    assert_eq!(r.text("#titleField").as_deref(), Some("Title"));

    // 1. Typing enables Add.
    assert!(s.type_text(Some("#titleField"), "Walk the dog", false, false));
    let r = s.render();
    assert_eq!(r.text("#titleField").as_deref(), Some("Walk the dog"));
    assert!(!disabled(&r, "#addButton"));
    assert!(s.focused().is_some(), "the field is focused");

    // 2. Add appends a row, clears the field and disables Add again.
    assert!(s.tap("#addButton"));
    let r = s.render();
    assert_eq!(rows(&r), ["Buy milk", "Call Alice", "Walk the dog"]);
    assert!(r.shows_text("TASKS (3)"));
    assert_eq!(r.text("#titleField").as_deref(), Some("Title"));
    assert!(disabled(&r, "#addButton"));

    // 3. Spaces only: Add stays disabled and submitting adds nothing.
    assert!(s.type_text(Some("#titleField"), "  ", false, false));
    let r = s.render();
    assert!(disabled(&r, "#addButton"));
    assert!(!s.tap("#addButton"), "a disabled button does not react");
    assert!(s.key(Key::Return));
    let r = s.render();
    assert_eq!(rows(&r).len(), 3);
    // Clear the spaces (the field keeps what was typed).
    assert!(s.type_text(Some("#titleField"), "", true, false));
    assert!(s.key(Key::Escape));
    assert_eq!(s.focused(), None);

    // 4. Opening the new task pushes the detail screen.
    assert!(s.tap("Walk the dog"));
    let r = s.render();
    no_warnings(&r);
    assert_eq!(r.text("#detailTitle").as_deref(), Some("Walk the dog"));
    assert!(r.shows_text("Detail"), "inline title");
    assert_eq!(r.text("BackButton").as_deref(), Some("Tasks"));
    assert_eq!(r.prop("#doneToggle", "isOn").as_deref(), Some("false"));
    assert_eq!(r.text("#statusLabel").as_deref(), Some("In progress"));
    assert_eq!(r.text("#likesLabel").as_deref(), Some("0 likes"));
    assert!(!r.shows_text("TASKS (3)"), "the list is covered");

    // 5. Likes.
    assert!(s.tap("#likeButton"));
    assert_eq!(s.render().text("#likesLabel").as_deref(), Some("1 like"));
    assert!(s.tap("#likeButton"));
    assert_eq!(s.render().text("#likesLabel").as_deref(), Some("2 likes"));

    // 6. Done.
    assert!(s.tap("#doneToggle"));
    let r = s.render();
    assert_eq!(r.prop("#doneToggle", "isOn").as_deref(), Some("true"));
    assert_eq!(r.text("#statusLabel").as_deref(), Some("Completed"));

    // 7. Back to the list, its state intact.
    assert!(s.navigate_back());
    let r = s.render();
    assert_eq!(rows(&r), ["Buy milk", "Call Alice", "Walk the dog"]);
    assert_eq!(r.text("#titleField").as_deref(), Some("Title"));
    assert!(r.find("#detailTitle").is_none());

    // 8. Reopening shows a fresh detail.
    assert!(s.tap("Walk the dog"));
    let r = s.render();
    assert_eq!(r.text("#likesLabel").as_deref(), Some("0 likes"));
    assert_eq!(r.prop("#doneToggle", "isOn").as_deref(), Some("false"));

    // The back button pops too.
    assert!(s.tap("BackButton"));
    let r = s.render();
    assert!(r.find("#detailTitle").is_none());
    no_warnings(&r);
}

#[test]
fn acceptance_01_light() {
    swiftpeek_interp::on_large_stack(|| scenario(Scheme::Light)).unwrap();
}

#[test]
fn acceptance_01_dark() {
    swiftpeek_interp::on_large_stack(|| scenario(Scheme::Dark)).unwrap();
}

/// Step 9: switching the appearance at any step keeps the state; light and dark frames differ
/// only by colors.
#[test]
fn acceptance_01_appearance_switch_keeps_state() {
    swiftpeek_interp::on_large_stack(|| {
        let mut s = open("ContentView.swift", Scheme::Light);
        s.render();
        assert!(s.tap("Buy milk"));
        let light = s.render();
        assert!(s.tap("#likeButton"));
        s.set_scheme(Scheme::Dark);
        let dark = s.render();
        assert_eq!(dark.text("#likesLabel").as_deref(), Some("1 like"));
        assert_ne!(light.frame.rgba, dark.frame.rgba);
        assert_eq!(light.frame.width, dark.frame.width);
        assert_eq!(light.tree.nodes.len(), dark.tree.nodes.len());
    })
    .unwrap();
}

/// The `Detail` preview renders inside its own navigation stack.
#[test]
fn acceptance_01_detail_preview() {
    swiftpeek_interp::on_large_stack(|| {
        let mut s = open("DetailView.swift", Scheme::Light);
        let r = s.render();
        no_warnings(&r);
        assert_eq!(r.text("#detailTitle").as_deref(), Some("Buy milk"));
        assert!(r.find("BackButton").is_none());
    })
    .unwrap();
}
