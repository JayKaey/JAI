use super::*;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

fn select(name: &str, lamp: bool) -> Selection {
    Selection { name: name.into(), lamp }
}

fn device(id: &str, state: &str, attributes: Value) -> Device {
    Device { entity_id: id.into(), state: state.into(), attributes }
}

#[test]
fn what_is_only_asked_or_left_out_is_no_lamp_of_his() {
    for said in ["what about the lights", "turn off everything except the lights", "turn off everything but the music"] {
        assert!(command(said).is_none(), "{said}");
    }
    let (tool, _) = crate::phrasings::route("Turn off everything except the PC").expect("asked");
    assert_eq!(tool, crate::missing::TOOL);
}

#[test]
fn smart_home_orders_reach_the_right_tool_in_both_languages() {
    for (words, expected) in [
        ("Open smart home", json!({"action":"setup"})),
        ("Öffne Smart Home", json!({"action":"setup"})),
        ("List my smart home devices", json!({"action":"list"})),
        ("JAI, mach das Licht an.", json!({"action":"on","target":"licht"})),
        ("Schalte bitte das Licht im Wohnzimmer aus.", json!({"action":"off","target":"wohnzimmer licht"})),
        ("Turn on the lights in the kitchen", json!({"action":"on","target":"kitchen lights"})),
        ("Is the desk lamp on?", json!({"action":"status","target":"desk lamp"})),
        ("Sind die Lichter an?", json!({"action":"status","target":"all lights"})),
        ("What's the living room temperature?", json!({"action":"status","target":"living room temperature"})),
        ("What is the status of the desk lamp?", json!({"action":"status","target":"desk lamp"})),
        ("Dim the desk lamp to forty five percent", json!({"action":"brightness","target":"desk lamp","percent":45})),
        ("Setze die Küchenlampe auf fünfzig Prozent", json!({"action":"brightness","target":"küchenlampe","percent":50})),
        ("Dim the lights", json!({"action":"brightness","target":"lights","by":-30})),
        ("Can you dim the desk lamp a bit?", json!({"action":"brightness","target":"desk lamp","by":-15})),
        ("Dim the lights by 20 percent", json!({"action":"brightness","target":"lights","by":-20})),
        ("Make the lights in the kitchen much brighter", json!({"action":"brightness","target":"kitchen lights","by":50})),
        ("Make the lamp a little bit darker", json!({"action":"brightness","target":"lamp","by":-15})),
        ("Turn the lights down", json!({"action":"brightness","target":"lights","by":-30})),
        ("Turn up the lights in the living room", json!({"action":"brightness","target":"living room lights","by":30})),
        ("Turn the brightness of the lamp down", json!({"action":"brightness","target":"lamp","by":-30})),
        ("Mach das Licht etwas heller", json!({"action":"brightness","target":"licht","by":15})),
        ("Dimme die Küchenlampe", json!({"action":"brightness","target":"küchenlampe","by":-30})),
        ("Dim down the lights", json!({"action":"brightness","target":"lights","by":-30})),
        ("Dim the living room", json!({"action":"brightness","target":"living room lights","by":-30})),
        ("Dim the desk lamp by 10", json!({"action":"brightness","target":"desk lamp","by":-10})),
        ("Desk lamp a bit brighter", json!({"action":"brightness","target":"desk lamp","by":15})),
        ("Dreh das Licht runter", json!({"action":"brightness","target":"licht","by":-30})),
        ("Dim the lamp to a minimum", json!({"action":"brightness","target":"lamp","percent":1})),
        ("Set the lights to full brightness", json!({"action":"brightness","target":"lights","percent":100})),
        ("Lights at 50 percent", json!({"action":"brightness","target":"lights","percent":50})),
        ("Lower the lights to 30 percent", json!({"action":"brightness","target":"lights","percent":30})),
        ("Turn the lamp down to 20", json!({"action":"brightness","target":"lamp","percent":20})),
        ("Bring the kitchen lights up to 80 percent", json!({"action":"brightness","target":"kitchen lights","percent":80})),
        ("Set the brightness of the desk lamp to 40 percent", json!({"action":"brightness","target":"desk lamp","percent":40})),
        ("Dreh das Licht runter auf 30 Prozent", json!({"action":"brightness","target":"licht","percent":30})),
        ("Set the bedroom fan to 40 percent", json!({"action":"speed","target":"bedroom fan","percent":40})),
        ("Dim the lights to 30 percent", json!({"action":"brightness","target":"lights","percent":30})),
        ("Make the desk lamp red", json!({"action":"color","target":"desk lamp","color":"red"})),
        ("Set the bedroom fan to 60%", json!({"action":"speed","target":"bedroom fan","percent":60})),
        ("Set the hall thermostat to 21.5 degrees", json!({"action":"temperature","target":"hall thermostat","degrees":21.5})),
        ("Close the bedroom blinds", json!({"action":"close","target":"bedroom blinds"})),
        ("Activate the movie night scene", json!({"action":"activate","target":"movie night"})),
        ("Smart home turn off Aurora", json!({"action":"off","target":"aurora"})),
        ("Turn off the lights on the terrace", json!({"action":"off","target":"terrace lights"})),
        ("Mach die Lichter auf der Terrasse aus", json!({"action":"off","target":"terrasse lichter"})),
        ("Esszimmer ausschalten", json!({"action":"off","target":"esszimmer lights"})),
        ("Turn off the kitchen", json!({"action":"off","target":"kitchen lights"})),
        ("Mach den Stecker aus", json!({"action":"off","target":"stecker"})),
        ("Is the outside light on?", json!({"action":"status","target":"outside light"})),
        ("Kannst du das Licht einschalten?", json!({"action":"on","target":"licht"})),
        ("Aktiviere die Steckdose", json!({"action":"on","target":"steckdose"})),
        ("Deactivate the kitchen light", json!({"action":"off","target":"kitchen light"})),
    ] {
        assert_eq!(crate::phrasings::route(words), Some((TOOL.into(), expected)), "{words}");
    }
    let plan = crate::compound_planner::plan("Turn on the desk lamp and pause the music", &crate::intent_engine::ReflexContext::default()).unwrap();
    assert_eq!(plan.calls.len(), 2);
    assert_eq!(plan.calls[0].tool, TOOL);
    assert_eq!(plan.calls[0].args, json!({"action":"on","target":"desk lamp"}));
    assert_ne!(plan.calls[1].tool, TOOL);
}

#[test]
fn smart_home_never_guesses_a_change_or_claims_pc_controls() {
    for words in [
        "turn on the night light",
        "turn off the edge light",
        "randlicht an",
        "set monitor brightness to 60%",
        "turn off the pc fan",
        "wie ist draußen die temperatur",
        "disable shuffle",
        "deactivate the night light",
        "open firefox",
        "set volume to 22",
        "leave the lamp on",
        "i turned the light off",
        "don't turn the lamp off",
        "schalte die lampe nicht aus",
        "the lamp is on",
        "turn off the lamp and the plug",
        "turn the lamp off if i leave",
        "what is the temperature",
        "what is the speed of light",
        "what color is the light",
        "what is a fan",
        "what is light",
        "play back in black",
        // What gets darker, lower or louder and is no lamp of his.
        "dim the screen",
        "make the monitor darker",
        "make the night light darker",
        "turn the volume down",
        "turn down the heating",
        "lower the blinds",
        "make it brighter",
        "volume at 50 percent",
        "the lights are too bright",
        "the light gets darker",
        "is the light brighter",
        "raise the blinds",
        "turn the lights down at 8",
        "remind me to dim the lights to 50 percent",
        "turn the brightness down to 20 percent",
    ] {
        assert_eq!(command(&crate::intents::normalize_phrase(words)), None, "{words}");
    }
    let status = command("ist die wohnzimmerlampe an").unwrap();
    let off = command("turn off all the lights").unwrap();
    assert_eq!(status["action"], "status");
    assert!(crate::tools::only_looks(TOOL, &status));
    assert!(crate::ask_first::question("is it bright here", TOOL, &status).is_none());
    assert!(crate::ask_first::question("make it cozy", TOOL, &off).unwrap().contains("off"));
    assert!(crate::intents::beyond_the_question("Should I turn off the lights?", TOOL, &off));
    assert!(crate::kit::acts_for_whoever_speaks(TOOL));
    assert!(!crate::tools::stays_inside(TOOL, &off));
}

#[test]
fn smart_home_enrolment_binds_credentials_and_preserves_other_links() {
    let vault = Vault::in_memory();
    let mut hub = Home::connection(&[], Kind::Assistant, "https://hub.local:8123/api/", "example").unwrap();
    hub.devices.insert("light.desk".into(), select("Desk light", false));
    hub.save(&vault, false).unwrap();
    let saved = Home::load(&vault);
    assert!(Home::connection(&saved, Kind::Assistant, "http://hub.local:8123", "").is_err());
    assert!(Home::connection(&saved, Kind::Assistant, "https://other.local:8123", "").is_err());
    assert!(Home::connection(&saved, Kind::Assistant, &hub.url, "").unwrap().has_token());
    assert!(!Home::connection(&saved, Kind::Wled, &hub.url, "example").unwrap().has_token());
    let mut relay = Home::connection(&saved, Kind::Shelly, "relay.local", "").unwrap();
    relay.devices.insert("switch.shelly_0".into(), select("desk-light", true));
    assert!(relay.save(&vault, false).is_err());
    relay.devices.insert("switch.shelly_0".into(), select("All the lights", true));
    assert!(relay.save(&vault, false).is_err());
    relay.devices.insert("switch.shelly_0".into(), select("Kitchen", true));
    relay.save(&vault, false).unwrap();
    assert_eq!(Home::load(&vault).len(), 2);
    hub.save(&vault, true).unwrap();
    assert_eq!(Home::load(&vault)[0].url, "http://relay.local");
    relay.save(&vault, true).unwrap();
    assert!(!vault.has_secret(TOOL, TOKEN));
    for bad in ["", "ftp://hub.local", "http://a:b@hub.local", "http://hub.local/api/states", "https://hub.local/?key=x", "http://hub.local/#test"] {
        assert!(origin(bad).is_err(), "{bad}");
    }
    for bad in ["203.0.113.1", "0.0.0.0", "169.254.169.254", "::ffff:203.0.113.1", "2001:db8::1", "::"] {
        assert!(!local(bad.parse().unwrap()), "{bad}");
    }
    for good in ["192.168.10.1", "10.0.0.1", "172.16.0.5", "fd00::1"] {
        assert!(local(good.parse().unwrap()), "{good}");
    }
}

#[test]
fn smart_home_validates_device_class_capabilities_and_limits() {
    for id in ["lock.front", "alarm_control_panel.house", "script.run", "cover.garage", "light.", "light.foo/../switch.x"] {
        assert!(!device(id, "on", json!({"device_class":"garage"})).supported());
    }
    let sensor = device("binary_sensor.window", "on", json!({"device_class":"window"}));
    assert!(sensor.supported());
    assert_eq!(sensor.reading(), "open");
    assert!(sensor.service(&json!({"action":"close"})).is_err());
    assert_eq!(device("sensor.room", "21", json!({"unit_of_measurement":"°C"})).reading(), "21 °C");
    let thermostat = device("climate.room", "heat", json!({"min_temp":7,"max_temp":30}));
    assert!(thermostat.service(&json!({"action":"temperature","degrees":31})).is_err());
    assert_eq!(thermostat.service(&json!({"action":"temperature","degrees":21.5})).unwrap(), ("set_temperature", json!({"temperature":21.5})));
    let cover = device("cover.room", "closed", json!({"device_class":"blind"}));
    assert!(cover.supported());
    assert_eq!(cover.service(&json!({"action":"stop"})).unwrap().0, "stop_cover");
    assert_eq!(device("fan.desk", "off", Value::Null).service(&json!({"action":"speed","percent":50})).unwrap(), ("set_percentage", json!({"percentage":50})));
    assert_eq!(device("scene.movie", "unknown", Value::Null).service(&json!({"action":"activate"})).unwrap().0, "turn_on");
    let light = device("light.desk", "off", json!({"supported_color_modes":["onoff"]}));
    for bad in [json!({"action":"brightness","percent":12}), json!({"action":"color","color":"red"}), json!({"action":"brightness","percent":101})] {
        assert!(light.service(&bad).is_err());
    }
    assert_eq!(light.service(&json!({"action":"brightness","percent":0})).unwrap().0, "turn_off");
    assert!(device("switch.fan", "unavailable", Value::Null).service(&json!({"action":"on"})).is_err());
    // From how bright a lamp is now.
    let to = |state: &str, attributes: Value, by: i64| device("light.desk", state, attributes).service(&json!({"action":"brightness","by":by}));
    assert_eq!(to("on", json!({"brightness":128}), -30).unwrap(), ("turn_on", json!({"brightness_pct":20})));
    assert_eq!(to("on", json!({"brightness":26}), -30).unwrap(), ("turn_on", json!({"brightness_pct":5})), "never quite out");
    assert_eq!(to("on", json!({"brightness":230}), 30).unwrap(), ("turn_on", json!({"brightness_pct":100})));
    assert_eq!(to("off", json!({"brightness":230}), 30).unwrap(), ("turn_on", json!({"brightness_pct":30})));
    assert_eq!(to("off", json!({"brightness":230}), -30).unwrap(), ("turn_off", json!({})));
    assert!(to("on", json!({"supported_color_modes":["onoff"]}), -30).unwrap_err().contains("cannot dim"));
}

/// A scripted peer on loopback. Keep every request, including the ones a
/// rejected group order or a redirect must never send.
async fn peer(replies: Vec<(u16, Value)>) -> (String, tokio::task::JoinHandle<Vec<(String, String, Value)>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        let mut requests = Vec::new();
        for (code, reply) in replies {
            let (socket, _) = tokio::time::timeout(Duration::from_secs(8), listener.accept()).await.unwrap().unwrap();
            let mut socket = BufReader::new(socket);
            let mut request = String::new();
            socket.read_line(&mut request).await.unwrap();
            let (mut length, mut auth) = (0, String::new());
            loop {
                let mut line = String::new();
                socket.read_line(&mut line).await.unwrap();
                if line.trim().is_empty() {
                    break;
                }
                if let Some((head, body)) = line.split_once(':') {
                    match head.to_ascii_lowercase().as_str() {
                        "content-length" => length = body.trim().parse().unwrap(),
                        "authorization" => auth = body.trim().to_owned(),
                        _ => {}
                    }
                }
            }
            let mut body = vec![0; length];
            socket.read_exact(&mut body).await.unwrap();
            requests.push((request.split(" HTTP").next().unwrap().to_string(), auth, serde_json::from_slice(&body).unwrap_or(Value::Null)));
            let headers = match code {
                401 => "WWW-Authenticate: Digest qop=\"auth\", realm=\"shelly1minig3-020000000001\", nonce=\"test\", algorithm=SHA-256\r\n",
                302 => "Location: /api/states\r\n",
                _ => "",
            };
            let body = reply.to_string();
            let out = format!("HTTP/1.1 {code} Reply\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            socket.get_mut().write_all(out.as_bytes()).await.unwrap();
        }
        requests
    });
    (url, server)
}

#[tokio::test]
async fn smart_home_shelly_mini_switches_one_relay_checks_actual_state_and_rejects_an_ip_change() {
    let status = |on| (200, json!({"sys":{"mac":"020000000001"},"switch:0":{"id":0,"output":on},"input:0":{"id":0,"state":true}}));
    let changed = (200, json!({"sys":{"mac":"020000000002"},"switch:0":{"id":0,"output":true}}));
    let (url, server) =
        peer(vec![status(false), status(false), (200, json!({"was_on":false})), status(true), status(true), (200, json!({"was_on":true})), status(false), changed]).await;
    let mut home = Home::connection(&[], Kind::Shelly, &url, "").unwrap();
    let devices = home.discover().await.unwrap();
    assert_eq!(devices.len(), 1);
    home.devices.insert(devices[0].entity_id.clone(), select("Wohnzimmer", true));
    let homes = &[home];
    assert_eq!(execute(homes, &command("mach das licht an").unwrap()).await.unwrap(), "Wohnzimmer is on.");
    assert_eq!(execute(homes, &command("schalte das wohnzimmerlicht aus").unwrap()).await.unwrap(), "Wohnzimmer is off.");
    assert!(execute(homes, &command("turn on all lights").unwrap()).await.unwrap_err().contains("different device"));
    let requests = server.await.unwrap();
    assert!(requests.iter().all(|(_, auth, _)| auth.is_empty()));
    assert_eq!(requests[0].0, "GET /rpc/Shelly.GetStatus");
    assert_eq!(requests[2], ("POST /rpc/Switch.Set".into(), String::new(), json!({"id":0,"on":true})));
    assert_eq!(requests[5].2, json!({"id":0,"on":false}));
}

#[tokio::test]
async fn smart_home_shelly_uses_digest_and_the_selected_dimmer_channel() {
    let status = (200, json!({"sys":{"mac":"020000000001"},"light:2":{"id":2,"output":true,"brightness":20}}));
    let challenge = (401, Value::Null);
    let (url, server) = peer(vec![challenge.clone(), status.clone(), challenge, (200, json!({})), status]).await;
    let mut home = Home::connection(&[], Kind::Shelly, &url, "example only").unwrap();
    home.mac = "020000000001".into();
    home.devices.insert("light.shelly_2".into(), select("Desk", false));
    assert_eq!(execute(&[home], &command("dim the desk lamp to 20%").unwrap()).await.unwrap(), "Desk is on at 20%.");
    let requests = server.await.unwrap();
    for i in [1, 3] {
        assert!(requests[i].1.starts_with("Digest ") && !requests[i].1.contains("example only"));
    }
    assert_eq!(requests[3].0, "POST /rpc/Light.Set");
    assert_eq!(requests[3].2, json!({"id":2,"on":true,"brightness":20}));
}

#[tokio::test]
async fn smart_home_wled_sets_the_main_segment_and_scales_brightness() {
    let state = json!({"on":true,"bri":128,"mainseg":2});
    let status = (200, json!({"info":{"name":"Desk","mac":"020000000003"},"state":state}));
    let (url, server) = peer(vec![status.clone(), status.clone(), (200, state.clone()), status, (200, state)]).await;
    let mut home = Home::connection(&[], Kind::Wled, &url, "").unwrap();
    let strip = home.discover().await.unwrap().pop().unwrap();
    home.devices.insert(strip.entity_id.clone(), select(strip.name(), false));
    let homes = &[home];
    execute(homes, &command("make the desk lamp blue").unwrap()).await.unwrap();
    assert_eq!(execute(homes, &command("dim desk light to half").unwrap()).await.unwrap(), "Desk is on at 50%.");
    let requests = server.await.unwrap();
    assert_eq!(requests[0].0, "GET /json/si");
    assert_eq!(requests[2].0, "POST /json/state");
    assert_eq!(requests[2].2, json!({"on":true,"v":true,"seg":[{"id":2,"col":[crate::interface::parse_color("blue").unwrap()],"fx":0}]}));
    assert_eq!(requests[4].2, json!({"on":true,"v":true,"bri":128}));
}

#[tokio::test]
async fn smart_home_hub_only_sends_selected_ids_and_preflights_the_whole_group() {
    let first = json!({"entity_id":"light.one","state":"off","attributes":{"friendly_name":"Desk"}});
    let second = json!({"entity_id":"light.two","state":"on"});
    let list = (200, json!([first,second,{"entity_id":"light.unselected","state":"on"},{"entity_id":"lock.front","state":"locked"}]));
    let missing = (200, json!([first,{"entity_id":"light.two","state":"unavailable"}]));
    let (url, server) = peer(vec![list.clone(), (200, first.clone()), (200, json!([second])), (200, first), missing, list, (200, json!([]))]).await;
    let mut hub = Home::connection(&[], Kind::Assistant, &url, "sample").unwrap();
    assert_eq!(hub.discover().await.unwrap().len(), 3);
    hub.devices.insert("light.one".into(), select("Desk", false));
    hub.devices.insert("light.two".into(), select("Kitchen", false));
    let homes = &[hub];
    assert!(execute(homes, &command("turn on the light").unwrap()).await.unwrap_err().contains("Several"));
    assert!(execute(homes, &command("turn on the unselected light").unwrap()).await.is_err());
    // The hub changed a different lamp. Read this one again and report what it actually says.
    assert_eq!(execute(homes, &command("turn on the desk lamp").unwrap()).await.unwrap(), "Desk is off.");
    let group = command("turn off all the lights").unwrap();
    assert!(execute(homes, &group).await.unwrap_err().contains("unavailable"));
    assert!(execute(homes, &group).await.unwrap().contains("2 selected"));
    let requests = server.await.unwrap();
    assert!(requests.iter().all(|(_, token, _)| token == "Bearer sample"));
    assert_eq!(requests[1].0, "GET /api/states/light.one");
    assert_eq!(requests[2].0, "POST /api/services/light/turn_on");
    assert_eq!(requests[2].2, json!({"entity_id":"light.one"}));
    assert_eq!(requests[5].0, "GET /api/states");
    assert_eq!(requests[6].0, "POST /api/services/light/turn_off");
    assert_eq!(requests[6].2, json!({"entity_id":["light.one","light.two"]}));
}

#[tokio::test]
async fn smart_home_dims_each_lamp_of_a_group_from_where_it_stands() {
    let lamp = |id: &str, state: &str, brightness: i32| json!({"entity_id":id,"state":state,"attributes":{"brightness":brightness}});
    let states = (200, json!([lamp("light.one", "on", 255), lamp("light.two", "on", 128), lamp("light.three", "on", 255)]));
    let (url, server) = peer(vec![states, (200, json!([])), (200, json!([]))]).await;
    let mut hub = Home::connection(&[], Kind::Assistant, &url, "sample").unwrap();
    for (id, name) in [("light.one", "Desk"), ("light.two", "Kitchen"), ("light.three", "Shelf")] {
        hub.devices.insert(id.into(), select(name, false));
    }
    assert!(execute(&[hub], &command("dim all the lights").unwrap()).await.unwrap().contains("3 selected"));
    let mut sent: Vec<String> = server.await.unwrap()[1..].iter().map(|(_, _, body)| body.to_string()).collect();
    sent.sort();
    assert_eq!(sent, [json!({"brightness_pct":20,"entity_id":"light.two"}).to_string(), json!({"brightness_pct":70,"entity_id":["light.one","light.three"]}).to_string()]);
}

#[tokio::test]
async fn smart_home_keeps_dry_runs_off_the_network_and_rejects_redirects() {
    let vault = Vault::in_memory();
    let (url, server) = peer(vec![(302, json!({})), (401, json!({"message":"never repeat this"}))]).await;
    let mut home = Home::connection(&[], Kind::Assistant, &url, "sample").unwrap();
    home.devices.insert("light.desk".into(), select("Desk", false));
    home.save(&vault, false).unwrap();
    for words in ["turn off the desk light", "is the desk lamp on"] {
        assert_eq!(run(&vault, &command(words).unwrap()).await.unwrap(), crate::tools::NOT_CARRIED_OUT);
    }
    assert!(nearby().await.is_err());
    assert!(home.discover().await.err().unwrap().contains("302"));
    let err = home.discover().await.err().unwrap();
    assert!(err.contains("denied") && !err.contains("sample") && !err.contains("never repeat"));
    assert_eq!(server.await.unwrap().len(), 2);
    let blocked = Home::connection(&[], Kind::Shelly, "203.0.113.1", "").unwrap();
    assert!(blocked.client().await.err().unwrap().contains("private"));
}

#[test]
fn what_is_said_around_a_device_is_no_part_of_its_name() {
    for (said, action, target) in [
        ("hallo ich möchte das licht ausschalten", "off", "licht"),
        ("ich möchte meinen stecker ausschalten", "off", "stecker"),
        ("give me das licht im flur einschalten", "on", "flur licht"),
        ("turn off please the kitchen lights", "off", "kitchen lights"),
    ] {
        assert_eq!(command(said), Some(json!({ "action": action, "target": target })), "{said}");
    }
    assert_eq!(command("um neun uhr das licht im schlafzimmer ausschalten"), None);
}
