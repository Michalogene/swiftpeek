#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[test]
fn system_dpi_is_plausible() {
    let dpi = super::system_dpi();
    if cfg!(windows) {
        let dpi = dpi.expect("GetDpiForSystem returned 0");
        assert!((72..=960).contains(&dpi), "dpi = {dpi}");
    } else {
        assert_eq!(dpi, None);
    }
}

#[cfg(windows)]
mod windows {
    use std::io::{BufRead, BufReader, Write};
    use std::path::Path;
    use std::sync::mpsc;
    use std::time::Duration;

    use swiftpeek_protocol::json;
    use swiftpeek_protocol::wire::{self, ClientMsg};

    use crate::client::Client;
    use crate::instance::{Instance, SingleInstance};
    use crate::pipe::PipeServer;

    fn unique(name: &str) -> String {
        format!("unit-{}-{name}", std::process::id())
    }

    #[test]
    fn instance_names_are_per_user_and_sanitized() {
        let a = Instance::current(None).unwrap();
        assert!(a.sid.starts_with("S-1-"), "{}", a.sid);
        assert_eq!(a.pipe_name(), format!(r"\\.\pipe\swiftpeek-{}", a.sid));
        assert_eq!(a.mutex_name(), format!(r"Local\swiftpeek-{}", a.sid));
        let b = Instance::current(Some("t e/s\\t-1")).unwrap();
        assert_eq!(b.base, format!("swiftpeek-{}-test-1", a.sid));
        let c = Instance::current(Some("../..")).unwrap();
        assert_eq!(c.base, a.base);
    }

    #[test]
    fn the_instance_mutex_is_exclusive() {
        let inst = Instance::current(Some(&unique("mutex"))).unwrap();
        let first = SingleInstance::acquire(&inst).unwrap();
        assert!(first.is_some());
        assert!(SingleInstance::acquire(&inst).unwrap().is_none());
        drop(first);
        assert!(SingleInstance::acquire(&inst).unwrap().is_some());
    }

    #[test]
    fn pipe_round_trip_and_exclusive_name() {
        let inst = Instance::current(Some(&unique("pipe"))).unwrap();
        let name = inst.pipe_name();
        let mut server = PipeServer::bind(&name, &inst.sid).unwrap();
        // A second server cannot take the name (FILE_FLAG_FIRST_PIPE_INSTANCE).
        assert!(PipeServer::bind(&name, &inst.sid).is_err());
        let t = std::thread::spawn(move || {
            for _ in 0..2 {
                let conn = server.accept().unwrap();
                let mut r = BufReader::new(conn.try_clone().unwrap());
                let mut w = conn;
                let mut line = String::new();
                while r.read_line(&mut line).unwrap() > 0 {
                    let reply = match wire::decode_client(line.trim_end()).unwrap() {
                        ClientMsg::Hello => wire::encode_hello(&wire::Hello {
                            version: "test".into(),
                            wire: wire::WIRE_VERSION,
                            pid: 7,
                        }),
                        ClientMsg::Call { tool, .. } => wire::encode_outcome(
                            &swiftpeek_protocol::Outcome::ok(tool, json!({ "ok": true })),
                        ),
                        _ => wire::encode_outcome(&swiftpeek_protocol::Outcome::ok(
                            "other",
                            json!({}),
                        )),
                    };
                    writeln!(w, "{reply}").unwrap();
                    line.clear();
                }
            }
        });
        for _ in 0..2 {
            let mut c = Client::connect(&name, Duration::from_secs(2)).unwrap();
            assert_eq!(c.hello().unwrap().pid, 7);
            let out = c
                .send(&ClientMsg::Call {
                    tool: "tap".into(),
                    arguments: json!({ "target": "Add" }),
                    show: false,
                })
                .unwrap();
            assert_eq!(out.summary, "tap");
            assert_eq!(out.data["ok"], true);
        }
        t.join().unwrap();
        // Nobody listens on an unknown name.
        let err = Client::connect(&format!("{name}-none"), Duration::ZERO).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::NotFound);
    }

    #[test]
    fn watcher_reports_debounced_changes() {
        let dir = std::env::temp_dir().join(unique("watch"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Sources")).unwrap();
        let (tx, rx) = mpsc::channel();
        let w = crate::watch::watch(&dir, move |batch| {
            let _ = tx.send(batch);
        })
        .unwrap();
        assert_eq!(w.root(), dir.as_path());
        let file = dir.join("Sources").join("View.swift");
        // An editor's atomic save: temp file, then rename over the target.
        std::fs::write(dir.join("Sources").join("View.swift.tmp"), "a").unwrap();
        std::fs::rename(dir.join("Sources").join("View.swift.tmp"), &file).unwrap();
        std::fs::write(&file, "struct V {}").unwrap();
        let batch = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(batch.contains(&file), "{batch:?}");
        // One batch for the whole save.
        assert!(rx.recv_timeout(Duration::from_millis(150)).is_err());
        drop(w);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn relevant_changes() {
        for p in [
            "C:/p/Sources/App/ContentView.swift",
            "C:/p/Assets.xcassets/Logo.imageset/Contents.json",
            "C:/p/Resources/photo.PNG",
            "C:/p/Resources/Fonts/Brand-Bold.otf",
            "C:/p/Assets.xcassets/Brand.colorset/Contents.json",
            "C:/p/Package.swift",
            "C:/p/App.xcodeproj/project.pbxproj",
            "C:/p/App/hero.jpg",
        ] {
            assert!(crate::is_relevant_change(Path::new(p)), "{p}");
        }
        for p in [
            "C:/p/.git/index",
            "C:/p/.build/debug/x.swift",
            "C:/p/DerivedData/a.swift",
            "C:/p/README.md",
            "C:/p/Sources/notes.txt",
        ] {
            assert!(!crate::is_relevant_change(Path::new(p)), "{p}");
        }
    }

    #[test]
    fn windows_stay_inside_the_work_area() {
        use crate::window::clamp_to_work;
        use windows_sys::Win32::Foundation::RECT;
        // A second monitor to the right of a 2560-wide primary, 1020 px of work height.
        let work = RECT {
            left: 2560,
            top: 303,
            right: 4480,
            bottom: 1323,
        };
        assert_eq!(clamp_to_work(3874, 303, 606, 900, &work), (3874, 303));
        assert_eq!(clamp_to_work(4200, 900, 606, 900, &work), (3874, 423));
        assert_eq!(clamp_to_work(0, 0, 606, 900, &work), (2560, 303));
        // Larger than the work area: the top-left corner stays visible.
        assert_eq!(clamp_to_work(3000, 600, 606, 1258, &work), (3000, 303));
    }

    #[test]
    fn dropped_folders_open_their_first_preview() {
        use crate::app::dropped_file;
        use std::fs;
        let dir = std::env::temp_dir().join(format!("swiftpeek-drop-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join(".build")).unwrap();
        fs::create_dir_all(dir.join("Sources")).unwrap();
        fs::write(dir.join(".build/A.swift"), "#Preview { Text(\"x\") }").unwrap();
        fs::write(dir.join("Sources/Helper.swift"), "struct H {}").unwrap();
        fs::write(dir.join("Sources/View.swift"), "#Preview { Text(\"v\") }").unwrap();
        fs::write(dir.join("notes.txt"), "").unwrap();
        // A folder: its first Swift file with a preview, build directories skipped.
        assert_eq!(
            dropped_file(std::slice::from_ref(&dir)),
            Some(dir.join("Sources/View.swift"))
        );
        // Files: the first Swift file wins over other files and folders.
        let helper = dir.join("Sources/Helper.swift");
        assert_eq!(
            dropped_file(&[dir.join("notes.txt"), dir.clone(), helper.clone()]),
            Some(helper)
        );
        // Nothing Swift: nothing to open.
        assert_eq!(dropped_file(&[dir.join("notes.txt")]), None);
        fs::remove_file(dir.join("Sources/View.swift")).unwrap();
        assert_eq!(
            dropped_file(&[dir.join("Sources")]),
            Some(dir.join("Sources/Helper.swift"))
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn zoom_shortcuts_follow_the_keyboard_layout() {
        use crate::window::{cmd, zoom_shortcut};
        // US: `=` / `-` keys (VK_OEM_PLUS / VK_OEM_MINUS), numeric keypad, `0`.
        assert_eq!(zoom_shortcut(0xBB, '='), Some(cmd::ZOOM_IN));
        assert_eq!(zoom_shortcut(0xBD, '-'), Some(cmd::ZOOM_OUT));
        assert_eq!(zoom_shortcut(0x6B, '\0'), Some(cmd::ZOOM_IN));
        assert_eq!(zoom_shortcut(0x6D, '\0'), Some(cmd::ZOOM_OUT));
        assert_eq!(zoom_shortcut(0x30, '0'), Some(cmd::ZOOM_RESET));
        // AZERTY: `-` is the `6` key, `0` types `\u{e0}`.
        assert_eq!(zoom_shortcut(0x36, '-'), Some(cmd::ZOOM_OUT));
        assert_eq!(zoom_shortcut(0x30, '\u{e0}'), Some(cmd::ZOOM_RESET));
        assert_eq!(zoom_shortcut(0x36, '6'), None);
        assert_eq!(zoom_shortcut(0x41, 'a'), None);
    }

    #[test]
    fn actual_size_fits_the_work_area() {
        use crate::window::{TOOLBAR, actual_size_zoom};
        let h = 900.0; // device frame height in points
        // Plenty of room at 100 % DPI: actual size.
        assert_eq!(actual_size_zoom(1400, 96, h), 1.0);
        // A 1080p monitor at 150 %: 1.0 would need (900 + 48) × 1.5 = 1422 px > 1032 px.
        let z = actual_size_zoom(1032, 144, h);
        assert!(z < 1.0);
        assert!(((h + TOOLBAR) * 1.5 * z - 1032.0).abs() < 0.5, "{z}");
        // Never below the minimum zoom, whatever the work area.
        assert!(actual_size_zoom(10, 192, h) > 0.3);
        assert_eq!(actual_size_zoom(1000, 96, -TOOLBAR), 1.0);
    }

    #[test]
    fn a_window_fits_the_monitor_it_lands_on() {
        use crate::window::{TOOLBAR, fitted_zoom};
        use windows_sys::Win32::Foundation::RECT;
        let work = |width: i32, height: i32| RECT {
            left: 1000,
            top: 50,
            right: 1000 + width,
            bottom: 50 + height,
        };
        let phone = (492.0, 964.0); // device frame in points
        // A large screen: the zoom the person had.
        assert_eq!(fitted_zoom(1.0, &work(2560, 1400), 96, phone), 1.0);
        assert_eq!(fitted_zoom(1.2, &work(2560, 1400), 96, phone), 1.2);
        // A 1080p laptop at 125 %: the device and its toolbar fit, with room around.
        let laptop = work(1920, 1032);
        let z = fitted_zoom(1.0, &laptop, 120, phone);
        let height = (phone.1 + TOOLBAR) * 1.25 * z;
        assert!(z < 1.0 && (height - (1032.0 - 48.0)).abs() < 0.5, "{z}");
        // A window that already fits is left alone, and going back restores the zoom.
        assert_eq!(fitted_zoom(0.5, &laptop, 120, phone), 0.5);
        assert_eq!(fitted_zoom(1.0, &work(2560, 1400), 96, phone), 1.0);
        // Landscape: the width counts too.
        let z = fitted_zoom(1.0, &work(800, 1400), 96, (964.0, 492.0));
        assert!((964.0 * z - 752.0).abs() < 0.5, "{z}");
        // Never below the smallest zoom.
        assert!(fitted_zoom(1.0, &work(10, 10), 96, phone) >= 0.35);
    }

    /// Red of the pixel `(x, y)` of a window filled with an opaque `grey`, once `draw` has drawn.
    fn over_grey(
        grey: u8,
        (x, y): (usize, usize),
        draw: impl Fn(&mut crate::hud::Canvas<'_>),
    ) -> u8 {
        let mut pixels = [grey, grey, grey, 255].repeat(100 * 100);
        draw(&mut crate::hud::Canvas {
            pixels: &mut pixels,
            width: 100,
            height: 100,
        });
        assert!(pixels.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
        pixels[(y * 100 + x) * 4 + 2]
    }

    #[test]
    fn the_touch_disc_shows_on_light_and_dark_screens() {
        use crate::hud::{Area, centred, touch_disc};
        let disc = touch_disc(1.0);
        let at = centred(&disc, (50, 50));
        assert_eq!((at.x0 + at.x1) / 2, 50);
        let all = Area::new(0, 0, 100, 100);
        for (grey, name) in [(255u8, "white"), (0, "black")] {
            let red = |p, clip| {
                over_grey(grey, p, |c| {
                    c.draw(&disc.rgba, disc.width, disc.height, (at.x0, at.y0), clip);
                })
            };
            assert!(red((50, 50), all).abs_diff(grey) > 30, "{name}");
            assert_eq!(red((2, 2), all), grey, "{name}: outside the disc");
            // Clipped to the screen of the device.
            assert_eq!(red((50, 50), Area::new(0, 0, 40, 100)), grey, "{name}");
        }
        // Partly out of the window: no panic, and the visible part is drawn.
        let edge = |c: &mut crate::hud::Canvas<'_>| {
            c.draw(&disc.rgba, disc.width, disc.height, (-20, -20), all);
            c.draw(&disc.rgba, disc.width, disc.height, (90, 95), all);
            c.draw(&disc.rgba, disc.width, disc.height, (500, 500), all);
        };
        assert_ne!(over_grey(255, (3, 3), edge), 255);
    }

    #[test]
    fn labels_stay_inside_the_window() {
        use crate::hud::label;
        use crate::window::copy_message;
        let done = copy_message(true, true);
        assert_eq!(done.text, "Screenshot copied");
        assert!(done.icon.is_some());
        assert!(copy_message(true, false).icon.is_none());
        assert_ne!(
            copy_message(true, false).text,
            copy_message(false, false).text
        );
        // Buttons at both ends of the toolbar, at 100 % and at the smallest zooms.
        for (zoom, scale) in [(1.0f32, 1.0f32), (0.6, 0.9), (0.35, 0.35)] {
            for center in [70.0, 246.0, 420.0] {
                let s = label(done, center, 48.0, 492.0, zoom, scale);
                let right = s.at.0 + s.frame.width as i32;
                assert!(s.at.0 >= 0 && right as f32 <= 492.0 * scale + 2.0, "{zoom}");
                assert!(s.frame.rgba.as_chunks::<4>().0.iter().any(|p| p[3] > 200));
            }
        }
        // Zoomed out, the text is larger in points: it stays readable.
        let height = |zoom| label(done, 246.0, 48.0, 492.0, zoom, 1.0).frame.height;
        assert!(height(0.6) > height(1.0));
    }

    #[test]
    fn the_caret_maps_to_client_pixels() {
        use crate::window::caret_px;
        let caret = swiftpeek_layout::Rect::new(20.0, 100.0, 2.0, 22.0);
        // Scale 1.5, screen at (30, 24) in the frame, 72 px toolbar strip.
        assert_eq!(caret_px(caret, 1.5, (30, 24), 72), (60, 246, 3, 33));
        // A zero-width caret still gets one pixel.
        let thin = swiftpeek_layout::Rect::new(0.0, 0.0, 0.0, 0.0);
        assert_eq!(caret_px(thin, 2.0, (0, 0), 0), (0, 0, 1, 1));
    }

    #[test]
    fn toolbar_icons_exist() {
        for name in [
            "list.bullet",
            "iphone",
            "moon.fill",
            "sun.max.fill",
            "arrow.counterclockwise",
            "pin.fill",
            "pin",
            "camera",
            "minus.magnifyingglass",
            "plus.magnifyingglass",
            "xmark",
            "checklist",
            "checkmark",
            "checkmark.circle.fill",
        ] {
            let s = swiftpeek_symbols::resolve(name, false);
            assert!(s.is_some_and(|s| !s.glyph.is_empty()), "{name}");
        }
    }
}

#[cfg(windows)]
#[test]
fn window_title_counts_hig_findings_and_voiceover_stops_only_with_their_overlay() {
    use crate::window::window_title;
    use swiftpeek_engine::SessionId;
    let s1 = SessionId(1);
    assert_eq!(window_title(s1, None, None, None), "SwiftPeek [s1]");
    assert_eq!(
        window_title(SessionId(2), Some("A.swift"), None, None),
        "SwiftPeek — A.swift [s2]"
    );
    assert_eq!(
        window_title(s1, Some("A.swift"), Some(1), None),
        "SwiftPeek — A.swift [s1] — HIG: 1 finding"
    );
    assert_eq!(
        window_title(s1, Some("A.swift"), Some(0), Some(2)),
        "SwiftPeek — A.swift [s1] — HIG: 0 findings — VoiceOver: 2 stops"
    );
    assert_eq!(
        window_title(s1, Some("A.swift"), None, Some(1)),
        "SwiftPeek — A.swift [s1] — VoiceOver: 1 stop"
    );
}

/// New windows open left of the others, then cascade when the row is full.
#[cfg(windows)]
#[test]
fn new_windows_open_beside_the_others() {
    use crate::window::free_spot;
    use windows_sys::Win32::Foundation::RECT;
    let work = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1040,
    };
    let rect = |x: i32, y: i32| RECT {
        left: x,
        top: y,
        right: x + 400,
        bottom: y + 900,
    };
    assert_eq!(free_spot(400, 900, &work, &[]), (1496, 24));
    let first = rect(1496, 24);
    assert_eq!(free_spot(400, 900, &work, &[first]), (1084, 24));
    // A window moved elsewhere leaves its corner free.
    assert_eq!(free_spot(400, 900, &work, &[rect(100, 100)]), (1496, 24));
    let row = [first, rect(1084, 24), rect(672, 24), rect(260, 24)];
    let (x, y) = free_spot(400, 900, &work, &row);
    assert_eq!((x, y), (292, 56), "cascaded from the last window, clamped");
}

/// One watcher per project root, none for a root inside another.
#[cfg(windows)]
#[test]
fn watched_roots_are_the_outermost() {
    use std::collections::BTreeSet;
    use std::path::PathBuf;
    let roots: BTreeSet<PathBuf> = ["C:/p/Shop", "C:/p/Shop/Sub", "C:/p/Other", "C:/p/ShopX"]
        .into_iter()
        .map(PathBuf::from)
        .collect();
    let kept: Vec<PathBuf> = crate::app::outermost(&roots).into_iter().collect();
    assert_eq!(
        kept,
        ["C:/p/Other", "C:/p/Shop", "C:/p/ShopX"].map(PathBuf::from)
    );
}

/// The HIG overlay changes the window's pixels only: the engine's screenshot PNG is the same
/// before and after the findings are computed and drawn.
#[cfg(windows)]
#[test]
fn hig_overlay_draws_in_the_window_and_never_in_screenshots() {
    use swiftpeek_engine::{Engine, EngineHandle};
    use swiftpeek_protocol::{json, parse_request};

    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/hig");
    let path = root.join("TouchTargets.swift").display().to_string();
    let engine = EngineHandle::<Engine>::spawn().unwrap();
    let open = parse_request(
        "open_preview",
        &json!({ "path": path, "root": root.display().to_string() }),
    )
    .unwrap();
    assert!(!engine.call(open).is_error);
    let shot = || {
        let req = parse_request("screenshot", &json!({ "scale": 1 })).unwrap();
        engine.call(req).images[0].bytes.clone()
    };
    let before = shot();
    let (plain, overlaid, findings) = engine
        .run(|e: &mut Engine| {
            let view = e.view();
            let findings = e.hig_findings();
            let mut text = swiftpeek_text::TextSystem::new();
            let bezel = swiftpeek_runtime::bezel::Bezel::new(view.device, 1.0);
            let plain = crate::app::render_frame(&view, 1.0, &bezel, &mut text, None, None);
            let overlaid =
                crate::app::render_frame(&view, 1.0, &bezel, &mut text, Some(&findings), None);
            (plain, overlaid, findings.len())
        })
        .unwrap();
    assert_eq!(findings, 3);
    assert_eq!(plain.hig, None);
    assert_eq!(overlaid.hig, Some(3));
    assert_ne!(plain.rgba, overlaid.rgba);
    assert_eq!(before, shot());
    // The accessibility inspector too: window pixels only.
    let (inspected, stops) = engine
        .run(|e: &mut Engine| {
            let view = e.view();
            let stops = e.accessibility_items();
            let mut text = swiftpeek_text::TextSystem::new();
            let bezel = swiftpeek_runtime::bezel::Bezel::new(view.device, 1.0);
            let frame = crate::app::render_frame(&view, 1.0, &bezel, &mut text, None, Some(&stops));
            (frame, stops.len())
        })
        .unwrap();
    assert!(stops > 0);
    assert_eq!(inspected.voiceover, Some(stops));
    assert_ne!(plain.rgba, inspected.rgba);
    assert_eq!(before, shot());
}
