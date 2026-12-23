//! What the sound server tells of its own accord: its Pulse protocol's events (PipeWire's
//! pipewire-pulse, or PulseAudio itself), on one lasting connection. The mixer used to ask through
//! `pactl` again and again, three or four times a second, and each time the server had to take in a
//! new client and tell every program that listens there of it; now it keeps what it was told until
//! something changes (`audio_mixer::sound_changed`). And his own stream learns when a screen share
//! begins to record it (`tts::recorded`).

use pulseaudio::protocol::{self, Command, SubscriptionEventFacility as Of, SubscriptionEventType as What, SubscriptionMask as Mask};
use std::io::BufReader;
use std::os::unix::net::UnixStream;

pub fn start() {
    let listening = || loop {
        if let Err(e) = listen() {
            tracing::debug!("[MIXER] The sound server's changes are not heard: {e}");
        }
        crate::audio_mixer::sound_changed(false);
        std::thread::sleep(std::time::Duration::from_secs(5));
    };
    if let Err(e) = std::thread::Builder::new().name("jai-sound-events".into()).spawn(listening) {
        tracing::warn!("[MIXER] The sound server's changes are not heard: {e}");
    }
}

/// Listens until the connection breaks.
fn listen() -> Result<(), String> {
    let failed = |e: protocol::ProtocolError| e.to_string();
    let socket = pulseaudio::socket_path_from_env().ok_or("no sound server")?;
    let mut server = BufReader::new(UnixStream::connect(socket).map_err(|e| e.to_string())?);
    let hello = protocol::AuthParams { version: protocol::MAX_VERSION, supports_shm: false, supports_memfd: false, cookie: crate::pulse_mic::cookie() };
    protocol::write_command_message(server.get_mut(), 0, &Command::Auth(hello), protocol::MAX_VERSION).map_err(failed)?;
    let (_, reply) = protocol::read_reply_message::<protocol::AuthReply>(&mut server, protocol::MAX_VERSION).map_err(failed)?;
    let version = reply.version.min(protocol::MAX_VERSION);
    let mut name = protocol::Props::new();
    name.set(protocol::Prop::ApplicationName, c"J.A.I.");
    protocol::write_command_message(server.get_mut(), 1, &Command::SetClientName(name), version).map_err(failed)?;
    protocol::read_reply_message::<protocol::SetClientNameReply>(&mut server, version).map_err(failed)?;
    let mask = Mask::SINK | Mask::SOURCE | Mask::SINK_INPUT | Mask::SOURCE_OUTPUT | Mask::SERVER;
    protocol::write_command_message(server.get_mut(), 2, &Command::Subscribe(mask), version).map_err(failed)?;
    protocol::read_ack_message(&mut server).map_err(failed)?;
    crate::audio_mixer::sound_changed(true);
    crate::tts::recorded(crate::audio_mixer::records_him());
    loop {
        let (_, Command::SubscribeEvent(event)) = protocol::read_command_message(&mut server, version).map_err(failed)? else { continue };
        crate::audio_mixer::sound_changed(true);
        // (A stream came or went: a share's recording, or the one it records.)
        if matches!(event.event_facility, Of::SourceOutput | Of::SinkInput) && event.event_type != What::Changed {
            crate::tts::recorded(crate::audio_mixer::records_him());
        }
    }
}
