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
    let has = |node: &Value, key: &str, fits: &dyn Fn(&Value) -> bool| {
        let p = &node["info"]["props"];
        let client = graph.iter().find(|c| c["type"] == "PipeWire:Interface:Client" && c["id"] == p["client.id"]);
        fits(&p[key]) || client.is_some_and(|c| fits(&c["info"]["props"][key]))
    };
    let streams = |class: &'static str| graph.iter().filter(move |n| n["type"] == "PipeWire:Interface:Node" && n["info"]["props"]["media.class"] == class);
    let his = |n: &&Value| ["pipewire.sec.pid", "application.process.id"].iter().any(|key| has(n, key, &|pid| *pid == me));
    let records = |n: &&Value| {
        let discord = |name: &Value| name.as_str().is_some_and(|name| DISCORDS.iter().any(|d| name.to_lowercase().contains(d)));
        n["info"]["props"]["node.name"] != "discord_capture" && ["application.process.binary", "application.name"].iter().any(|key| has(n, key, &discord))
    };
    let channel = |node: &Value, direction: &str, name: &str| {
        let id = node["id"].as_u64()?;
        port(graph, id, direction, name).or_else(|| port(graph, id, direction, "MONO"))
    };
    let mut ways = Vec::new();
    for from in streams("Stream/Output/Audio").filter(his) {
        for to in streams("Stream/Input/Audio").filter(records) {
            ways.extend(["FL", "FR"].iter().filter_map(|side| Some((channel(from, "out", side)?, channel(to, "in", side)?))));
        }
    }
    ways.dedup();
    ways
}

/// The links of his own into Discord, while the call hears him.
static WAY: Mutex<Vec<(u64, u64)>> = Mutex::new(Vec::new());

/// Lets the call hear what he plays, until `leave_discord`. Asked again it links what is new:
/// Discord opens another stream when Sir changes his microphone.
pub(crate) fn enter_discord() -> Result<(), String> {
    let graph = graph().ok_or("I need PipeWire's own tools (pw-dump and pw-link) to speak in your call, Sir.")?;
    let ways = into_discord(&graph, std::process::id());
    let linked = |way: &(u64, u64)| graph.iter().any(|l| l["type"] == "PipeWire:Interface:Link" && l["info"]["output-port-id"] == way.0 && l["info"]["input-port-id"] == way.1);
    let mut mine = lock(&WAY);
    mine.retain(linked);
    for way in ways {
        if !linked(&way) && link(way.0, way.1, true) {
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
}
