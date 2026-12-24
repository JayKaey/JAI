//! Tapo sends only the selected H.264 track. Control uses a separate ONVIF
//! connection pinned to the same address, with short, bounded motor pulses.
use super::{Frame, Tapo};
use base64::{engine::general_purpose::STANDARD, Engine};
use eframe::egui::ColorImage;
use futures_util::StreamExt;
use reqwest::{Client, Url};
use retina::client::{Credentials, Session, SessionOptions, SetupOptions, Transport};
use retina::codec::{CodecItem, FrameFormat};
use rust_h264::{decoder::Decoder, nal};
use std::time::{Duration, Instant};
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

const OFFLINE: &str = "Check the camera address, local camera account and RTSP access.";
const VIDEO: &str = "Select H.264 video on the camera or try the standard stream.";
const PTZ: &str = "Check ONVIF access, the camera clock and motor support.";
const DEVICE: &str = "http://www.onvif.org/ver10/device/wsdl";
const MEDIA: &str = "http://www.onvif.org/ver10/media/wsdl";
const MOTOR: &str = "http://www.onvif.org/ver20/ptz/wsdl";

fn picture(f: rust_h264::decoder::Frame) -> Result<ColorImage, String> {
    let (w, h) = (f.width as usize, f.height as usize);
    let stride = f.chroma_width() as usize;
    if f.bit_depth != 8 || stride != w.div_ceil(2) || f.chroma_height() as usize != h.div_ceil(2) {
        return Err(VIDEO.into());
    }
    let step = w.div_ceil(1280).max(1);
    let mut pixels = Vec::with_capacity(w.div_ceil(step) * h.div_ceil(step));
    for y in (0..h).step_by(step) {
        for x in (0..w).step_by(step) {
            let at = (y / 2) * stride + x / 2;
            let [r, g, b] = crate::camera_feed::rgb(f.y[y * w + x], f.u[at], f.v[at]);
            pixels.push(eframe::egui::Color32::from_rgb(r, g, b));
        }
    }
    Ok(ColorImage { size: [w.div_ceil(step), h.div_ceil(step)], pixels })
}

fn decode(decoder: &mut Decoder, bytes: &[u8]) -> Result<Option<ColorImage>, String> {
    for unit in nal::parse_annex_b(bytes) {
        if unit.nal_unit_type == nal::NalUnitType::Sps {
            let s = nal::parse_sps_info(&unit).map_err(|_| VIDEO)?;
            if s.coded_width > 2688 || s.coded_height > 1536 || s.chroma_format != 1 || s.bit_depth_luma != 8 || s.reference_frames > 16 {
                return Err(VIDEO.into());
            }
        }
        decoder.decode_nal(&unit).map_err(|_| VIDEO)?;
    }
    // Retina supplies a complete access unit. Finish its last slice here so a live
    // picture never waits in a display-order queue for the next keyframe.
    decoder.flush().map(picture).transpose()
}

async fn connect(camera: &Tapo, port: u16) -> Result<retina::client::Demuxed, String> {
    let stream = if camera.hd { 1 } else { 2 };
    let url = Url::parse(&format!("rtsp://{}:{port}/stream{stream}", camera.ip)).map_err(|_| OFFLINE)?;
    let auth = Credentials { username: camera.user.clone(), password: camera.password.clone() };
    let mut session = Session::describe(url, SessionOptions::default().creds(Some(auth))).await.map_err(|_| OFFLINE)?;
    let video = session.streams().iter().position(|s| s.media() == "video" && s.encoding_name() == "h264").ok_or(VIDEO)?;
    let transport = Transport::Tcp(Default::default());
    session.setup(video, SetupOptions::default().transport(transport).frame_format(FrameFormat::SIMPLE)).await.map_err(|_| OFFLINE)?;
    session.play(Default::default()).await.map_err(|_| OFFLINE)?.demuxed().map_err(|_| VIDEO.into())
}

pub(super) async fn receive(camera: &Tapo, frames: &watch::Sender<Option<Frame>>) -> Result<(), String> {
    let video = tokio::time::timeout(Duration::from_secs(8), connect(camera, 554)).await.map_err(|_| OFFLINE)??;
    stream(video, frames).await
}

async fn stream(mut video: retina::client::Demuxed, frames: &watch::Sender<Option<Frame>>) -> Result<(), String> {
    let mut decoder = None;
    let start = Instant::now();
    let mut offset = f64::INFINITY;
    let mut shown = i64::MIN;
    let mut deadline = tokio::time::Instant::now() + Duration::from_secs(8);
    loop {
        let item = tokio::time::timeout_at(deadline, video.next()).await.map_err(|_| OFFLINE)?.ok_or(OFFLINE)?.map_err(|_| OFFLINE)?;
        let CodecItem::VideoFrame(data) = item else { continue };
        let timestamp = data.timestamp();
        // Compare the camera clock with our fastest arrival. After a stall, skip the
        // backlog and reacquire a fresh keyframe before the motor can follow anything.
        let delay = start.elapsed().as_secs_f64() - timestamp.elapsed_secs();
        offset = offset.min(delay);
        let lag = delay - offset;
        if lag > 0.8 {
            decoder = None;
            continue;
        }
        if data.loss() != 0 {
            decoder = None;
        }
        if decoder.is_none() && !data.is_random_access_point() {
            continue;
        }
        let at = Instant::now() - Duration::from_secs_f64(lag);
        let mut current = decoder.take().unwrap_or_else(Decoder::new);
        let (next, image) = tokio::task::spawn_blocking(move || {
            let image = decode(&mut current, data.data());
            (current, image)
        })
        .await
        .map_err(|_| VIDEO)?;
        decoder = Some(next);
        if let Some(image) = image?.filter(|_| timestamp.timestamp() > shown) {
            shown = timestamp.timestamp();
            deadline = tokio::time::Instant::now() + Duration::from_secs(5);
            frames.send_replace(Some(Frame { image: image.into(), at }));
        }
    }
}

fn xml(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn envelope(camera: &Tapo, body: &str) -> String {
    let nonce = uuid::Uuid::new_v4();
    let created = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    // ONVIF Profile S uses the WS-Security UsernameToken PasswordDigest.
    let mut hash = ring::digest::Context::new(&ring::digest::SHA1_FOR_LEGACY_USE_ONLY);
    hash.update(nonce.as_bytes());
    hash.update(created.as_bytes());
    hash.update(camera.password.as_bytes());
    let digest = STANDARD.encode(hash.finish().as_ref());
    let nonce = STANDARD.encode(nonce.as_bytes());
    let user = xml(&camera.user);
    let spec = "http://docs.oasis-open.org/wss/2004/01/oasis-200401-wss";
    format!(
        r#"<s:Envelope xmlns:s="http://www.w3.org/2003/05/soap-envelope" xmlns:d="{DEVICE}" xmlns:m="{MEDIA}" xmlns:p="{MOTOR}" xmlns:t="http://www.onvif.org/ver10/schema">
<s:Header><w:Security s:mustUnderstand="1" xmlns:w="{spec}-wssecurity-secext-1.0.xsd" xmlns:u="{spec}-wssecurity-utility-1.0.xsd">
<w:UsernameToken><w:Username>{user}</w:Username><w:Password Type="{spec}-username-token-profile-1.0#PasswordDigest">{digest}</w:Password>
<w:Nonce EncodingType="{spec}-soap-message-security-1.0#Base64Binary">{nonce}</w:Nonce><u:Created>{created}</u:Created></w:UsernameToken>
</w:Security></s:Header><s:Body>{body}</s:Body></s:Envelope>"#
    )
}

async fn call(http: &Client, camera: &Tapo, url: &Url, service: &str, action: &str, body: &str) -> Result<String, String> {
    let packet = envelope(camera, body);
    let send = || http.post(url.clone()).header("Content-Type", format!("application/soap+xml; charset=utf-8; action=\"{service}/{action}\"")).body(packet.clone());
    let mut response = send().send().await.map_err(|_| PTZ)?;
    if response.status() == 401 {
        let header = response.headers().get(reqwest::header::WWW_AUTHENTICATE).and_then(|v| v.to_str().ok()).ok_or(PTZ)?;
        let mut challenge = digest_auth::parse(header).map_err(|_| PTZ)?;
        let context = digest_auth::AuthContext::new_post(camera.user.as_str(), camera.password.as_str(), url.path(), Some(packet.as_bytes()));
        let auth = challenge.respond(&context).map_err(|_| PTZ)?;
        response = send().header(reqwest::header::AUTHORIZATION, auth.to_header_string()).send().await.map_err(|_| PTZ)?;
    }
    if !response.status().is_success() {
        return Err(PTZ.into());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| PTZ)? {
        if bytes.len() + chunk.len() > 512 * 1024 {
            return Err(PTZ.into());
        }
        bytes.extend_from_slice(&chunk);
    }
    let reply = String::from_utf8(bytes).map_err(|_| PTZ)?;
    let doc = roxmltree::Document::parse(&reply).map_err(|_| PTZ)?;
    let expected = format!("{action}Response");
    if doc.descendants().any(|n| n.has_tag_name("Fault")) || !doc.descendants().any(|n| n.has_tag_name(expected.as_str())) {
        return Err(PTZ.into());
    }
    Ok(reply)
}

fn endpoint(doc: &roxmltree::Document<'_>, base: &Url, name: &str) -> Result<Url, String> {
    let address = doc.descendants().find(|n| n.has_tag_name(name)).and_then(|n| n.children().find(|a| a.has_tag_name("XAddr"))).and_then(|n| n.text()).ok_or(PTZ)?;
    let url = base.join(address.trim()).map_err(|_| PTZ)?;
    if url.origin() != base.origin() || url.query().is_some() || !url.username().is_empty() || url.password().is_some() {
        return Err(PTZ.into());
    }
    Ok(url)
}

pub(super) struct Motor {
    http: Client,
    url: Url,
    profile: String,
}

impl Motor {
    pub(super) async fn open(camera: &Tapo, port: u16) -> Result<Self, String> {
        let http = Client::builder().no_proxy().redirect(reqwest::redirect::Policy::none()).timeout(Duration::from_secs(2)).build().map_err(|_| PTZ)?;
        let base = Url::parse(&format!("http://{}:{port}/onvif/device_service", camera.ip)).map_err(|_| PTZ)?;
        let capabilities = call(&http, camera, &base, DEVICE, "GetCapabilities", "<d:GetCapabilities><d:Category>All</d:Category></d:GetCapabilities>").await?;
        let doc = roxmltree::Document::parse(&capabilities).map_err(|_| PTZ)?;
        let url = endpoint(&doc, &base, "PTZ")?;
        let media = endpoint(&doc, &base, "Media")?;
        let profiles = call(&http, camera, &media, MEDIA, "GetProfiles", "<m:GetProfiles/>").await?;
        let doc = roxmltree::Document::parse(&profiles).map_err(|_| PTZ)?;
        let profile = doc
            .descendants()
            .filter(|n| n.has_tag_name("Profiles") && n.attribute("token").is_some())
            .max_by_key(|n| n.children().any(|c| c.has_tag_name("PTZConfiguration")))
            .and_then(|n| n.attribute("token"))
            .ok_or(PTZ)?;
        Ok(Self { http, url, profile: xml(profile) })
    }

    pub(super) async fn pulse(&self, camera: &Tapo, dx: i32, dy: i32, stop: &CancellationToken) -> Result<(), String> {
        if stop.is_cancelled() {
            return Ok(());
        }
        let profile = &self.profile;
        let x = (dx as f32 / 24.).clamp(-0.85, 0.85);
        let y = (dy as f32 / 24.).clamp(-0.85, 0.85);
        let body = format!(
            r#"<p:ContinuousMove><p:ProfileToken>{profile}</p:ProfileToken><p:Velocity><t:PanTilt x="{x}" y="{y}"/></p:Velocity><p:Timeout>PT0.5S</p:Timeout></p:ContinuousMove>"#
        );
        let moved = call(&self.http, camera, &self.url, MOTOR, "ContinuousMove", &body).await;
        if moved.is_ok() {
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_millis(185)) => {}
                _ = stop.cancelled() => {}
            }
        }
        // A lost response can mean a successful move. Send Stop in either case.
        let halt = format!("<p:Stop><p:ProfileToken>{profile}</p:ProfileToken><p:PanTilt>true</p:PanTilt></p:Stop>");
        call(&self.http, camera, &self.url, MOTOR, "Stop", &halt).await?;
        moved.map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::{
        io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
        net::{TcpListener, TcpStream},
    };

    fn test_camera() -> Tapo {
        Tapo { ip: std::net::Ipv4Addr::LOCALHOST, user: "test&one".into(), password: "local-only".into(), hd: false }
    }

    async fn request(socket: &mut BufReader<TcpStream>) -> (String, String) {
        let mut headers = String::new();
        loop {
            let n = socket.read_line(&mut headers).await.unwrap();
            assert!(n > 0);
            if headers.ends_with("\r\n\r\n") {
                break;
            }
        }
        let size = headers.to_lowercase().lines().find_map(|s| s.strip_prefix("content-length: ")?.parse::<usize>().ok()).unwrap_or(0);
        let mut body = vec![0; size];
        socket.read_exact(&mut body).await.unwrap();
        (headers, String::from_utf8(body).unwrap())
    }

    #[tokio::test]
    async fn room_camera_onvif_keeps_credentials_on_host_and_stops_even_after_a_fault() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = tokio::spawn(async move {
            for (method, reply) in [
                (
                    "GetCapabilities",
                    format!("<GetCapabilitiesResponse><Media><XAddr>http://127.0.0.1:{port}/media</XAddr></Media><PTZ><XAddr>/motor</XAddr></PTZ></GetCapabilitiesResponse>"),
                ),
                ("GetProfiles", "<GetProfilesResponse><Profiles token='p1'><PTZConfiguration/></Profiles><Profiles token='p2'/></GetProfilesResponse>".into()),
                ("ContinuousMove", "<Fault/>".into()),
                ("Stop", "<StopResponse/>".into()),
            ] {
                let mut peer = BufReader::new(listener.accept().await.unwrap().0);
                let (headers, body) = request(&mut peer).await;
                assert!(headers.contains(method) && body.contains(method));
                assert!(body.contains("test&amp;one") && body.contains("PasswordDigest") && !body.contains("local-only"));
                assert!(roxmltree::Document::parse(&body).is_ok());
                if method == "ContinuousMove" {
                    assert!(headers.starts_with("POST /motor "));
                    assert!(body.contains("PT0.5S") && body.contains(">p1<") && !body.contains(">p2<"));
                }
                let response = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}", reply.len());
                peer.get_mut().write_all(response.as_bytes()).await.unwrap();
            }
        });
        let camera = test_camera();
        let motor = Motor::open(&camera, port).await.unwrap();
        let stop = CancellationToken::new();
        assert_eq!(motor.pulse(&camera, 9, 0, &stop).await.unwrap_err(), PTZ);
        server.await.unwrap();
        stop.cancel();
        assert!(motor.pulse(&camera, 0, -10, &stop).await.is_ok());
        let base = Url::parse("http://127.0.0.1:2020/device").unwrap();
        for url in ["http://192.168.1.40:2020/ptz", "http://127.0.0.1:80/ptz", "http://test@127.0.0.1:2020/ptz", "https://example.com/ptz"] {
            let body = format!("<PTZ><XAddr>{url}</XAddr></PTZ>");
            assert!(endpoint(&roxmltree::Document::parse(&body).unwrap(), &base, "PTZ").is_err());
        }
    }

    #[tokio::test]
    async fn room_camera_rtsp_takes_only_video_and_decodes_a_real_h264_frame() {
        // A 32 x 16 solid red frame, encoded with x264. No camera footage.
        const SPS: &[u8] = &[0x67, 0x42, 0xc0, 0x0a, 0xdc, 0xbb, 0x01, 0x10, 0, 0, 3, 0, 0x10, 0, 0, 3, 0, 0xa8, 0xf1, 0x22, 0x78];
        const PPS: &[u8] = &[0x68, 0xce, 0x0f, 0xc8];
        const IDR: &[u8] = &[0x65, 0x88, 0x84, 0x3a, 0x11, 0x8a, 0, 2, 0x18, 0xf1, 0xc0, 0, 0x40, 0xf6, 0x38, 0, 8, 0x79, 0x49, 0xe0];
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = tokio::spawn(async move {
            let mut socket = BufReader::new(listener.accept().await.unwrap().0);
            let session = "Session: 42\r\n";
            let sdp=format!("v=0\r\no=- 1 1 IN IP4 127.0.0.1\r\ns=Fixture\r\nc=IN IP4 127.0.0.1\r\nt=0 0\r\na=control:*\r\nm=video 0 RTP/AVP 96\r\na=rtpmap:96 H264/90000\r\na=fmtp:96 packetization-mode=1;sprop-parameter-sets={},{}\r\na=control:track1\r\nm=audio 0 RTP/AVP 0\r\na=control:track2\r\n",STANDARD.encode(SPS),STANDARD.encode(PPS));
            for method in ["DESCRIBE", "SETUP", "PLAY"] {
                let (header, _) = request(&mut socket).await;
                assert!(header.starts_with(method), "{header}");
                assert!(!header.contains("track2") && !header.contains("local-only"));
                if method == "DESCRIBE" {
                    assert!(header.contains("/stream2 "));
                }
                let header = header.to_lowercase();
                let seq = header.lines().find_map(|l| l.strip_prefix("cseq: ")).unwrap();
                let fields = match method {
                    "DESCRIBE" => format!("Content-Type: application/sdp\r\nContent-Length: {}\r\n\r\n{sdp}", sdp.len()),
                    "SETUP" => format!("{session}Transport: RTP/AVP/TCP;unicast;interleaved=0-1;ssrc=12345678\r\n\r\n"),
                    _ => format!("{session}\r\n"),
                };
                let response = format!("RTSP/1.0 200 OK\r\nCSeq: {seq}\r\n{fields}");
                socket.get_mut().write_all(response.as_bytes()).await.unwrap();
            }
            // Only a single picture. Waiting for the next keyframe would leave us blank.
            let mut frame = vec![b'$', 0, 0, (12 + IDR.len()) as u8, 0x80, 0xe0, 0, 1];
            frame.extend(18000u32.to_be_bytes());
            frame.extend(0x12345678u32.to_be_bytes());
            frame.extend(IDR);
            socket.get_mut().write_all(&frame).await.unwrap();
        });
        let (send, mut receive) = watch::channel(None);
        let task = tokio::spawn(async move {
            let stream_in = connect(&test_camera(), port).await?;
            stream(stream_in, &send).await
        });
        server.await.unwrap();
        if !matches!(tokio::time::timeout(Duration::from_secs(3), receive.changed()).await, Ok(Ok(()))) {
            panic!("No picture, stream ended with {:?}", task.await);
        }
        let frame = receive.borrow().clone().unwrap();
        assert_eq!(frame.image.size, [32, 16]);
        let pixel = frame.image.pixels[10];
        assert!(pixel.r() > 240 && pixel.g() < 12 && pixel.b() < 12);
        task.abort();
    }
}
