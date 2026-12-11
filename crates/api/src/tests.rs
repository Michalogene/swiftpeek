use super::*;

#[test]
fn crate_name_is_prefixed() {
    assert!(CRATE_NAME.starts_with("swiftpeek-"));
}

#[test]
fn bundled_interface_builds_without_problems() {
    let problems = api().problems();
    assert!(
        problems.is_empty(),
        "registry problems:\n{}",
        problems.join("\n")
    );
    assert!(api().types().count() > 150);
}

#[test]
fn nested_types_resolve_relative_to_their_context() {
    let a = api();
    assert_eq!(a.resolve_name("Weight", Some("Font")), Some("Font.Weight"));
    assert_eq!(a.resolve_name("Font.Weight", None), Some("Font.Weight"));
    assert_eq!(a.resolve_name("SwiftUI.Color", None), Some("Color"));
    assert_eq!(a.resolve_name("Nope", Some("Font")), None);
    let system = &a.get("Font").unwrap().static_methods["system"][0];
    assert_eq!(
        system.params[1].ty,
        Ty::Optional(Box::new(Ty::named("Font.Weight")))
    );
}

#[test]
fn implicit_members_resolve_against_the_expected_type() {
    let a = api();
    assert!(matches!(
        a.static_member("Font", "headline"),
        Some(StaticMember::Property { owner: "Font", .. })
    ));
    assert!(matches!(
        a.static_member("Font.Weight", "bold"),
        Some(StaticMember::Case {
            owner: "Font.Weight",
            ..
        })
    ));
    assert!(matches!(
        a.static_member("Font", "system"),
        Some(StaticMember::Methods { owner: "Font", .. })
    ));
    // Protocol: its own statics first, then its conformers'.
    assert!(matches!(
        a.static_member("ShapeStyle", "secondary"),
        Some(StaticMember::Property {
            owner: "ShapeStyle",
            ..
        })
    ));
    assert!(matches!(
        a.static_member("ShapeStyle", "red"),
        Some(StaticMember::Property { owner: "Color", .. })
    ));
    assert!(matches!(
        a.static_member("ShapeStyle", "ultraThinMaterial"),
        Some(StaticMember::Property {
            owner: "Material",
            ..
        })
    ));
    assert!(matches!(
        a.static_member("PrimitiveButtonStyle", "borderedProminent"),
        Some(StaticMember::Property {
            owner: "PrimitiveButtonStyle",
            ..
        })
    ));
    assert!(matches!(
        a.static_member("Edge", "Set"),
        Some(StaticMember::Type("Edge.Set"))
    ));
    assert!(a.static_member("Font", "nothing").is_none());
}

#[test]
fn conformance_and_views() {
    let a = api();
    assert!(a.is_view("Text"));
    assert!(a.is_view("RoundedRectangle"));
    assert!(a.conforms_to("RoundedRectangle", "ShapeStyle"));
    assert!(a.conforms_to("PlainButtonStyle", "PrimitiveButtonStyle"));
    assert!(!a.is_view("Font"));
    assert_eq!(
        a.ancestors("Circle")[..3],
        ["Circle", "InsettableShape", "Shape"]
    );
}

#[test]
fn methods_are_found_on_ancestors_most_specific_first() {
    let a = api();
    let font = a.methods("Text", "font");
    assert_eq!(font.len(), 2);
    assert_eq!(font[0].result, Some(Ty::named("Text")));
    assert_eq!(font[1].result, Some(Ty::named("View")));
    assert!(!a.methods("Circle", "fill").is_empty());
    assert!(!a.methods("Circle", "padding").is_empty());
    assert!(a.methods("Font", "padding").is_empty());
}

#[test]
fn builder_parameters_are_detected() {
    let a = api();
    let vstack = &a.inits("VStack")[0];
    assert!(vstack.params[2].builder);
    assert!(!vstack.params[0].builder);
    let button = &a.inits("Button")[0];
    assert_eq!(button.selector(), "init(action:label:)");
    assert!(!button.params[0].builder);
    assert!(button.params[1].builder);
    let toolbar = &a.methods("Text", "toolbar")[0];
    assert!(toolbar.params[0].builder);
}

#[test]
fn defaults_are_kept_as_written() {
    let a = api();
    let padding = &a.methods("View", "padding")[0];
    assert_eq!(padding.params[0].default.as_deref(), Some(".all"));
    assert_eq!(padding.params[1].default.as_deref(), Some("nil"));
}

#[test]
fn overloads_are_selected_by_labels() {
    let a = api();
    let shapes = |labels: &[(Option<&'static str>, bool)]| -> Vec<ArgShape<'static>> {
        labels
            .iter()
            .map(|&(label, trailing)| ArgShape { label, trailing })
            .collect()
    };
    let frame = a.methods("View", "frame");
    let max_width = shapes(&[(Some("maxWidth"), false)]);
    let fits: Vec<String> = frame
        .iter()
        .filter(|f| match_call(&f.params, &max_width).is_some())
        .map(|f| f.selector())
        .collect();
    assert_eq!(
        fits,
        ["frame(minWidth:idealWidth:maxWidth:minHeight:idealHeight:maxHeight:alignment:)"]
    );
    let button = a.inits("Button");
    let call = shapes(&[(None, false), (Some("role"), false), (None, true)]);
    let fits: Vec<String> = button
        .iter()
        .filter(|f| match_call(&f.params, &call).is_some())
        .map(|f| f.selector())
        .collect();
    assert_eq!(fits, ["init(_:role:action:)"]);
}

#[test]
fn ty_from_ast_and_display() {
    let parsed = swiftpeek_syntax::parse_file(
        "let a: [String: Int]? = nil\nlet b: (Int) -> some View = f\nlet c: Optional<Array<Int>> = nil\n",
    );
    let tys: Vec<String> = parsed
        .ast
        .decls()
        .filter_map(|d| match &d.kind {
            swiftpeek_syntax::ast::DeclKind::Var(v) => v.bindings[0].ty.as_ref().map(Ty::from_ast),
            _ => None,
        })
        .map(|t| t.to_string())
        .collect();
    assert_eq!(tys, ["[String: Int]?", "(Int) -> View", "[Int]?"]);
    assert!(Ty::named("CGFloat").is_float());
    assert!(Ty::Optional(Box::new(Ty::named("Int"))).is_numeric());
}
