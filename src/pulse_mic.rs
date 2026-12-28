//! Microphones on Linux, through the sound server's Pulse protocol (PipeWire's pipewire-pulse, or
//! PulseAudio itself), in Rust (the `pulseaudio` crate). cpal speaks ALSA there, and ALSA offers
//! only the server's default: with that one dead (a headset whose microphone was off, -87 dB) he
//! heard nothing while Sir spoke into the desk microphone beside it (Sir, 2026-12-05: "JAI cant
//! hear me"). Here every microphone has the name Plasma's own settings give it and any of them can
//! be opened, so `ears` keeps the others for failover, as on Windows.

use futures_executor::block_on;
use pulseaudio::protocol;
use std::time::Duration;

/// One microphone of the sound server's.
#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    pub index: u32,
    /// What Plasma's settings call it ("fifine Microphone Mono").
    pub name: String,
    /// The server's default (Sir's choice in Plasma's settings, else the server's own).
    pub default: bool,
    /// A microphone of one of this PC's sound cards: no filter's, and no Bluetooth headset's
    /// (opening that one would switch the headset to its call profile).
    pub physical: bool,
}

/// The rate every microphone is heard at (the server converts).
pub const RATE: u32 = 48_000;

/// A call to the server, given up after a while: a server that hangs must not hang his ears.
fn within<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("jai-pulse".into())
        .spawn(move || {
            let _ = tx.send(f());
        })
        .map_err(|e| e.to_string())?;
    rx.recv_timeout(Duration::from_secs(3)).map_err(|_| "the sound server did not answer".to_string())?
}

/// A connection to the server, which ends with this. (The crate's own thread holds one open for ever, and the
/// server takes 64 from all programs together: with a look for new microphones every few seconds nobody else
/// got in two minutes after his start, 3.77 to 3.81.)
pub(crate) struct Connection(pulseaudio::Client, std::os::unix::net::UnixStream);

impl std::ops::Deref for Connection {
    type Target = pulseaudio::Client;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        let _ = self.1.shutdown(std::net::Shutdown::Both);
    }
}

pub(crate) fn client() -> Result<Connection, String> {
    let socket = pulseaudio::socket_path_from_env().ok_or("no sound server")?;
    let socket = std::os::unix::net::UnixStream::connect(socket).map_err(|e| e.to_string())?;
    let line = socket.try_clone().map_err(|e| e.to_string())?;
    pulseaudio::Client::new_unix(c"J.A.I.", socket, Some(cookie())).map(|client| Connection(client, line)).map_err(|e| e.to_string())
}

/// The cookie the server is greeted with: its file's, else 256 zero bytes. (Without a file the
/// crate sends none, and the server refuses the greeting: "Protocol error", and he heard nothing
/// again. PipeWire reads no cookie; libpulse would have made one.)
pub fn cookie() -> Vec<u8> {
    pulseaudio::cookie_path_from_env().and_then(|p| std::fs::read(p).ok()).unwrap_or_else(|| vec![0; 256])
}

/// Every microphone (no output's monitor), or None without a Pulse server.
pub fn sources() -> Option<Vec<Source>> {
    within(|| {
        let client = client()?;
        let default = block_on(client.server_info()).map_err(|e| e.to_string())?.default_source_name;
        let list = block_on(client.list_sources()).map_err(|e| e.to_string())?;
        Ok(list
            .into_iter()
            .filter(|s| s.monitor_of_sink_index.is_none())
            .map(|s| Source {
                index: s.index,
                name: s.description.as_ref().unwrap_or(&s.name).to_string_lossy().into_owned(),
                default: default.as_ref() == Some(&s.name),
                physical: s.name.to_bytes().starts_with(b"alsa_input."),
            })
            .collect())
    })
    .ok()
}

/// Every output by the name Plasma's settings give it, or None without a Pulse server.
pub fn outputs() -> Option<Vec<String>> {
    within(|| {
        let list = block_on(client()?.list_sinks()).map_err(|e| e.to_string())?;
        Ok(list.into_iter().map(|s| s.description.as_ref().unwrap_or(&s.name).to_string_lossy().into_owned()).collect())
    })
    .ok()
}

/// A microphone being heard; dropping it ends the stream.
pub struct Capture {
    _stream: pulseaudio::RecordStream,
    _client: Connection,
}

/// Opens microphone `index`: its sound, mono at `RATE`, goes to `hear` as it comes, about every
/// 20 ms.
pub fn capture(index: u32, mut hear: impl FnMut(&[f32]) + Send + 'static) -> Result<Capture, String> {
    within(move || {
        let client = client()?;
        let params = protocol::RecordStreamParams {
            sample_spec: protocol::SampleSpec { format: protocol::SampleFormat::Float32Le, channels: 1, sample_rate: RATE },
            channel_map: protocol::ChannelMap::mono(),
            source_index: Some(index),
            // (Asked for nothing, PipeWire hands a record stream its sound two seconds at a time.)
            buffer_attr: protocol::stream::BufferAttr { fragment_size: RATE / 50 * 4, ..Default::default() },
            flags: protocol::stream::StreamFlags { adjust_latency: true, ..Default::default() },
            ..Default::default()
        };
        let (mut held, mut samples) = (Vec::<u8>::new(), Vec::<f32>::new());
        let stream = block_on(client.create_record_stream(params, move |bytes: &[u8]| {
            held.extend_from_slice(bytes);
            let whole = held.len() / 4 * 4;
            samples.clear();
            samples.extend(held[..whole].chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])));
            held.drain(..whole);
            hear(&samples);
        }))
        .map_err(|e| e.to_string())?;
        Ok(Capture { _stream: stream, _client: client })
    })
}
