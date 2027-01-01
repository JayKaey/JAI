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

/// The links of his own into Discord, while the call hears him.
static WAY: Mutex<Vec<(u64, u64)>> = Mutex::new(Vec::new());

/// Lets the call hear what he plays, until `leave_discord`. Asked again it links what is new:
/// Discord opens another stream when Sir changes his microphone.
pub(crate) fn enter_discord() -> Result<(), String> {
    let graph = graph().ok_or("I need PipeWire's own tools (pw-dump and pw-link) to speak in your call, Sir.")?;
    let ways = into_discord(&graph, std::process::id());
    let mut mine = lock(&WAY);
    mine.retain(|way| linked(&graph, way));
    for way in ways {
        if !linked(&graph, &way) && link(way.0, way.1, true) {
            mine.push(way);
        }
    }
    if mine.is_empty() { Err("Discord isn't recording you right now, Sir. Are you in a voice channel?".into()) } else { Ok(()) }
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
