//! PipeWire: connect *ports*, never a sink or a monitor of the default
//! device. A disappearing program leaves an unconnected stream, not the mix.
use super::{same, Audio, NowPlaying, CHANGED, ISOLATE, LOST, SEEK};
use crate::{kde, media::mpris, party_export::Process};
use serde_json::Value;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;
use zbus::zvariant::OwnedObjectPath;

fn select(track: &NowPlaying) -> Option<(String, mpris::Info)> {
    let mut found = mpris::names().ok()?.into_iter().filter(|n| mpris::short(n) == track.app).filter_map(|n| {
        let i = mpris::info(&n)?;
        same(track, &i.clone().into()).then_some((n, i))
    });
    let one = found.next()?;
    found.next().is_none().then_some(one)
}

pub(super) fn file(track: &NowPlaying) -> Option<PathBuf> {
    let (_, info) = select(track)?;
    let url = reqwest::Url::parse(&info.uri).ok()?;
    (url.scheme() == "file").then(|| url.to_file_path().ok()).flatten()
}

fn graph() -> Result<Vec<Value>, String> {
    let raw = Command::new("pw-dump").output().map_err(|_| "I need the PipeWire tools to isolate a music player.")?;
    serde_json::from_slice(&raw.stdout).map_err(|_| ISOLATE.into())
}

#[derive(Clone, Debug, PartialEq)]
struct Node {
    id: u64,
    serial: u64,
    ports: [u64; 2],
}

fn node(graph: &[Value], pid: u32, name: Option<&str>) -> Option<Node> {
    let (class, direction) = if name.is_some() { ("Stream/Input/Audio", "in") } else { ("Stream/Output/Audio", "out") };
    let mut matching = graph.iter().filter(|n| {
        if n["type"] != "PipeWire:Interface:Node" {
            return false;
        }
        let p = &n["info"]["props"];
        if p["media.class"] != class {
            return false;
        }
        let client = graph.iter().find(|c| c["id"] == p["client.id"]).map(|c| &c["info"]["props"]);
        if let Some(name) = name {
            p["node.name"] == name && p["node.autoconnect"] == false && client.is_some_and(|c| c["pipewire.sec.pid"] == pid)
        } else {
            n["info"]["state"] == "running" && (p["application.process.id"] == pid || client.is_some_and(|c| c["pipewire.sec.pid"] == pid))
        }
    });
    let n = matching.next()?;
    if matching.next().is_some() {
        return None;
    }
    let id = n["id"].as_u64()?;
    let port = |channel: &str| {
        graph.iter().find(|item| {
            let p = &item["info"]["props"];
            item["type"] == "PipeWire:Interface:Port" && p["node.id"] == id && p["port.direction"] == direction && p["audio.channel"] == channel
        })?["id"]
            .as_u64()
    };
    Some(Node { id, serial: n["info"]["props"]["object.serial"].as_u64()?, ports: [port("FL")?, port("FR")?] })
}

fn linked(graph: &[Value], from: &Node, to: &Node) -> bool {
    let mut ok = [false; 2];
    for info in graph.iter().filter(|v| v["type"] == "PipeWire:Interface:Link").map(|v| &v["info"]).filter(|p| p["input-node-id"] == to.id) {
        let Some(i) = to.ports.iter().position(|p| info["input-port-id"] == *p) else { return false };
        if ok[i] || info["state"] != "active" || info["output-node-id"] != from.id || info["output-port-id"] != from.ports[i] {
            return false;
        }
        ok[i] = true;
    }
    ok == [true; 2]
}

pub(super) struct Stream {
    owner: String,
    track: OwnedObjectPath,
    pid: u32,
    sink: String,
    from: Node,
    to: Node,
    recorder: Process,
    pub audio: Audio,
}

impl Stream {
    pub fn connected(&self) -> Result<(), String> {
        let g = graph()?;
        if node(&g, self.pid, None).as_ref() == Some(&self.from)
            && node(&g, self.recorder.0.id(), Some(&self.sink)).as_ref() == Some(&self.to)
            && linked(&g, &self.from, &self.to)
        {
            Ok(())
        } else {
            Err(LOST.into())
        }
    }

    pub fn now(&self) -> Option<NowPlaying> {
        mpris::info(&self.owner).filter(|n| n.track_id.as_ref() == Some(&self.track)).map(Into::into)
    }

    pub fn restart(&self, delay: f32) -> Result<(), String> {
        // Let samples queued before SetPosition drain, so the first frame
        // never contains the tail of the passage at which the order was given.
        mpris::control(&self.owner, "Pause").map_err(|_| SEEK)?;
        std::thread::sleep(Duration::from_secs_f32(delay.clamp(0.10, 0.75) + 0.12));
        self.now().ok_or(CHANGED)?;
        let seek = mpris::restart(&self.owner, &self.track);
        let now = self.now().ok_or(CHANGED)?;
        while self.audio.try_recv().is_ok() {}
        if !now.playing {
            mpris::control(&self.owner, "Play").map_err(|_| SEEK)?;
        }
        seek.map_err(|_| SEEK.into())
    }
}

pub(super) fn open(_: &tokio::runtime::Handle, track: &NowPlaying) -> Result<Stream, String> {
    const BUS: &str = "org.freedesktop.DBus";
    const PATH: &str = "/org/freedesktop/DBus";
    let (name, info) = select(track).ok_or(CHANGED)?;
    // Bind to the current connection. Reusing the public player name after a
    // restart must not let a different process take over mid-recording.
    let owner: String = kde::call(BUS, PATH, BUS, "GetNameOwner", &(&name,)).map_err(|_| CHANGED)?;
    let pid: u32 = kde::call(BUS, PATH, BUS, "GetConnectionUnixProcessID", &(&owner,)).map_err(|_| ISOLATE)?;
    let track_id = info.track_id.filter(|id| info.can_seek && !id.ends_with("/NoTrack")).ok_or(SEEK)?;
    let from = node(&graph()?, pid, None).ok_or(ISOLATE)?;
    let sink = format!("jai-export-{}", uuid::Uuid::new_v4());
    let props =
        format!("{{ node.name = {sink} node.autoconnect = false node.dont-fallback = true node.dont-reconnect = true node.stream.restore-target = false }}");
    let mut recorder = Process(
        Command::new("pw-record")
            .args(["--raw", "--rate=48000", "--channels=2", "--format=s16", "--latency=20ms", "--target=0", "--properties", &props, "-"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|_| ISOLATE)?,
    );
    let mut stdout = recorder.0.stdout.take().ok_or(ISOLATE)?;
    let to = (0..24)
        .find_map(|_| {
            std::thread::sleep(Duration::from_millis(25));
            node(&graph().ok()?, recorder.0.id(), Some(&sink))
        })
        .ok_or(ISOLATE)?;
    for (a, b) in from.ports.into_iter().zip(to.ports) {
        let done = Command::new("pw-link").args([a.to_string(), b.to_string()]).output().map_err(|_| ISOLATE)?;
        if !done.status.success() {
            return Err(ISOLATE.into());
        }
    }
    let (tx, audio) = std::sync::mpsc::sync_channel(200);
    std::thread::Builder::new()
        .name("jai-song".into())
        .spawn(move || {
            loop {
                let mut chunk = vec![0; 1920]; // 10 ms
                if stdout.read_exact(&mut chunk).is_err() || tx.send(chunk).is_err() {
                    break;
                }
            }
        })
        .map_err(|_| ISOLATE)?;
    let stream = Stream { owner, track: track_id, pid, sink, from, to, recorder, audio };
    for _ in 0..15 {
        if stream.connected().is_ok() {
            return Ok(stream);
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    Err(ISOLATE.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn party_export_requires_one_unique_player_and_both_isolated_channels() {
        let mut g = vec![
            json!({"id":8, "type":"PipeWire:Interface:Client", "info":{"props":{"pipewire.sec.pid":41}}}),
            json!({"id":9, "type":"PipeWire:Interface:Client", "info":{"props":{"pipewire.sec.pid":42}}}),
            json!({"id":10, "type":"PipeWire:Interface:Node", "info":{"state":"running", "props":{"media.class":"Stream/Output/Audio", "object.serial":27, "client.id":8}}}),
            json!({"id":11, "type":"PipeWire:Interface:Node", "info":{"state":"running", "props":{"media.class":"Stream/Input/Audio", "node.name":"record", "node.autoconnect":false,"object.serial":28, "client.id":9}}}),
        ];
        for (i, c) in ["FL", "FR"].iter().enumerate() {
            for (id, dir, base) in [(10, "out", 20), (11, "in", 30)] {
                g.push(json!({"id":base+i, "type":"PipeWire:Interface:Port","info":{"props":{"node.id":id,"port.direction":dir,"audio.channel":c}}}));
            }
            g.push(json!({"type":"PipeWire:Interface:Link","info":{"input-node-id":11,"output-node-id":10,"input-port-id":30+i,"output-port-id":20+i,"state":"active"}}));
        }
        let source = node(&g, 41, None).unwrap();
        let tap = node(&g, 42, Some("record")).unwrap();
        assert_eq!(source.ports, [20, 21]);
        assert!(linked(&g, &source, &tap));
        assert!(node(&g, 42, None).is_none());
        assert!(node(&g, 41, Some("record")).is_none());
        let right = g.pop().unwrap();
        assert!(!linked(&g, &source, &tap));
        g.push(right.clone());
        let mut wrong = right;
        wrong["info"]["output-node-id"] = json!(75);
        g.push(wrong);
        assert!(!linked(&g, &source, &tap));
        g[3]["info"]["props"]["node.autoconnect"] = json!(true);
        assert!(node(&g, 42, Some("record")).is_none());
        let mut other = g[2].clone();
        other["id"] = json!(17);
        g.push(other);
        assert!(node(&g, 41, None).is_none());
    }
}
