//! PipeWire's streams and the links between them, read with `pw-dump` and changed with `pw-link`:
//! what one program plays can be handed to another that records, port by port, while the routing
//! Sir made himself stays as it is. His voice reaches a Discord call that way: added to what Discord
//! records, beside Sir's microphone.

use crate::crash_guard::lock;
use serde_json::Value;
use std::process::Command;
use std::sync::Mutex;

/// Everything PipeWire knows right now (None without its tools).
pub(crate) fn graph() -> Option<Vec<Value>> {
    let raw = Command::new("pw-dump").output().ok()?;
    serde_json::from_slice(&raw.stdout).ok()
}

/// The port of `node` ("in" or "out") for a channel.
pub(crate) fn port(graph: &[Value], node: u64, direction: &str, channel: &str) -> Option<u64> {
    let of = |item: &&Value| {
        let p = &item["info"]["props"];
        item["type"] == "PipeWire:Interface:Port" && p["node.id"] == node && p["port.direction"] == direction && p["audio.channel"] == channel
    };
    graph.iter().find(of)?["id"].as_u64()
}

/// Links two ports, or takes the link away.
pub(crate) fn link(from: u64, to: u64, on: bool) -> bool {
    let mut linking = Command::new("pw-link");
    if !on {
        linking.arg("-d");
    }
    linking.args([from.to_string(), to.to_string()]).output().is_ok_and(|done| done.status.success())
}

/// The ports to link for a Discord to record what the program `me` plays: each of its streams, a
/// channel to a channel. (Discord's own capture of a shared game is no microphone.)
fn into_discord(graph: &[Value], me: u32) -> Vec<(u64, u64)> {
    const DISCORDS: &[&str] = &["discord", "vesktop", "legcord", "webcord", "armcord", "equibop"];
    let records = |n: &Value| {
        let discord = |name: &Value| name.as_str().is_some_and(|name| DISCORDS.iter().any(|d| name.to_lowercase().contains(d)));
        n["info"]["props"]["node.name"] != "discord_capture" && ["application.process.binary", "application.name"].iter().any(|key| has(graph, n, key, &discord))
    };
    ways(graph, &|from| is_of(graph, from, &|pid| pid == me), &records)
}

/// Whether what `node` or the program that opened it says of itself at `key` fits.
fn has(graph: &[Value], node: &Value, key: &str, fits: &dyn Fn(&Value) -> bool) -> bool {
    let p = &node["info"]["props"];
    let client = graph.iter().find(|c| c["type"] == "PipeWire:Interface:Client" && c["id"] == p["client.id"]);
    fits(&p[key]) || client.is_some_and(|c| fits(&c["info"]["props"][key]))
}

/// Whether `node` is a stream of a process that fits. (One that plays by PulseAudio names itself; the server's own number
/// stands beside it then.)
fn is_of(graph: &[Value], node: &Value, fits: &dyn Fn(u32) -> bool) -> bool {
    ["pipewire.sec.pid", "application.process.id"].iter().any(|key| has(graph, node, key, &|pid| pid.as_u64().is_some_and(|pid| fits(pid as u32))))
}

/// The ports to link from each stream that plays and is meant to each that records and is meant, a channel to a channel.
fn ways(graph: &[Value], from: &dyn Fn(&Value) -> bool, to: &dyn Fn(&Value) -> bool) -> Vec<(u64, u64)> {
    let streams = |class: &'static str| graph.iter().filter(move |n| n["type"] == "PipeWire:Interface:Node" && n["info"]["props"]["media.class"] == class);
    let channel = |node: &Value, direction: &str, name: &str| {
        let id = node["id"].as_u64()?;
        port(graph, id, direction, name).or_else(|| port(graph, id, direction, "MONO"))
    };
    let mut ways = Vec::new();
    for from in streams("Stream/Output/Audio").filter(|n| from(n)) {
        for to in streams("Stream/Input/Audio").filter(|n| to(n)) {
            ways.extend(["FL", "FR"].iter().filter_map(|side| Some((channel(from, "out", side)?, channel(to, "in", side)?))));
        }
    }
    ways.dedup();
    ways
}

/// Whether two ports are linked.
fn linked(graph: &[Value], way: &(u64, u64)) -> bool {
    graph.iter().any(|l| l["type"] == "PipeWire:Interface:Link" && l["info"]["output-port-id"] == way.0 && l["info"]["input-port-id"] == way.1)
}

/// Whether the process `pid` is `root` or was started by it (a browser plays from a process of its own).
#[cfg(target_os = "linux")]
fn under(mut pid: u32, root: u32) -> bool {
    for _ in 0..12 {
        if pid == root {
            return true;
        }
        let Some(parent) = std::fs::read_to_string(format!("/proc/{pid}/status")).ok().and_then(|s| s.lines().find_map(|l| l.strip_prefix("PPid:")?.trim().parse().ok())) else { return false };
        pid = parent;
    }
    false
}

/// What the TV hears of the PC: the programs themselves, before any mixer or volume of the sound server's (Sir may have
/// turned his music down for the headset), and without what J.A.I. says: that sounds there already.
#[cfg(target_os = "linux")]
pub(crate) struct Ear {
    recorder: std::process::Child,
    playing: Vec<u8>,
    /// The program that is meant.
    of: Option<u32>,
    looks: u8,
}

#[cfg(target_os = "linux")]
impl Ear {
    /// The recorder, and the sound that comes out of it (two channels of 16 bits at 48 kHz): silence while nothing plays.
    pub fn open() -> Option<(Self, std::process::ChildStdout)> {
        let props = "{ node.name = jai-tv node.autoconnect = false node.always-process = true node.dont-reconnect = true node.dont-fallback = true }";
        let mut recorder = Command::new("pw-record")
            .args(["--raw", "--rate=48000", "--channels=2", "--format=s16", "--latency=20ms", "--target=0", "--properties", props, "-"])
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .ok()?;
        let sound = recorder.stdout.take()?;
        Some((Self { recorder, playing: Vec::new(), of: None, looks: 3 }, sound))
    }

    /// Takes in what has begun to play since, once a second or so. `of`: the program that is meant; where it plays
    /// nothing, all of them.
    pub fn follow(&mut self, of: impl Fn() -> Option<u32>) {
        let playing = Command::new("pactl").args(["list", "short", "sink-inputs"]).output().map(|done| done.stdout).unwrap_or_default();
        // (Which program is meant changes without a new stream too: one is paused, another goes on.)
        let of = of();
        if playing != self.playing || of != self.of {
            // (A stream that has just come has no ports yet: it is looked at again.)
            (self.playing, self.of, self.looks) = (playing, of, 3);
        }
        if self.looks == 0 {
            return;
        }
        self.looks -= 1;
        let (me, ear) = (std::process::id(), self.recorder.id());
        // (Its own ports come some hundredths of a second after the recorder began.)
        let ports = |graph: &[Value]| -> Vec<u64> { graph.iter().filter(|p| p["type"] == "PipeWire:Interface:Port").filter(|p| graph.iter().any(|n| n["id"] == p["info"]["props"]["node.id"] && is_of(graph, n, &|pid| pid == ear))).filter_map(|p| p["id"].as_u64()).collect() };
        let seen = (0..10).find_map(|_| {
            let graph = graph()?;
            let into = ports(&graph);
            if into.is_empty() {
                std::thread::sleep(std::time::Duration::from_millis(30));
            }
            (!into.is_empty()).then_some((graph, into))
        });
        let Some((graph, into)) = seen else { return };
        let wanted = programs(&graph, me, ear, of.map(|root| move |pid| under(pid, root)));
        for l in graph.iter().filter(|l| l["type"] == "PipeWire:Interface:Link") {
            if let (Some(from), Some(to)) = (l["info"]["output-port-id"].as_u64(), l["info"]["input-port-id"].as_u64()) {
                if into.contains(&to) && !wanted.contains(&(from, to)) {
                    link(from, to, false);
                }
            }
        }
        for way in wanted.iter().filter(|way| !linked(&graph, way)) {
            link(way.0, way.1, true);
        }
    }
}

#[cfg(target_os = "linux")]
impl Drop for Ear {
    fn drop(&mut self) {
        let _ = self.recorder.kill();
        let _ = self.recorder.wait();
    }
}

/// The ports to link for the process `ear` to record what programs play: those that are `meant`, else all but J.A.I.'s
/// own (`me`) and what a mixer hands on.
#[cfg(any(target_os = "linux", test))]
fn programs(graph: &[Value], me: u32, ear: u32, meant: Option<impl Fn(u32) -> bool>) -> Vec<(u64, u64)> {
    let program = |n: &Value| n["info"]["props"]["node.virtual"] != true && n["info"]["props"]["node.link-group"].is_null() && !is_of(graph, n, &|pid| pid == me);
    let to = |n: &Value| is_of(graph, n, &|pid| pid == ear);
    let its = meant.map(|meant| ways(graph, &|n| program(n) && is_of(graph, n, &meant), &to)).unwrap_or_default();
    if its.is_empty() { ways(graph, &program, &to) } else { its }
}

/// A real output: its node, the name Sir knows it by (a screen's own), and whether it is a headset.
struct Real<'a> {
    node: u64,
    name: &'a str,
    description: &'a str,
    headset: bool,
}

/// The real outputs there are: no mixer's channels, and no socket with nothing in it ("HDMI 3" is all that is known of one).
fn real(graph: &[Value]) -> Vec<Real<'_>> {
    let outputs = graph.iter().filter(|n| n["type"] == "PipeWire:Interface:Node" && n["info"]["props"]["media.class"] == "Audio/Sink");
    outputs
        .filter_map(|n| {
            let p = &n["info"]["props"];
            let of = |key: &str| p[key].as_str().filter(|said| !said.is_empty());
            of("device.api").filter(|api| ["alsa", "bluez5"].contains(api))?;
            let (description, name) = (of("node.description").unwrap_or(""), of("node.nick").or(of("node.description")).or(of("node.name"))?);
            let empty = name.strip_prefix("HDMI").is_some_and(|number| number.trim().chars().all(|c| c.is_ascii_digit()));
            let worn = ["headset", "headphone", "kopfhörer"];
            let headset = of("device.form-factor").is_some_and(|form| worn.contains(&form)) || worn.iter().any(|word| description.to_lowercase().contains(word));
            (!empty).then_some(Real { node: n["id"].as_u64()?, name, description, headset })
        })
        .collect()
}

/// The output everything goes to that has chosen none.
fn default_output(graph: &[Value]) -> Option<&str> {
    let all = graph.iter().filter(|m| m["type"] == "PipeWire:Interface:Metadata" && m["props"]["metadata.name"] == "default");
    all.flat_map(|m| m["metadata"].as_array().into_iter().flatten()).find(|entry| entry["key"] == "default.audio.sink")?["value"]["name"].as_str()
}

/// What he can be heard from besides a headset.
pub(crate) fn speakers() -> Vec<String> {
    let graph = graph().unwrap_or_default();
    real(&graph).into_iter().filter(|output| !output.headset).map(|output| output.name.to_string()).collect()
}

/// The ports to link for what the program `me` plays to be heard from `wanted` as well (`headset::ALL`, or one that is not there: from every
/// speaker), and the names of those. Nothing where his own way (`chosen`, else the default output) leads to a speaker by itself: he would be
/// there twice. shortcut: a copy of his voice that Sir sends to a channel of his own for Discord is linked too; tell them apart once he does.
fn aside<'a>(graph: &'a [Value], me: u32, wanted: &str, chosen: Option<&str>) -> Option<(Vec<(u64, u64)>, Vec<&'a str>)> {
    let outputs = real(graph);
    let by_default = default_output(graph).and_then(|name| graph.iter().find(|n| n["info"]["props"]["node.name"] == name)?["id"].as_u64());
    let own = chosen.and_then(|name| outputs.iter().find(|o| o.description == name)).or_else(|| outputs.iter().find(|o| Some(o.node) == by_default));
    if own.is_some_and(|own| !own.headset) {
        return None;
    }
    let there = outputs.iter().any(|o| !o.headset && o.name == wanted);
    let speakers: Vec<&Real<'_>> = outputs.iter().filter(|o| !o.headset && (!there || o.name == wanted)).collect();
    // (A card's "pro audio" calls its channels AUX0 and AUX1: they are told apart by their place.)
    let ports = |node: u64, direction: &str| {
        let mut all: Vec<(u64, u64)> = graph
            .iter()
            .filter(|p| p["type"] == "PipeWire:Interface:Port" && p["info"]["props"]["node.id"] == node && p["info"]["props"]["port.direction"] == direction)
            .filter_map(|p| Some((p["info"]["props"]["port.id"].as_u64()?, p["id"].as_u64()?)))
            .collect();
        all.sort_unstable();
        all.into_iter().take(2).map(|(_, id)| id).collect::<Vec<_>>()
    };
    let his = graph.iter().filter(|n| n["type"] == "PipeWire:Interface:Node" && n["info"]["props"]["media.class"] == "Stream/Output/Audio" && is_of(graph, n, &|pid| pid == me));
    let mut ways = Vec::new();
    for stream in his.filter_map(|n| n["id"].as_u64()) {
        for speaker in &speakers {
            ways.extend(ports(stream, "out").into_iter().zip(ports(speaker.node, "in")));
        }
    }
    (!ways.is_empty()).then(|| (ways, speakers.iter().map(|s| s.name).collect()))
}

/// Links what is not linked yet and remembers it in `mine`; whether anything is linked then.
fn hold(graph: &[Value], mine: &mut Vec<(u64, u64)>, ways: Vec<(u64, u64)>) -> bool {
    mine.retain(|way| linked(graph, way));
    for way in ways {
        if !linked(graph, &way) && link(way.0, way.1, true) {
            mine.push(way);
        }
    }
    !mine.is_empty()
}

/// The links of his own to the speakers, while Sir's headset is off.
static ASIDE: Mutex<Vec<(u64, u64)>> = Mutex::new(Vec::new());

/// Lets him be heard from `wanted` beside his own way, until `beside_no_more`, and says from where he is. Asked again it links what is new.
pub(crate) fn beside(wanted: &str, chosen: Option<&str>) -> Option<Vec<String>> {
    // (PipeWire said nothing just now: what is linked stays.)
    let Some(graph) = graph() else { return (!lock(&ASIDE).is_empty()).then(Vec::new) };
    let (ways, names) = aside(&graph, std::process::id(), wanted, chosen)?;
    let mut mine = lock(&ASIDE);
    mine.retain(|way| linked(&graph, way));
    // (Another speaker was chosen meanwhile.)
    let (stay, go): (Vec<_>, Vec<_>) = mine.drain(..).partition(|way| ways.contains(way));
    go.into_iter().for_each(|(from, to)| {
        link(from, to, false);
    });
    *mine = stay;
    hold(&graph, &mut mine, ways).then(|| names.into_iter().map(String::from).collect())
}

/// He is heard on his own way alone.
pub(crate) fn beside_no_more() {
    for (from, to) in lock(&ASIDE).drain(..) {
        link(from, to, false);
    }
}

/// The links of his own into Discord, while the call hears him.
static WAY: Mutex<Vec<(u64, u64)>> = Mutex::new(Vec::new());

/// Lets the call hear what he plays, until `leave_discord`. Asked again it links what is new:
/// Discord opens another stream when Sir changes his microphone.
pub(crate) fn enter_discord() -> Result<(), String> {
    let graph = graph().ok_or("I need PipeWire's own tools (pw-dump and pw-link) to speak in your call, Sir.")?;
    let ways = into_discord(&graph, std::process::id());
    if hold(&graph, &mut lock(&WAY), ways) { Ok(()) } else { Err("Discord isn't recording you right now, Sir. Are you in a voice channel?".into()) }
}

/// The call no longer hears him.
pub(crate) fn leave_discord() {
    for (from, to) in lock(&WAY).drain(..) {
        link(from, to, false);
    }
}

/// Whether the call hears him right now.
pub(crate) fn in_discord() -> bool {
    !lock(&WAY).is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Sir's PC as it was on 2027-01-01: three screens on one card, a fourth socket with nothing in it, a wireless headset as the default
    /// output, and a mixer's channel, where his own stream stands.
    #[test]
    fn while_the_headset_is_off_he_is_heard_from_the_screens() {
        let output = |id: u64, name: &str, nick: &str, api: Option<&str>, form: Option<&str>| json!({"id": id, "type": "PipeWire:Interface:Node", "info": {"props": {"media.class": "Audio/Sink", "node.name": name, "node.nick": nick, "node.description": format!("{nick} Output"), "device.api": api, "device.form-factor": form}}});
        let port = |id: u64, node: u64, at: u64, direction: &str, channel: &str| json!({"id": id, "type": "PipeWire:Interface:Port", "info": {"props": {"node.id": node, "port.id": at, "port.direction": direction, "audio.channel": channel}}});
        let default = |name: &str| json!({"id": 1, "type": "PipeWire:Interface:Metadata", "props": {"metadata.name": "default"}, "metadata": [{"subject": 0, "key": "default.audio.sink", "value": {"name": name}}]});
        let mut graph = vec![
            default("headset"),
            json!({"id": 2, "type": "PipeWire:Interface:Client", "info": {"props": {"pipewire.sec.pid": 41}}}),
            json!({"id": 10, "type": "PipeWire:Interface:Node", "info": {"props": {"media.class": "Stream/Output/Audio", "node.name": "alsa_playback.jai", "client.id": 2}}}),
            output(20, "headset", "Muster Headset", Some("alsa"), Some("headset")),
            output(30, "screen.1", "Muster 27", Some("alsa"), None),
            output(40, "screen.2", "Muster 24", Some("alsa"), None),
            output(50, "screen.3", "HDMI 3", Some("alsa"), None),
            output(60, "mixer", "Mixer System", None, None),
            port(11, 10, 0, "out", "FL"),
            port(12, 10, 1, "out", "FR"),
            // (Listed the other way round: their place counts.)
            port(32, 30, 1, "in", "AUX1"),
            port(31, 30, 0, "in", "AUX0"),
            port(41, 40, 0, "in", "FL"),
            port(42, 40, 1, "in", "FR"),
            port(43, 40, 2, "in", "FC"),
        ];
        let all = crate::headset::ALL;
        assert_eq!(aside(&graph, 41, all, None), Some((vec![(11, 31), (12, 32), (11, 41), (12, 42)], vec!["Muster 27", "Muster 24"])));
        assert_eq!(aside(&graph, 41, "Muster 24", None), Some((vec![(11, 41), (12, 42)], vec!["Muster 24"])));
        assert_eq!(aside(&graph, 41, "Muster 99", None), aside(&graph, 41, all, None), "a screen that is no longer there: from the others");
        assert_eq!(aside(&graph, 99, all, None), None, "he plays nothing yet");
        assert_eq!(aside(&graph, 41, all, Some("Mixer System Output")).map(|found| found.0.len()), Some(4), "through a mixer into the headset");
        assert_eq!(aside(&graph, 41, all, Some("Muster 27 Output")), None, "Sir chose a screen's speakers for him: he is there already");
        graph[0] = default("screen.2");
        assert_eq!(aside(&graph, 41, all, None), None, "everything goes to a screen already");
    }

    #[test]
    fn his_voice_goes_into_what_discord_records_and_nowhere_else() {
        let node = |id: u64, class: &str, name: &str, client: u64| json!({"id": id, "type": "PipeWire:Interface:Node", "info": {"props": {"media.class": class, "node.name": name, "client.id": client}}});
        let client = |id: u64, pid: u32, binary: &str| json!({"id": id, "type": "PipeWire:Interface:Client", "info": {"props": {"pipewire.sec.pid": pid, "application.process.binary": binary}}});
        let port = |id: u64, node: u64, direction: &str, channel: &str| json!({"id": id, "type": "PipeWire:Interface:Port", "info": {"props": {"node.id": node, "port.direction": direction, "audio.channel": channel}}});
        let mut graph = vec![
            client(1, 41, "jai"),
            client(2, 42, "Discord"),
            client(3, 43, "firefox"),
            node(10, "Stream/Output/Audio", "alsa_playback.jai", 1),
            node(11, "Stream/Output/Audio", "WEBRTC VoiceEngine", 2),
            node(12, "Stream/Input/Audio", "WEBRTC VoiceEngine", 2),
            node(13, "Stream/Input/Audio", "discord_capture", 2),
            node(14, "Stream/Input/Audio", "Firefox", 3),
        ];
        for (at, id) in [(20, 10), (30, 11), (40, 12), (50, 13), (60, 14)] {
            let direction = if id < 12 { "out" } else { "in" };
            graph.extend([port(at, id, direction, "FL"), port(at + 1, id, direction, "FR")]);
        }
        assert_eq!(into_discord(&graph, 41), [(20, 40), (21, 41)]);
        assert!(into_discord(&graph, 99).is_empty(), "another program's sound is not his to hand over");
        // One that records a single channel gets both of his in it.
        graph.retain(|item| item["info"]["props"]["node.id"] != 12);
        graph.push(port(45, 12, "in", "MONO"));
        assert_eq!(into_discord(&graph, 41), [(20, 45), (21, 45)]);
    }

    #[test]
    fn the_tv_hears_the_programs_themselves_and_never_his_own_voice() {
        let node = |id: u64, class: &str, more: Value| {
            let mut props = json!({"media.class": class, "client.id": id + 100});
            props.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            json!({"id": id, "type": "PipeWire:Interface:Node", "info": {"props": props}})
        };
        let port = |id: u64, node: u64, direction: &str, channel: &str| json!({"id": id, "type": "PipeWire:Interface:Port", "info": {"props": {"node.id": node, "port.direction": direction, "audio.channel": channel}}});
        let mut graph = vec![
            node(1, "Stream/Output/Audio", json!({"application.process.id": 41})),
            // (A player on PulseAudio's side: the server's number stands at its client.)
            node(2, "Stream/Output/Audio", json!({"application.process.id": 42})),
            json!({"id": 102, "type": "PipeWire:Interface:Client", "info": {"props": {"pipewire.sec.pid": 7}}}),
            node(3, "Stream/Output/Audio", json!({"application.process.id": 43})),
            node(4, "Stream/Output/Audio", json!({"node.virtual": true, "node.link-group": "combine-sink-1"})),
            node(5, "Stream/Input/Audio", json!({"application.process.id": 50})),
        ];
        for id in 1..=5 {
            let direction = if id == 5 { "in" } else { "out" };
            graph.extend([port(id * 10, id, direction, "FL"), port(id * 10 + 1, id, direction, "FR")]);
        }
        let none = None::<fn(u32) -> bool>;
        assert_eq!(programs(&graph, 41, 50, none), [(20, 50), (21, 51), (30, 50), (31, 51)], "not his own, not the mixer's");
        assert_eq!(programs(&graph, 41, 50, Some(|pid| pid == 42)), [(20, 50), (21, 51)], "the player alone");
        assert_eq!(programs(&graph, 41, 50, Some(|pid| pid == 99)).len(), 4, "it plays nothing: all of them");
    }
}
