use super::*;
use crate::{
    conditions,
    kit_notes::{self, When},
};
use eframe::egui::{pos2, vec2, Rect};
use vision::Detection;

#[test]
fn room_camera_voice_orders_and_mishearings_are_distinct_from_public_webcams_and_feeds() {
    for (words, action, target) in [
        ("Jay, open room camera.", "setup", ""),
        ("Start watching", "watch", ""),
        ("Watch the room", "watch", ""),
        ("Beobachte das Zimmer", "watch", ""),
        ("Show the Tapo camera", "preview", ""),
        ("Show both cameras", "preview", ""),
        ("Show me my camera feed", "preview", ""),
        ("Jay, show me where my mouse is.", "locate", "mouse"),
        ("Show me my keyboard on camera", "locate", "keyboard"),
        ("Put a red box around my gaming mouse", "locate", "mouse"),
        ("Zeig mir, wo meine Maus ist", "locate", "mouse"),
        ("Track my mouse live", "follow", "mouse"),
        ("Verfolge meine Computermaus", "follow", "mouse"),
        ("Stop tracking the mouse", "manual", "mouse"),
        ("Where did you last see my phone?", "recall", "cell phone"),
        ("Where is my mouse?", "recall", "mouse"),
        ("Wo hast du mein Handy zuletzt gesehen?", "recall", "cell phone"),
        ("Forget object locations", "clear_locations", ""),
        ("Hide the camera preview", "hide", ""),
        ("What can you see?", "describe", ""),
        ("Follow me", "follow", "me"),
        ("Track person two", "follow", "person 2"),
        ("Folge mir", "follow", "me"),
        ("Look left", "aim", "left"),
        ("Turn the camera right", "aim", "right"),
        ("Schau nach unten", "aim", "down"),
        ("Find my bottle with the camera", "find", "bottle"),
        ("Stop following me", "manual", ""),
        ("Stop watching", "stop", ""),
        ("Jay, stop watching me.", "stop", ""),
        ("Hör auf mich zu beobachten", "stop", ""),
    ] {
        let (tool, args) = crate::phrasings::route(words).unwrap_or_else(|| panic!("{words} not routed"));
        assert_eq!(tool, TOOL, "{words} {args}");
        assert_eq!(args["action"], action, "{words} {args}");
        assert_eq!(args["target"].as_str().unwrap_or(""), target, "{words}");
    }
    for text in [
        "stop watching ripgrep",
        "show me the webcams in berlin",
        "can i start watching",
        "don't start watching",
        "what are you watching",
        "play watch me",
        "find files",
        "find my phone",
        "show me where my mouse pointer is",
        "track my mouse cursor",
        "don't track my mouse",
        "show me where my mouse is and start playing music",
        "where is my keyboard driver",
        "look up the weather",
    ] {
        assert!(command(text).is_none(), "{text}");
    }
    assert!(is_stop("Jay, stop watching!"));
    assert!(!is_stop("stop watching a download"));
    for action in ["watch", "preview", "follow", "find", "aim", "locate", "clear_locations"] {
        let args = json!({"action":action,"target":"me"});
        assert!(!crate::tools::only_looks(TOOL, &args), "{action}");
        assert!(crate::ask_first::question("watch", TOOL, &args).is_some(), "{action}");
    }
    for action in ["describe", "status", "setup", "recall"] {
        assert!(crate::tools::only_looks(TOOL, &json!({"action":action})), "{action}");
    }
    assert!(crate::smart_home::guarded());
    assert!(crate::kit::acts_for_whoever_speaks(TOOL));
    assert_eq!(crate::hud_dock::id_prefix_for("the room camera"), Some(TOOL));
}

#[test]
fn room_camera_protocols_round_trip_and_compose_with_conditions() {
    for e in Event::ALL {
        let line = When::Sees(e).line();
        assert_eq!(kit_notes::when_of(&line), Some(When::Sees(e)), "{line}");
        let rule = kit_notes::rule_command(&format!("whenever {} then pause the music", line.to_lowercase())).unwrap();
        assert_eq!(rule["when"], json!({"kind":"sees","event":e}));
        assert_eq!(rule["then"], "pause the music");
    }
    assert_eq!(kit_notes::when_of("wenn ich mein Headset abnehme"), Some(When::Sees(Event::TakeOff)));
    assert_eq!(kit_notes::when_of("I get up from my chair"), Some(When::Sees(Event::Stand)));
    assert_eq!(kit_notes::when_of("I take my head set off"), Some(When::Sees(Event::TakeOff)));
    assert_eq!(kit_notes::when_of("I leave the room without my headset"), Some(When::Sees(Event::Leave(Some(false)))));
    assert_eq!(kit_notes::when_of("I leave the room with my headset on"), Some(When::Sees(Event::Leave(Some(true)))));
    assert!(Event::Leave(None).accepts(Event::Leave(Some(true))));
    assert!(!Event::Leave(Some(false)).accepts(Event::Leave(None)));
    assert!(kit_notes::rule_command("when i stand up i feel tall").is_none());
    let p = conditions::protocol_of("Whenever I stand up from my chair, only if my headset is on and music is playing, pause the music, turn off the desk lamp").unwrap();
    assert_eq!(p.when, ["I stand up"]);
    assert_eq!(p.only_if, ["my headset is on", "music is playing"]);
    assert_eq!(p.steps.len(), 2);
    for condition in ["I am standing", "I am sitting", "my headset is off", "my headset is on"] {
        assert_eq!(conditions::if_of(condition).unwrap().line(), condition);
    }
    assert_eq!(reading(), Reading::default());
}

#[test]
fn room_camera_uses_a_sealed_camera_account_only_on_its_original_lan_address() {
    let v = Vault::in_memory();
    let mut setup = Setup::default();
    for host in ["example.com", "http://example.com", "127.0.0.1", "0.0.0.0", "10.0.0.1:8080", "192.168.1.1/camera", "203.0.113.8"] {
        assert!(setup.camera(host, "fixture", "example", false).is_err());
    }
    setup.tapo = Some(setup.camera("192.168.10.8", "fixture", "example", false).unwrap());
    setup.usb = Some("Front".into());
    setup.save(&v).unwrap();
    let saved = Setup::load(&v);
    assert_eq!(saved.usb.as_deref(), Some("Front"));
    assert_eq!(saved.camera("192.168.10.8", "fixture", "", true).unwrap().password, "example");
    assert!(saved.camera("192.168.10.9", "fixture", "", false).is_err());
    assert!(saved.camera("192.168.10.8", "different", "", false).is_err());
    Setup::default().save(&v).unwrap();
    assert!(v.token(TOOL).is_none());
}

fn sample(face: Vec<f32>, x: f32, top: f32, wearing: bool) -> Detection {
    Detection {
        label: "person",
        score: 0.93,
        rect: Rect::from_center_size(pos2(x, 0.5), vec2(0.27, 0.7)),
        face,
        headset: if wearing { vec![0., 1.] } else { vec![1., 0.] },
        standing: None,
        eye_level: Some(top),
    }
}

#[test]
fn room_camera_recognises_only_enrolled_people_and_refuses_ambiguous_teaching() {
    let me = sample(vec![1., 0.], 0.27, 0.55, true);
    let visitor = sample(vec![0., 1.], 0.75, 0.4, true);
    let up = sample(vec![1., 0.], 0.26, 0.2, false);
    let v = Vault::in_memory();
    let mut p = Profiles::default();
    assert!(p.learn(Teach::Headset(true), std::slice::from_ref(&me)).is_err());
    assert!(p.learn(Teach::Face("me".into()), &[me.clone(), visitor.clone()]).is_err());
    p.learn(Teach::Face("me".into()), std::slice::from_ref(&me)).unwrap();
    assert!(p.learn(Teach::Face("me".into()), std::slice::from_ref(&visitor)).is_err());
    p.learn(Teach::Face("max".into()), std::slice::from_ref(&visitor)).unwrap();
    p.learn(Teach::Headset(true), std::slice::from_ref(&me)).unwrap();
    assert!(p.learn(Teach::Headset(false), std::slice::from_ref(&me)).is_err());
    p.learn(Teach::Headset(false), std::slice::from_ref(&up)).unwrap();
    p.learn(Teach::Height(false), std::slice::from_ref(&me)).unwrap();
    p.learn(Teach::Height(true), std::slice::from_ref(&up)).unwrap();
    p.save(&v).unwrap();
    let p = Profiles::load(&v);
    let mut t = Tracker::default();
    let mut scene = t.update(&[me, visitor.clone()], &p, 0, true);
    assert_eq!(scene.marks[0].label, "me");
    assert_eq!(scene.marks[1].label, "max");
    assert_eq!(scene.reading, Reading { present: Some(true), standing: Some(false), wearing: Some(true) });
    assert!(t.follow_here(&mut scene).is_err());
    let scene = t.update(std::slice::from_ref(&up), &p, 400, true);
    assert_eq!(scene.reading, Reading { present: Some(true), standing: Some(true), wearing: Some(false) });
    let scene = t.update(&[sample(vec![0.71, 0.71], 0.26, 0.3, true)], &p, 600, true);
    assert!(scene.marks[0].label.starts_with("person "));
    assert_eq!(scene.reading, Reading::default());
    let scene = t.update(&[visitor], &p, 900, true);
    assert_eq!(scene.reading, Reading::default());
    forget(&v, "me").unwrap();
    assert_eq!(profiles(&v), ["max"]);
    assert!(Profiles::load(&v).headset.iter().all(Vec::is_empty));
}

#[test]
fn room_camera_overhead_link_expires_without_continuity() {
    let p = Profiles::default();
    let mut t = Tracker::default();
    let anyway = sample(Vec::new(), 0.55, 0.32, false);
    let mut overhead = t.update(std::slice::from_ref(&anyway), &p, 0, false);
    assert_eq!(overhead.reading.present, None);
    t.follow_here(&mut overhead).unwrap();
    let same = t.update(std::slice::from_ref(&anyway), &p, 200, false);
    assert_eq!(same.marks[0].label, "me");
    assert_eq!(same.reading.wearing, None);
    let empty = t.update(&[], &p, 500, false);
    assert_eq!(empty.reading.present, Some(false));
    let visitor = t.update(&[anyway], &p, 600, false);
    assert_eq!(visitor.reading.present, None);
    assert_eq!(Scene::combine(&visitor, &empty).present, None);
    assert_eq!(Scene::combine(&empty, &empty).present, Some(false));
    assert_eq!(Scene::combine(&empty, &same).present, Some(true));
}

const SEATED: Reading = Reading { present: Some(true), standing: Some(false), wearing: Some(true) };
const EMPTY: Reading = Reading { present: Some(false), standing: None, wearing: None };

#[tokio::test]
async fn room_camera_departure_can_select_a_protocol_by_the_last_headset_reading() {
    let protocol = conditions::protocol_of("Whenever I leave the room, only if my headset is off, pause the music, turn off the desk lamp").unwrap();
    for wearing in [Some(false), Some(true), None] {
        let (ordinary, selected) = conditions::due(vec!["fallback".into()], vec![protocol.clone()], Reading { wearing, ..EMPTY }).await;
        assert_eq!(ordinary.is_empty(), wearing == Some(false));
        assert_eq!(selected.len(), usize::from(wearing == Some(false)));
    }
}

#[test]
fn room_camera_a_pan_keeps_the_front_view_but_cannot_trigger_departure() {
    let mut live = Live::new();
    for now in [0, 300, 600] {
        live.scenes[FRONT] = Scene { at: Some(now), reading: SEATED, ..Scene::default() };
        assert!(live.events(FRONT, true, now).is_empty());
    }
    live.aim(8, 0, 700);
    for now in [750, 1050, 1350] {
        live.scenes[FRONT].reading.standing = Some(true);
        live.scenes[FRONT].at = Some(now);
        assert!(live.events(ROOM, true, now).is_empty());
        assert_eq!(live.events(FRONT, true, now), if now == 1350 { vec![Event::Stand] } else { vec![] });
    }
    for now in (1400..7500).step_by(400) {
        live.scenes = std::array::from_fn(|_| Scene { at: Some(now), reading: EMPTY, ..Scene::default() });
        assert!(live.events(FRONT, true, now).is_empty());
    }
}

#[test]
fn room_camera_requires_stable_transitions_and_never_acts_on_start_or_a_glimpse() {
    let mut edges = events::Edges::default();
    let standing = Reading { standing: Some(true), ..SEATED };
    let mut step = |at, reading| edges.update(at, reading, true);
    for time in [0, 300, 600] {
        assert!(step(time, SEATED).is_empty());
    }
    assert!(step(800, standing).is_empty());
    assert!(step(1000, SEATED).is_empty());
    for (i, (reading, event)) in
        [(standing, Event::Stand), (SEATED, Event::Sit), (Reading { wearing: Some(false), ..SEATED }, Event::TakeOff), (SEATED, Event::PutOn)].into_iter().enumerate()
    {
        let t = 1200 + i as u64 * 1000;
        assert!(step(t, reading).is_empty());
        assert!(step(t + 300, reading).is_empty());
        assert_eq!(step(t + 600, reading), [event]);
        assert!(step(t + 850, reading).is_empty());
    }
}

#[test]
fn room_camera_departure_requires_clear_valid_views_and_fresh_headset_state() {
    for headset in [Some(false), Some(true), None] {
        let mut edges = events::Edges::default();
        for now in [0, 300, 600, 900] {
            assert!(edges.update(now, Reading { wearing: headset, ..SEATED }, true).is_empty());
        }
        for now in (1000..5500).step_by(500) {
            assert!(edges.update(now, EMPTY, true).is_empty());
        }
        assert_eq!(edges.update(5500, EMPTY, true), [Event::Leave(headset)]);
        assert!(edges.update(5800, EMPTY, true).is_empty());
        assert!(edges.update(6000, SEATED, true).is_empty());
        assert!(edges.update(6300, SEATED, true).is_empty());
        assert_eq!(edges.update(6600, SEATED, true), [Event::Return]);
    }
    for (observation, continuous) in [(EMPTY, false), (Reading::default(), true)] {
        let mut edges = events::Edges::default();
        for now in [0, 300, 600, 900] {
            edges.update(now, SEATED, true);
        }
        assert!(edges.update(1300, observation, continuous).is_empty());
        for now in (1500..8000).step_by(500) {
            assert!(edges.update(now, EMPTY, true).is_empty());
        }
    }
    let mut edges = events::Edges::default();
    for now in [0, 300, 600, 900] {
        edges.update(now, SEATED, true);
    }
    for now in (6000..12000).step_by(500) {
        assert!(edges.update(now, EMPTY, true).is_empty());
    }
}

#[test]
fn room_camera_follow_centres_only_the_selected_track_and_limits_an_unsuccessful_search() {
    let mut data = Live::new();
    let mark = |name: &str, x| Mark { label: name.into(), class: "person", rect: Rect::from_center_size(pos2(x, 0.5), vec2(0.14, 0.26)), id: 1, score: 0.9, hits: 3 };
    data.scenes[ROOM].marks = vec![mark("max", 0.9), mark("me", 0.5)];
    data.scenes[ROOM].at = Some(0);
    data.steer(ROOM, 0);
    assert!(data.take_move().is_none());
    data.mode = Mode::Follow("max".into());
    data.steer(ROOM, 0);
    let step = data.take_move().unwrap();
    assert!(step.pan > 0 && step.tilt == 0);
    data.cancel_moves();
    assert!(step.cancel.is_cancelled());
    data.moved(Ok(()), 20);
    data.steer(ROOM, 100);
    assert!(data.take_move().is_none());
    data.steer(ROOM, 1500);
    assert!(data.take_move().is_none(), "no steering from a stale frame");
    data.mode = Mode::Find("bottle".into(), 0);
    for i in 2..11 {
        let now = i * 1100;
        data.scenes[ROOM].at = Some(now);
        assert!(data.steer(ROOM, now).is_none());
        assert!(data.take_move().is_some());
        data.moved(Ok(()), now);
    }
    data.scenes[ROOM].at = Some(12500);
    assert!(data.steer(ROOM, 12500).unwrap().contains("couldn't find"));
    assert!(matches!(data.mode, Mode::Manual));
    assert!(data.take_move().is_none());
}

fn desk_item(class: &'static str, x: f32, size: f32) -> Mark {
    Mark { class, label: class.into(), rect: Rect::from_center_size(pos2(x, 0.5), vec2(size, size)), id: 8, score: 0.81, hits: 2 }
}

#[test]
fn room_object_best_fresh_view_changes_only_for_a_better_picture_and_never_aims_from_the_other_camera() {
    let mut live = Live::new();
    live.mode = Mode::Follow("mouse".into());
    for (i, view) in live.scenes.iter_mut().enumerate() {
        view.at = Some(0);
        view.marks.push(desk_item("mouse", 0.75, if i == FRONT { 0.21 } else { 0.06 }));
    }
    let (line, alert) = live.objects.locate(&live.scenes, "mouse", 5);
    assert!(alert && line.contains("front camera") && line.contains("right"));
    live.steer(ROOM, 6);
    assert!(live.take_move().is_none());
    live.scenes[ROOM].marks[0].rect = desk_item("mouse", 0.75, 0.23).rect;
    assert!(!live.objects.locate(&live.scenes, "mouse", 66).1);
    assert_eq!(live.objects.selected, Some(FRONT));
    live.scenes[FRONT].marks[0].rect = desk_item("mouse", 0.10, 0.20).rect;
    live.objects.locate(&live.scenes, "mouse", 150);
    assert_eq!(live.objects.selected, Some(ROOM));
    live.steer(ROOM, 150);
    assert!(live.take_move().unwrap().pan > 0);
    live.moved(Err("Fixed webcam".into()), 160);
    assert!(matches!(live.mode, Mode::Show(_)));
    assert!(live.objects.locate(&live.scenes, "mouse", 1201).0.contains("lost sight"));
    assert_eq!(live.objects.selected, None);
    live.objects.reset();
    live.scenes[ROOM].at = Some(1500);
    live.scenes[ROOM].marks.push(desk_item("mouse", 0.35, 0.12));
    let (line, alert) = live.objects.locate(&live.scenes, "mouse", 1500);
    assert!(!alert && line.contains("2 possible"));
}

#[test]
fn room_object_vault_keeps_one_confirmed_place_and_time_without_faces_pictures_or_stale_boxes() {
    let vault = Vault::in_memory();
    let mut book = objects::Objects::load(&vault);
    let mut views = [Scene::default(), Scene::default()];
    views[ROOM].at = Some(100);
    views[ROOM].marks = vec![
        desk_item("mouse", 0.71, 0.1), desk_item("keyboard", 0.45, 0.38), desk_item("person", 0.1, 0.1),
        desk_item("cup", 0.35, 0.1), desk_item("cup", 0.15, 0.1),
        Mark { hits: 1, ..desk_item("bottle", 0.81, 0.1) }, Mark { score: 0.42, ..desk_item("laptop", 0.18, 0.1) },
    ];
    book.remember(&views, ROOM, 100, 1_700_000_000);
    book.save(&vault, 100, false).unwrap();
    assert!(vault.secret(TOOL, "last_objects").is_none());
    book.save(&vault, 200, true).unwrap();
    let saved: Value = serde_json::from_str(&vault.secret(TOOL, "last_objects").unwrap()).unwrap();
    assert_eq!(saved.as_object().unwrap().len(), 2);
    assert_eq!(saved["mouse"], json!({"camera":ROOM, "where_in_view":"right of the keyboard", "time":1_700_000_000}));
    let mut reloaded = objects::Objects::load(&vault);
    assert!(reloaded.recall("mouse").contains("last saw the mouse on the room camera"));
    assert_eq!(reloaded.selected, None);
    views[ROOM].marks[0] = desk_item("mouse", 0.25, 0.10);
    reloaded.remember(&views, ROOM, 2000, 1_700_000_002);
    assert!(reloaded.locate(&views, "mouse", 2000).0.contains("right of the keyboard"));
    assert_eq!(reloaded.selected, None);
    reloaded.clear(&vault);
    assert!(objects::Objects::load(&vault).recall("mouse").contains("no confirmed"));
}

#[test]
fn room_object_motion_refines_position_until_occlusion_and_holds_a_successful_zoom() {
    use eframe::egui::Color32;
    let mut offset = 0;
    let mut scene = Scene::default();
    for i in 0..10 { assert_eq!(objects::detail_tile(&scene, "mouse", &mut offset), i % 6); }
    let mut m = desk_item("mouse", 0.25, 0.15);
    scene.marks.push(m.clone());
    for _ in 0..3 { assert_eq!(objects::detail_tile(&scene, "mouse", &mut offset), 3); }
    let blank = ColorImage::new([400, 200], Color32::BLACK);
    let frame = |x: usize| {
        let mut f = blank.clone();
        for y in 85..115 {
            for dx in 0..60 {
                f[(dx+x, y)] = Color32::from_gray(if (dx/8 + y/8)%2 == 0 { 180 } else { 248 });
            }
        }
        f
    };
    let signature = objects::Motion::from(&frame(70), &scene, "mouse").unwrap();
    assert!(signature.follow(&frame(94), &mut m));
    assert!((m.rect.center().x - 0.31).abs() < 0.015, "{:?}", m.rect);
    assert!(!signature.follow(&blank, &mut m));
    scene.marks.push(m);
    assert!(objects::Motion::from(&frame(94), &scene, "mouse").is_none());
}
