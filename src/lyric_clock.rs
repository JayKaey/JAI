//! The clock the lyrics run on: steady, his own, and set by what the player says.
//!
//! Players tell their place in steps (Sonora once a second: the lyrics stood anywhere up to a
//! second behind by it, Sir's PC 2026-12-16), so only the moment the place moves says where the
//! song is. The middle of the last few such moments is taken: a small error is leaned out, a
//! jump is taken at once, and a pause stands still.

use std::collections::VecDeque;
use std::time::Instant;

/// An error up to this (s) is leaned out; a larger one is a jump: a seek, or the first step heard.
const SNAP: f64 = 0.25;
/// How fast it leans (s a second): under 1, so a song never runs backwards.
const LEAN: f64 = 0.5;
/// How many of the last moves count.
const MOVES: usize = 5;
/// A player that has moved before and not for this long (s) is loading: the song stands still.
const STALL: f64 = 3.0;
/// A place told in a pause may be a step old: one further off than this (s) is a seek.
const STEP: f64 = 1.2;

/// What the player said, and when.
#[derive(Clone, Copy, Debug)]
pub struct Told {
    pub position: Option<f32>,
    pub playing: bool,
    pub rate: f32,
    pub read: Instant,
}

pub struct Clock {
    origin: Instant,
    song: String,
    running: bool,
    rate: f64,
    /// Song time less clock time (s): as the player has it, and as it is shown.
    offset: f64,
    shown: f64,
    /// Where the song stands while it does not run (s).
    held: f64,
    /// The last place told, since when, and whether this player moves it at all.
    said: (f32, f64),
    moves: bool,
    /// When the player was last asked, and whether its place had not moved then.
    heard: (f64, bool),
    /// The offsets of the last moves.
    last: VecDeque<f64>,
    asked: f64,
}

impl Clock {
    pub fn new(origin: Instant) -> Self {
        Clock { origin, song: String::new(), running: false, rate: 1.0, offset: 0.0, shown: 0.0, held: 0.0, said: (0.0, 0.0), moves: false, heard: (0.0, false), last: VecDeque::new(), asked: 0.0 }
    }

    /// Takes the player's word for where `song` is.
    pub fn hear(&mut self, song: &str, told: Told) {
        let t = self.time(told.read);
        let rate = f64::from(told.rate);
        if song != self.song {
            let position = told.position.unwrap_or(0.0);
            self.song = song.to_string();
            (self.running, self.rate) = (told.playing, rate);
            (self.said, self.moves, self.heard) = ((position, t), false, (t, false));
            return self.jump(f64::from(position), t);
        }
        // A player can omit its timeline on pause or resume. Follow the transport even then.
        let position = told.position.unwrap_or(self.said.0);
        let place = f64::from(position);
        let moved = position != self.said.0;
        // (A place that stood still at the last look moved between that look and this one.)
        let since = if moved && self.heard.1 { (self.heard.0 + t) / 2.0 } else { t };
        self.heard = (t, !moved && self.running && told.playing && told.position.is_some());
        if moved || !told.playing {
            self.said = (position, t);
            self.moves |= moved;
        }
        let stalled = told.position.is_some() && self.moves && t - self.said.1 > STALL;
        if !told.playing || stalled {
            // The first paused report can be a whole tick old. Once held, a fresh position
            // follows a short seek too, ignoring small corrections and a permanent zero.
            let seek = if !self.running && moved { SNAP } else { STEP };
            if self.running {
                self.held = if stalled { place } else { self.place(t) };
                self.running = false;
            }
            if told.position.is_some() && (self.moves || position > 0.0) && (place - self.held).abs() > seek {
                self.held = place;
            }
            return;
        }
        if !self.running || rate != self.rate {
            let from = self.place(t);
            (self.running, self.rate) = (true, rate);
            self.jump(from, t);
        }
        if !moved {
            return;
        }
        let offset = place - self.rate * since;
        if (offset - self.offset).abs() > SNAP {
            return self.jump(place, since);
        }
        self.last.push_back(offset);
        if self.last.len() > MOVES {
            self.last.pop_front();
        }
        let mut sorted: Vec<f64> = self.last.iter().copied().collect();
        sorted.sort_by(f64::total_cmp);
        // (Without the two furthest out: the one told right after a seek is ahead of the sound.)
        let kept = if sorted.len() > 2 { &sorted[1..sorted.len() - 1] } else { &sorted[..] };
        self.offset = kept.iter().sum::<f64>() / kept.len() as f64;
    }

    /// Where the song is at `now` (s).
    pub fn now(&mut self, now: Instant) -> f32 {
        let t = self.time(now);
        let most = LEAN * (t - self.asked).max(0.0);
        self.asked = t;
        if !self.running {
            return self.held as f32;
        }
        let error = self.offset - self.shown;
        self.shown += if error.abs() > SNAP { error } else { error.clamp(-most, most) };
        self.place(t) as f32
    }

    pub fn running(&self) -> bool {
        self.running
    }

    /// The place the player last told (s).
    pub fn told(&self) -> f32 {
        self.said.0
    }

    /// How far the clock still is off the player (s; more: behind it).
    pub fn error(&self) -> f32 {
        (self.offset - self.shown) as f32
    }

    fn time(&self, at: Instant) -> f64 {
        at.saturating_duration_since(self.origin).as_secs_f64()
    }

    fn place(&self, t: f64) -> f64 {
        if self.running { self.shown + self.rate * t } else { self.held }.max(0.0)
    }

    fn jump(&mut self, place: f64, t: f64) {
        self.offset = place - self.rate * t;
        (self.shown, self.held) = (self.offset, place);
        self.last.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// Runs the clock from `from` to `to` (ms), the player asked every 40 ms and the clock looked
    /// at about 180 times a second; `told` is what the player says, `seen` gets each look.
    fn run(clock: &mut Clock, from: u64, to: u64, told: impl Fn(u64) -> (f64, bool), mut seen: impl FnMut(u64, f64)) {
        let origin = clock.origin;
        for ms in from..to {
            let at = origin + Duration::from_millis(ms);
            if ms % 40 == 0 {
                let (position, playing) = told(ms);
                clock.hear("song", Told { position: Some(position as f32), playing, rate: 1.0, read: at });
            }
            if ms % 6 == 0 {
                seen(ms, f64::from(clock.now(at)));
            }
        }
    }

    /// The last whole second's place (its moves 317 ms after each), 21 ms off either way: Sonora.
    fn stepped(ms: u64, truth: impl Fn(u64) -> f64) -> f64 {
        let move_ = (ms + 683) / 1000;
        truth((move_ * 1000).saturating_sub(683)) + if move_ % 2 == 0 { 0.021 } else { -0.021 }
    }

    #[test]
    fn a_player_that_steps_once_a_second_is_kept_to_thirty_milliseconds() {
        let mut clock = Clock::new(Instant::now());
        let truth = |ms: u64| 30.0 + ms as f64 / 1000.0;
        // (Started in the middle of a step: the first answer is 0.6 s old.)
        let told = |ms: u64| (if ms < 317 { 29.4 } else { stepped(ms, truth) }, true);
        let (mut worst, mut before) = (0.0_f64, 0.0);
        run(&mut clock, 0, 60_000, told, |ms, place| {
            assert!(place >= before, "never backwards, at {ms} ms: {before} to {place}");
            before = place;
            if ms > 400 {
                worst = worst.max((place - truth(ms)).abs());
            }
        });
        assert!(worst < 0.045, "{worst}");
        let mut later = 0.0_f64;
        run(&mut clock, 60_000, 90_000, told, |ms, place| later = later.max((place - truth(ms)).abs()));
        assert!(later < 0.03, "{later}");
    }

    #[test]
    fn a_seek_is_followed_at_once_and_a_pause_stands_still() {
        let mut clock = Clock::new(Instant::now());
        // Plays from 100 s, jumps to 20 s at 5 s, pauses at 8.2 s, goes on at 12 s.
        let truth = |ms: u64| match ms {
            0..5000 => 100.0 + ms as f64 / 1000.0,
            5000..8200 => 15.0 + ms as f64 / 1000.0,
            8200..12_000 => 23.2,
            _ => 11.2 + ms as f64 / 1000.0,
        };
        let told = |ms: u64| (if (5000..5317).contains(&ms) { 20.0 } else { stepped(ms, truth) }, !(8200..12_000).contains(&ms));
        let mut paused = Vec::new();
        run(&mut clock, 0, 20_000, told, |ms, place| {
            if (1000..5000).contains(&ms) || (5040..8200).contains(&ms) || ms > 12_040 {
                assert!((place - truth(ms)).abs() < 0.07, "at {ms} ms: {place}, not {}", truth(ms));
            }
            if (8240..12_000).contains(&ms) {
                paused.push(place);
            }
        });
        assert!(paused.iter().all(|p| *p == paused[0]) && (paused[0] - 23.2).abs() < 0.07, "{:?}", paused[0]);
    }

    #[test]
    fn a_small_error_is_leaned_out_and_a_new_song_begins_at_its_place() {
        let mut clock = Clock::new(Instant::now());
        // A player that tells its place exactly, 180 ms further back from 2 s on.
        let told = |ms: u64| (50.0 + ms as f64 / 1000.0 - if ms >= 2000 { 0.18 } else { 0.0 }, true);
        let mut before = 0.0;
        run(&mut clock, 0, 4000, told, |ms, place| {
            assert!(place >= before, "never backwards, at {ms} ms");
            before = place;
            if ms < 2000 || ms > 2500 {
                assert!((place - told(ms).0).abs() < 0.01, "at {ms} ms: {place}");
            }
        });
        let at = clock.origin + Duration::from_millis(4000);
        clock.hear("another", Told { position: Some(0.5), playing: true, rate: 1.0, read: at });
        assert!((clock.now(at + Duration::from_millis(100)) - 0.6).abs() < 0.001);
    }

    #[test]
    fn a_pause_without_a_timeline_and_seeks_while_held() {
        let start = Instant::now();
        let mut clock = Clock::new(start);
        let mut check = |song, sec, position, playing, expected: f32| {
            let read = start + Duration::from_secs(sec);
            clock.hear(song, Told { position, playing, rate: 1.0, read });
            assert_eq!(clock.running(), playing);
            assert!((clock.now(read) - expected).abs() < 0.001, "at {sec}");
        };
        check("one", 0, Some(21.0), true, 21.0);
        check("one", 3, None, false, 24.0);
        check("one", 20, None, false, 24.0);
        check("one", 21, Some(24.02), false, 24.0);
        check("one", 22, Some(25.0), false, 25.0);
        check("one", 25, Some(9.0), false, 9.0);
        check("one", 26, None, true, 9.0);
        check("one", 27, Some(10.0), true, 10.0);
        check("two", 28, Some(0.0), true, 0.0);
        check("two", 35, Some(0.0), false, 7.0);
        check("two", 90, Some(0.0), false, 7.0);
        check("three", 95, Some(5.0), false, 5.0);
    }

    #[test]
    fn a_player_that_never_tells_its_place_runs_and_one_that_loads_waits() {
        let mut clock = Clock::new(Instant::now());
        let mut at_end = 0.0;
        run(&mut clock, 0, 10_000, |_| (0.0, true), |_, place| at_end = place);
        assert!((at_end - 10.0).abs() < 0.05, "{at_end}");
        let mut clock = Clock::new(Instant::now());
        run(&mut clock, 0, 20_000, |ms| (ms.min(5000) as f64 / 1000.0, true), |_, place| at_end = place);
        assert!((at_end - 5.0).abs() < 0.05, "{at_end}");
    }
}
