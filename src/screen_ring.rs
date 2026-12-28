//! The last while of the screen in memory, as the graphics card encodes it: what "clip that" keeps.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// The last while of the screen as it is recorded: an MPEG transport stream, cut where a whole picture begins.
#[derive(Default)]
pub(crate) struct Ring {
    /// The stream's table of contents, as it came last: a part cut out of it needs that in front.
    program: Vec<u8>,
    map: Vec<u8>,
    map_pid: Option<u16>,
    picture_pid: Option<u16>,
    /// From one whole picture to the next, and when each began.
    pieces: VecDeque<(Instant, Vec<u8>)>,
    /// The beginning of a packet that is not all there yet.
    rest: Vec<u8>,
}

/// One packet of the stream.
const PACKET: usize = 188;

impl Ring {
    /// More of the stream, at `now`; what is older than `keep`, or too much, is dropped.
    pub fn push(&mut self, bytes: &[u8], now: Instant, keep: Duration, most: usize) {
        self.rest.extend_from_slice(bytes);
        let all = std::mem::take(&mut self.rest);
        let mut packets = all.chunks_exact(PACKET);
        for packet in &mut packets {
            self.packet(packet, now);
        }
        self.rest = packets.remainder().to_vec();
        while self.pieces.len() > 1 && (self.pieces.get(1).is_some_and(|(began, _)| now.duration_since(*began) > keep) || self.bytes() > most) {
            self.pieces.pop_front();
        }
    }

    pub fn bytes(&self) -> usize {
        self.pieces.iter().map(|(_, piece)| piece.len()).sum()
    }

    fn packet(&mut self, packet: &[u8], now: Instant) {
        let pid = u16::from(packet[1] & 0x1f) << 8 | u16::from(packet[2]);
        let begins = packet[1] & 0x40 != 0;
        // (Behind the packet's head, and behind what else stands before what it carries.)
        let extra = packet[3] & 0x20 != 0;
        let from = if extra { 5 + usize::from(packet[4]) } else { 4 };
        let table = || packet.get(from + 1 + usize::from(*packet.get(from)?)..);
        if pid == 0 && begins {
            self.map_pid = table().and_then(|t| Some(u16::from(t.get(10)? & 0x1f) << 8 | u16::from(*t.get(11)?))).or(self.map_pid);
            self.program = packet.to_vec();
        } else if Some(pid) == self.map_pid && begins {
            self.picture_pid = table().and_then(picture).or(self.picture_pid);
            self.map = packet.to_vec();
        } else if Some(pid) == self.picture_pid && begins && extra && packet[4] > 0 && packet[5] & 0x40 != 0 {
            // (A whole picture, from which a film can begin.)
            self.pieces.push_back((now, Vec::new()));
        }
        if let Some((_, piece)) = self.pieces.back_mut() {
            piece.extend_from_slice(packet);
        }
    }

    /// The last `span` of it, from a whole picture on, and how long that is.
    pub fn last(&self, span: Duration, now: Instant) -> Option<(Vec<u8>, Duration)> {
        let from = self.pieces.iter().rposition(|(began, _)| now.duration_since(*began) >= span).unwrap_or(0);
        let (began, _) = self.pieces.get(from)?;
        let parts = [&self.program, &self.map].into_iter().chain(self.pieces.iter().skip(from).map(|(_, piece)| piece));
        Some((parts.flatten().copied().collect(), now.duration_since(*began)))
    }
}

/// Which packets carry the picture (H.264), from the stream's map.
fn picture(map: &[u8]) -> Option<u16> {
    let end = (usize::from(map.get(1)? & 0x0f) << 8 | usize::from(*map.get(2)?)).saturating_sub(1);
    let mut at = 12 + (usize::from(map.get(10)? & 0x0f) << 8 | usize::from(*map.get(11)?));
    while at + 5 <= end.min(map.len()) {
        if map[at] == 0x1b {
            return Some(u16::from(map[at + 1] & 0x1f) << 8 | u16::from(map[at + 2]));
        }
        at += 5 + (usize::from(map[at + 3] & 0x0f) << 8 | usize::from(map[at + 4]));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packet(pid: u16, begins: bool, whole: bool, carries: &[u8]) -> Vec<u8> {
        let mut p = vec![0x47, (pid >> 8) as u8 | if begins { 0x40 } else { 0 }, pid as u8];
        p.extend(if whole { vec![0x30, 1, 0x40] } else { vec![0x10] });
        p.extend(carries);
        p.resize(PACKET, 0xff);
        p
    }

    fn tables() -> Vec<u8> {
        let program = packet(0, true, false, &[0, 0, 0xb0, 13, 0, 1, 0xc1, 0, 0, 0, 1, 0xe0 | 0x01, 0x20, 0, 0, 0, 0]);
        // Sound (Opus) first, then the picture.
        let map = packet(0x120, true, false, &[0, 2, 0xb0, 9 + 5 + 4 + 5 + 4, 0, 1, 0xc1, 0, 0, 0xe0 | 0x01, 0x01, 0xf0, 0, 0x06, 0xe0 | 0x01, 0x02, 0xf0, 4, 5, 2, 1, 2, 0x1b, 0xe0 | 0x01, 0x01, 0xf0, 0, 0, 0, 0, 0]);
        [program, map].concat()
    }

    #[test]
    fn the_last_minute_begins_with_a_whole_picture() {
        let (mut ring, start) = (Ring::default(), Instant::now());
        let at = |s: u64| start + Duration::from_secs(s);
        let (keep, most) = (Duration::from_secs(10), 1_000_000);
        assert!(ring.last(keep, start).is_none());
        // A whole picture every two seconds; the stream comes in odd pieces.
        for second in 0..30u64 {
            let mut stream = if second % 5 == 0 { tables() } else { Vec::new() };
            stream.extend(packet(0x101, true, second % 2 == 0, &[second as u8; 100]));
            stream.extend(packet(0x102, true, false, &[200; 100]));
            for part in stream.chunks(77) {
                ring.push(part, at(second), keep, most);
            }
        }
        let (film, long) = ring.last(Duration::from_secs(5), at(29)).expect("a film");
        assert_eq!((film.len() % PACKET, long), (0, Duration::from_secs(5)));
        assert_eq!(film[..2 * PACKET], tables()[..], "the tables stand in front");
        assert_eq!((film[2 * PACKET + 1] & 0x1f, film[2 * PACKET + 2], film[2 * PACKET + 6]), (1, 1, 24), "then the whole picture of second 24");
        // Older than ten seconds is gone, but for the piece that reaches into them.
        let (_, long) = ring.last(Duration::from_secs(60), at(29)).expect("all of it");
        assert_eq!(long, Duration::from_secs(11));
        // And never more than so much.
        ring.push(&packet(0x101, true, true, &[1]), at(30), keep, 5 * PACKET);
        assert!(ring.bytes() <= 5 * PACKET, "{}", ring.bytes());
    }

    #[test]
    fn a_broken_stream_breaks_nothing() {
        let mut ring = Ring::default();
        for broken in [vec![0xff; 3 * PACKET], packet(0, true, false, &[250]), packet(0x120, true, false, &[0, 2, 0xb0, 0]), [vec![0x47, 0x40, 0, 0x30, 255], vec![0; 183]].concat()] {
            ring.push(&tables(), Instant::now(), Duration::from_secs(5), 1000);
            ring.push(&broken, Instant::now(), Duration::from_secs(5), 1000);
        }
    }
}
