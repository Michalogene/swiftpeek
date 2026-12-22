#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use super::*;

fn parse(tool: &str, args: Json) -> Result<Request, ArgError> {
    parse_request(tool, &args)
}

#[test]
fn targets() {
    assert_eq!(parse_target(&json!("e12")), Ok(Target::Ref("e12".into())));
    assert_eq!(
        parse_target(&json!("Sign in")),
        Ok(Target::Text("Sign in".into()))
    );
    assert_eq!(parse_target(&json!("e")), Ok(Target::Text("e".into())));
    assert_eq!(
        parse_target(&json!({"id": "a"})),
        Ok(Target::Id("a".into()))
    );
    assert_eq!(
        parse_target(&json!({"text": "Go"})),
        Ok(Target::Text("Go".into()))
    );
    assert_eq!(
        parse_target(&json!({"role": "button", "name": "Save"})),
        Ok(Target::Role {
            role: "button".into(),
            name: Some("Save".into())
        })
    );
    assert_eq!(
        parse_target(&json!({"point": {"x": 10, "y": 20.5}})),
        Ok(Target::Point { x: 10.0, y: 20.5 })
    );
    assert!(parse_target(&json!({"ref": "x1"})).is_err());
    assert!(parse_target(&json!({"id": "a", "text": "b"})).is_err());
    assert!(parse_target(&json!(3)).is_err());
    assert!(parse_target(&json!("")).is_err());
    assert!(parse_target(&json!({"point": {"x": "1"}})).is_err());
}

#[test]
fn every_tool_parses_its_minimal_call() {
    let minimal = [
        ("open_preview", json!({"path": "A.swift"})),
        ("screenshot", json!({})),
        ("get_ui_tree", json!(null)),
        ("tap", json!({"target": "e1"})),
        ("type_text", json!({"text": "hi"})),
        ("press_key", json!({"key": "Return"})),
        ("scroll", json!({"direction": "down"})),
        ("drag", json!({"from": "e1", "by": {"dy": 40}})),
        ("navigate_back", json!({})),
        ("set_environment", json!({"appearance": "dark"})),
        ("get_diagnostics", json!({})),
        ("reset_state", json!({})),
        ("list_sessions", json!({})),
        ("close_session", json!({"session": "s1"})),
        ("capabilities", json!({})),
    ];
    assert_eq!(minimal.len(), TOOL_NAMES.len());
    for (tool, args) in minimal {
        assert!(TOOL_NAMES.contains(&tool));
        parse(tool, args).unwrap_or_else(|e| panic!("{tool}: {e}"));
    }
    let specs = tool_specs();
    let names: Vec<&str> = specs.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, TOOL_NAMES);
}

#[test]
fn tap_counts_long_presses_and_drags_parse() {
    let r = parse("tap", json!({"target": "e1", "count": 2})).unwrap();
    assert!(matches!(
        r.command,
        Command::Tap {
            count: 2,
            duration: None,
            ..
        }
    ));
    let r = parse("tap", json!({"target": "e1", "duration": 1.5})).unwrap();
    assert!(matches!(r.command, Command::Tap { count: 1, duration: Some(d), .. } if d == 1.5));
    assert!(parse("tap", json!({"target": "e1", "count": 4})).is_err());
    assert!(parse("tap", json!({"target": "e1", "count": 2, "duration": 1})).is_err());
    let r = parse(
        "drag",
        json!({"from": {"point": {"x": 1, "y": 2}}, "to": "e3", "steps": 4}),
    )
    .unwrap();
    assert_eq!(
        r.command,
        Command::Drag {
            from: Target::Point { x: 1.0, y: 2.0 },
            to: DragTo::Target(Target::Ref("e3".into())),
            steps: Some(4),
            hold: 0.0,
        }
    );
    assert!(r.command.is_action());
    let r = parse("drag", json!({"from": "e1", "by": {"dx": -20}})).unwrap();
    assert!(
        matches!(r.command, Command::Drag { to: DragTo::By { dx, dy }, .. } if dx == -20.0 && dy == 0.0)
    );
    assert!(parse("drag", json!({"from": "e1"})).is_err(), "to or by");
    assert!(parse("drag", json!({"from": "e1", "to": "e2", "by": {"dx": 1}})).is_err());
    assert!(parse("drag", json!({"from": "e1", "by": {}})).is_err());
    assert!(parse("drag", json!({"from": "e1", "by": {"dx": 1}, "steps": 0})).is_err());
    let held = parse("drag", json!({"from": "e1", "to": "e2", "hold": 0.6})).unwrap();
    assert!(matches!(held.command, Command::Drag { hold, .. } if (hold - 0.6).abs() < 1e-9));
    assert!(parse("drag", json!({"from": "e1", "to": "e2", "hold": -1})).is_err());
}

#[test]
fn argument_errors_are_explicit() {
    let e = parse("tap", json!({"traget": "e1"})).unwrap_err();
    assert!(
        e.message.contains("traget") && e.message.contains("target"),
        "{e}"
    );
    assert!(!e.unknown_tool);
    let e = parse("tap", json!({})).unwrap_err();
    assert!(e.message.contains("requires"), "{e}");
    assert!(parse("open_preview", json!({})).is_err());
    assert!(parse("open_preview", json!({"path": "a", "view": "Foo()"})).is_err());
    assert!(parse("screenshot", json!({"scale": 9})).is_err());
    assert!(parse("screenshot", json!({"appearance": "sepia"})).is_err());
    assert!(parse("set_environment", json!({"appearance": "both"})).is_err());
    assert!(parse("set_environment", json!({"orientation": "sideways"})).is_err());
    assert!(matches!(
        parse("set_environment", json!({"orientation": "landscape"})),
        Ok(Request {
            command: Command::SetEnvironment {
                orientation: Some(Orientation::Landscape),
                ..
            },
            ..
        })
    ));
    assert!(parse("set_environment", json!({"theme": "ios17"})).is_err());
    for (name, ios) in [("auto", None), ("ios18", Some(18)), ("ios26", Some(26))] {
        assert!(matches!(
            parse("set_environment", json!({"theme": name})),
            Ok(Request {
                command: Command::SetEnvironment { theme: Some(t), .. },
                ..
            }) if t == ios
        ));
    }
    assert!(parse("scroll", json!({})).is_err());
    assert!(parse("get_ui_tree", json!({"include": ["colors"]})).is_err());
    assert!(parse("get_diagnostics", json!({"severity": "fatal"})).is_err());
    assert!(parse("tap", json!([1])).is_err());
    assert!(parse("capabilities", json!({"x": 1})).is_err());
    let e = parse("fly", json!({})).unwrap_err();
    assert!(e.unknown_tool);
}

#[test]
fn options() {
    let r = parse(
        "type_text",
        json!({"target": {"id": "f"}, "text": "a", "replace": true, "submit": true, "screenshot": true}),
    )
    .unwrap();
    assert!(r.screenshot);
    assert_eq!(
        r.command,
        Command::TypeText {
            target: Some(Target::Id("f".into())),
            text: "a".into(),
            replace: true,
            submit: true
        }
    );
    assert!(r.command.is_action());
    let r = parse("open_preview", json!({"path": "a", "preview": "Dark"})).unwrap();
    assert!(matches!(
        r.command,
        Command::OpenPreview { preview: Some(PreviewSel::Name(ref n)), .. } if n == "Dark"
    ));
    let r = parse(
        "get_ui_tree",
        json!({"include": ["source", "state"], "depth": 2}),
    )
    .unwrap();
    let Command::GetUiTree { include, depth, .. } = r.command else {
        panic!()
    };
    assert_eq!(depth, Some(2));
    assert!(include.source && include.state && !include.frames);
    let o = Outcome::error("target.not-found", "nothing", json!({"candidates": []}));
    assert!(o.is_error);
    assert_eq!(o.data["error"]["code"], "target.not-found");
}

#[test]
fn sessions_are_addressed_by_id() {
    assert_eq!(SessionId::parse("s1"), Some(SessionId(1)));
    assert_eq!(
        SessionId::parse("s42").map(|s| s.to_string()),
        Some("s42".into())
    );
    for bad in ["", "s", "s0", "1", "S1", "s1x", "s-1", "s9999999999"] {
        assert_eq!(SessionId::parse(bad), None, "{bad}");
    }
    let r = parse("tap", json!({"target": "e1", "session": "s2"})).unwrap();
    assert_eq!(r.session, Some(SessionId(2)));
    assert_eq!(parse("tap", json!({"target": "e1"})).unwrap().session, None);
    let e = parse("tap", json!({"target": "e1", "session": 2})).unwrap_err();
    assert!(e.message.contains("session id"), "{e}");
    assert!(parse("screenshot", json!({"session": "two"})).is_err());
    // `capabilities` and `list_sessions` are not about one session.
    assert!(parse("capabilities", json!({"session": "s1"})).is_err());
    assert!(parse("list_sessions", json!({"session": "s1"})).is_err());
    assert!(
        parse("close_session", json!({})).is_err(),
        "close_session names it"
    );
    let r = parse("open_preview", json!({"path": "a", "new_session": true})).unwrap();
    assert!(matches!(
        r.command,
        Command::OpenPreview {
            new_session: true,
            ..
        }
    ));
    assert!(
        parse(
            "open_preview",
            json!({"path": "a", "new_session": true, "session": "s1"})
        )
        .is_err()
    );
    // Every tool that addresses a session advertises the argument.
    for spec in tool_specs() {
        let name = spec["name"].as_str().unwrap();
        let has = spec["inputSchema"]["properties"].get("session").is_some();
        assert_eq!(
            has,
            !matches!(name, "capabilities" | "list_sessions"),
            "{name}"
        );
    }
    assert_eq!(
        Request::new(Command::NavigateBack)
            .in_session(SessionId(3))
            .session,
        Some(SessionId(3))
    );
}
