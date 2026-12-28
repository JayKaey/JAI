//! What the sound server tells of its own accord: its Pulse protocol's events (PipeWire's
//! pipewire-pulse, or PulseAudio itself), on one lasting connection. The mixer used to ask through
//! `pactl` again and again, three or four times a second, and each time the server had to take in a
//! new client and tell every program that listens there of it; now it keeps what it was told until
//! something changes (`audio_mixer::sound_changed`). And his own stream learns when a screen share
//! begins to record it (`tts::recorded`). What he sets on many outputs at once goes over a second
//! such connection (`set`).

use crate::audio_mixer::Set;
use pulseaudio::protocol::{self, ChannelVolume, Command, ProtocolError, SetDeviceMuteParams, SetDeviceVolumeParams, SinkInfoList, SubscriptionEventFacility as Of, SubscriptionEventType as What, SubscriptionMask as Mask, Volume};
use std::ffi::CString;
use std::io::{BufReader, Write};
use std::os::unix::net::UnixStream;
use std::sync::Mutex;
use std::time::Duration;

type Server = BufReader<UnixStream>;

pub fn start() {
    let listening = || loop {
        if let Err(e) = listen() {
            tracing::debug!("[MIXER] The sound server's changes are not heard: {e}");
        }
        crate::audio_mixer::sound_changed(false);
        std::thread::sleep(Duration::from_secs(5));
    };
    if let Err(e) = std::thread::Builder::new().name("jai-sound-events".into()).spawn(listening) {
        tracing::warn!("[MIXER] The sound server's changes are not heard: {e}");
    }
}

/// A connection on which he has said who he is, and the protocol's version both of them know.
fn greeted() -> Result<(Server, u16), String> {
    let failed = |e: ProtocolError| e.to_string();
    let socket = pulseaudio::socket_path_from_env().ok_or("no sound server")?;
    let mut server = BufReader::new(UnixStream::connect(socket).map_err(|e| e.to_string())?);
    server.get_ref().set_read_timeout(Some(Duration::from_secs(2))).map_err(|e| e.to_string())?;
    let hello = protocol::AuthParams { version: protocol::MAX_VERSION, supports_shm: false, supports_memfd: false, cookie: crate::pulse_mic::cookie() };
    protocol::write_command_message(server.get_mut(), 0, &Command::Auth(hello), protocol::MAX_VERSION).map_err(failed)?;
    let (_, reply) = protocol::read_reply_message::<protocol::AuthReply>(&mut server, protocol::MAX_VERSION).map_err(failed)?;
    let version = reply.version.min(protocol::MAX_VERSION);
    let mut name = protocol::Props::new();
    name.set(protocol::Prop::ApplicationName, c"J.A.I.");
    protocol::write_command_message(server.get_mut(), 1, &Command::SetClientName(name), version).map_err(failed)?;
    protocol::read_reply_message::<protocol::SetClientNameReply>(&mut server, version).map_err(failed)?;
    Ok((server, version))
}

/// Whether a share records him, and whether Discord shares any program's sound. (Where the server does not
/// say, it stays as it was.)
fn look_for_shares() {
    if let Some(by) = crate::audio_mixer::record_him() {
        crate::tts::recorded(!by.is_empty());
    }
    if let Some(on) = crate::audio_mixer::discord_shares() {
        crate::share_guard::watch(on);
    }
}

/// Listens until the connection breaks.
fn listen() -> Result<(), String> {
    let failed = |e: ProtocolError| e.to_string();
    let (mut server, version) = greeted()?;
    let mask = Mask::SINK | Mask::SOURCE | Mask::SINK_INPUT | Mask::SOURCE_OUTPUT | Mask::SERVER;
    protocol::write_command_message(server.get_mut(), 2, &Command::Subscribe(mask), version).map_err(failed)?;
    protocol::read_ack_message(&mut server).map_err(failed)?;
    server.get_ref().set_read_timeout(None).map_err(|e| e.to_string())?;
    crate::audio_mixer::sound_changed(true);
    look_for_shares();
    loop {
        let (_, Command::SubscribeEvent(event)) = protocol::read_command_message(&mut server, version).map_err(failed)? else { continue };
        crate::audio_mixer::sound_changed(true);
        // (A stream came or went: a share's recording, or the one it records.)
        if matches!(event.event_facility, Of::SourceOutput | Of::SinkInput) && event.event_type != What::Changed {
            look_for_shares();
        }
    }
}

/// Sets outputs, by their sink names, all in one message: whether each took it.
pub fn set(changes: &[(String, Set)]) -> Result<Vec<bool>, String> {
    static KEPT: Mutex<Option<(Server, u16)>> = Mutex::new(None);
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    let over = |(mut server, version): (Server, u16)| sent(&mut server, version, changes).map(|done| (done, (server, version)));
    // (The one from before may have broken since.)
    let (done, open) = match kept.take().map(over) {
        Some(Ok(done)) => done,
        _ => over(greeted()?).map_err(|e| e.to_string())?,
    };
    *kept = Some(open);
    Ok(done)
}

/// Sends them, then takes the answers, which come in the same order.
fn sent(server: &mut Server, version: u16, changes: &[(String, Set)]) -> Result<Vec<bool>, ProtocolError> {
    // (A level is set on every channel, and only the server knows how many there are.)
    let outputs = if changes.iter().any(|(_, set)| matches!(set, Set::Level(_))) {
        protocol::write_command_message(server.get_mut(), 0, &Command::GetSinkInfoList, version)?;
        protocol::read_reply_message::<SinkInfoList>(server, version)?.1
    } else {
        Vec::new()
    };
    let mut message = Vec::new();
    for (name, set) in changes {
        let device_name = CString::new(name.as_str()).ok();
        let command = match set {
            Set::Mute(mute) => Command::SetSinkMute(SetDeviceMuteParams { device_index: None, device_name, mute: *mute }),
            Set::Level(level) => {
                let channels = outputs.iter().find(|o| Some(&o.name) == device_name.as_ref()).map_or(2, |o| o.cvolume.channels().len());
                let mut volume = ChannelVolume::empty();
                (0..channels).for_each(|_| volume.push(Volume::from_u32_clamped((level.clamp(0.0, 1.0) * Volume::NORM.as_u32() as f32).round() as u32)));
                Command::SetSinkVolume(SetDeviceVolumeParams { device_index: None, device_name, volume })
            }
        };
        protocol::write_command_message(&mut message, 0, &command, version)?;
    }
    server.get_mut().write_all(&message)?;
    let answer = |_| match protocol::read_ack_message(server) {
        Ok(_) => Ok(true),
        Err(ProtocolError::ServerError(_)) => Ok(false),
        Err(e) => Err(e),
    };
    changes.iter().map(answer).collect()
}
