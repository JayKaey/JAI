//! Songs with a show of their own in the party lyrics: what each line is shown in, by the part of
//! the song it stands in, the colours of the whole song, and what stands behind its words. Nothing
//! of a song's words is kept here: the part a line stands in is read from the song itself (its
//! chorus is what comes again). A show stands in for the styles in turn (`party_style` ""): a
//! style or colours Sir chose himself are his.

use crate::lyric_source::{Line, Lyrics};
use crate::party_styles::{hurried, sung_lines, Air, Backdrop, Kind, Look, Place, Score, Type, CALM};

/// What a line is shown in: a style, and where in the world of blocks (`Kind::World`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot(pub Kind, pub Option<Place>);

/// A song's own show: which song (its title and words of its artist, as `squash` leaves them), its
/// colours, what the lines of its verses and of its chorus are shown in (the first, the second, …
/// of each, then round again), its last line, what stands behind all of it, and where the world
/// of blocks is while nothing is sung.
pub struct Show {
    pub title: &'static str,
    pub artist: &'static str,
    pub look: Option<Look>,
    pub verse: &'static [Shot],
    pub chorus: &'static [Shot],
    pub last: Option<Shot>,
    pub backdrop: Option<Backdrop>,
    pub between: Option<Place>,
}

const fn world(place: Place) -> Shot {
    Shot(Kind::World, Some(place))
}

const fn style(kind: Kind) -> Shot {
    Shot(kind, None)
}

/// Every show: Fairy in the world of blocks, after the owner's video (2026-12-17), and five rock
/// songs.
pub const SHOWS: [Show; 6] = [
    Show {
        title: "fairy",
        artist: "johnmichaelhowell",
        look: None,
        // (The chorus is the video's shots, line by line; the verses tell the tale round it, the
        // one after the chorus what came later; the last line is the video's own.)
        verse: &[world(Place::Wander), world(Place::Sight), world(Place::Design), world(Place::Dream), world(Place::Charm), world(Place::Magic)],
        chorus: &[
            world(Place::Higher),
            world(Place::Fall),
            world(Place::Fairy),
            world(Place::Book),
            world(Place::Spell),
            world(Place::Daring),
            world(Place::Took),
            world(Place::Real),
            // (Its tag is sung twice after the first chorus, three times after the second.)
            world(Place::Hum),
            world(Place::Hum),
            world(Place::Hum),
        ],
        last: Some(world(Place::Real)),
        backdrop: None,
        between: Some(Place::Real),
    },
    Show {
        title: "highwaytohell",
        artist: "acdc",
        look: Some(FIRE),
        verse: &[style(Kind::Forge), style(Kind::Stomp), style(Kind::Forge), style(Kind::Slant)],
        chorus: &[style(Kind::Forge)],
        last: Some(style(Kind::Forge)),
        backdrop: Some(Backdrop::Inferno),
        between: None,
    },
    Show {
        title: "backinblack",
        artist: "acdc",
        look: Some(BLACK_GOLD),
        verse: &[style(Kind::Vinyl), style(Kind::Hinge), style(Kind::Vinyl), style(Kind::Iris)],
        chorus: &[style(Kind::Vinyl)],
        last: Some(style(Kind::Vinyl)),
        backdrop: Some(Backdrop::Record),
        between: None,
    },
    Show {
        title: "paintitblack",
        artist: "rollingstones",
        look: Some(PAINTED),
        verse: &[style(Kind::Brushwork), style(Kind::Ribbons), style(Kind::Brushwork), style(Kind::Glide)],
        chorus: &[style(Kind::Brushwork)],
        last: Some(style(Kind::Brushwork)),
        backdrop: Some(Backdrop::Paint),
        between: None,
    },
    Show {
        title: "babyonemoretime",
        artist: "tenaciousd",
        look: Some(PINK_ROCK),
        verse: &[style(Kind::Pow), style(Kind::Stickers), style(Kind::Pow), style(Kind::Echo)],
        chorus: &[style(Kind::Pow)],
        last: Some(style(Kind::Pow)),
        backdrop: Some(Backdrop::Stage),
        between: None,
    },
    Show {
        title: "aceofspades",
        artist: "motorhead",
        look: Some(CARDS),
        verse: &[style(Kind::Deal), style(Kind::Slant), style(Kind::Deal), style(Kind::Poster)],
        chorus: &[style(Kind::Deal)],
        last: Some(style(Kind::Deal)),
        backdrop: Some(Backdrop::Table),
        between: None,
    },
];

/// Fire: yellow-hot words, red ones gone by, on embers.
const FIRE: Look = Look {
    sung: [0xFF, 0xD2, 0x3C],
    past: [0xE0, 0x3A, 0x10],
    next: [0xB0, 0x30, 0x10],
    mark: [0xFF, 0x7A, 0x10],
    on_mark: [0x1A, 0x04, 0x00],
    depth: [0xC8, 0x2A, 0x08],
    glow: [[0xFF, 0x5A, 0x10], [0xD0, 0x20, 0x08], [0xFF, 0xA0, 0x20]],
    ground: [0x12, 0x04, 0x02],
    air: Air::Grain,
    letters: Type::Heavy,
};
/// Gold on black, grey gone by.
const BLACK_GOLD: Look = Look {
    sung: [0xFF, 0xC4, 0x2E],
    past: [0x9A, 0x96, 0x8E],
    next: [0x6E, 0x6A, 0x60],
    mark: [0xE8, 0xB0, 0x30],
    on_mark: [0x0A, 0x08, 0x04],
    depth: [0x8A, 0x62, 0x14],
    glow: [[0xB8, 0x8A, 0x24], [0x5A, 0x46, 0x18], [0xE0, 0xB0, 0x40]],
    ground: [0x05, 0x05, 0x05],
    air: Air::Edge,
    letters: Type::Wide,
};
/// White on black, the red of a door.
const PAINTED: Look = Look {
    sung: [0xF4, 0xF0, 0xEA],
    past: [0xD0, 0x1C, 0x22],
    next: [0x7A, 0x16, 0x1A],
    mark: [0xD0, 0x1C, 0x22],
    on_mark: [0xFA, 0xF6, 0xF0],
    depth: [0x5A, 0x0C, 0x10],
    glow: [[0xB0, 0x10, 0x18], [0x40, 0x40, 0x44], [0x80, 0x10, 0x18]],
    ground: [0x04, 0x04, 0x05],
    air: Air::Grain,
    letters: Type::Bold,
};
/// Hot pink and white under stage lights.
const PINK_ROCK: Look = Look {
    sung: [0xFF, 0x3C, 0xB4],
    past: [0xF2, 0xEE, 0xF6],
    next: [0x8C, 0x8A, 0x96],
    mark: [0xFF, 0x3C, 0xB4],
    on_mark: [0x14, 0x02, 0x0E],
    depth: [0x7A, 0x1E, 0xC8],
    glow: [[0xFF, 0x2E, 0xA8], [0x8A, 0x2A, 0xE0], [0xFF, 0x8A, 0xD0]],
    ground: [0x08, 0x02, 0x08],
    air: Air::Edge,
    letters: Type::Heavy,
};
/// A card's white and red, the gold of a chip, the green of the table.
const CARDS: Look = Look {
    sung: [0xF6, 0xF2, 0xE6],
    past: [0xD8, 0x12, 0x1E],
    next: [0x8A, 0x10, 0x16],
    mark: [0xE8, 0xC2, 0x5A],
    on_mark: [0x08, 0x08, 0x08],
    depth: [0x2A, 0x6A, 0x3C],
    glow: [[0xC0, 0x10, 0x18], [0x1E, 0x5A, 0x30], [0xE0, 0xC0, 0x60]],
    ground: [0x03, 0x06, 0x04],
    air: Air::Grain,
    letters: Type::Heavy,
};

/// Lower case letters and figures alone, the marks on a few letters taken off.
fn squash(text: &str) -> String {
    text.to_lowercase().chars().map(|c| match c {
        'ä' | 'á' | 'à' | 'â' => 'a',
        'ö' | 'ó' | 'ò' | 'ô' | 'ø' => 'o',
        'ü' | 'ú' | 'ù' | 'û' => 'u',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        other => other,
    }).filter(char::is_ascii_alphanumeric).collect()
}

/// The show of this song, if it has one: its title without what follows it (" - Remaster",
/// "(from …)", "[Live]"), its artist holding the show's.
pub fn of(title: &str, artist: &str) -> Option<&'static Show> {
    let title = squash(title.split(" - ").next().unwrap_or(title).split(['(', '[']).next().unwrap_or(title));
    let artist = squash(artist);
    SHOWS.iter().find(|show| show.title == title && artist.contains(show.artist))
}

/// Each sung line's part: whether it stands in the chorus, and which of its part it is (in the
/// chorus, which line of the chorus as it was first sung; in a verse, counted from its start).
fn parts(lines: &[&Line]) -> Vec<(bool, usize)> {
    let said: Vec<String> = lines.iter().map(|l| squash(&l.text)).collect();
    let again: Vec<bool> = said.iter().map(|s| !s.is_empty() && said.iter().filter(|o| *o == s).count() > 1).collect();
    let at = |i: Option<usize>| i.and_then(|i| again.get(i)).copied().unwrap_or(false);
    // (A line that comes again beside another that does is the chorus, and so is one between two
    // of it; one alone that comes again is not.)
    let chorus: Vec<bool> = (0..lines.len()).map(|i| (again[i] && (at(i.checked_sub(1)) || at(Some(i + 1)))) || (at(i.checked_sub(1)) && at(Some(i + 1)))).collect();
    let first: Vec<usize> = (0..lines.len()).skip_while(|i| !chorus[*i]).take_while(|i| chorus[*i]).collect();
    let (mut out, mut run) = (Vec::new(), 0);
    for i in 0..lines.len() {
        run = if i > 0 && chorus[i] == chorus[i - 1] { run + 1 } else { 0 };
        if !chorus[i] {
            out.push((false, run));
            continue;
        }
        // (The same words right after themselves are the next line of the chorus.)
        let streak = (0..i).rev().take_while(|j| said[*j] == said[i]).count();
        out.push((true, first.iter().position(|j| said[*j] == said[i]).map_or(run, |k| k + streak)));
    }
    out
}

/// Shows `score` (the song `lyrics`) as `show` has it.
pub fn stage(score: &mut Score, lyrics: &Lyrics, show: &Show) {
    let lines = sung_lines(lyrics);
    let parts = parts(&lines);
    let shot = |line: usize| -> Shot {
        let (chorus, k) = parts[line];
        let list = if chorus && !show.chorus.is_empty() || show.verse.is_empty() { show.chorus } else { show.verse };
        show.last.filter(|_| line + 1 == lines.len()).or_else(|| list.get(k % list.len().max(1)).copied()).unwrap_or(Shot(Kind::Reel, None))
    };
    // (Words sung quickly get a style in which each can still be read.)
    const STEADY: [Kind; 4] = [Kind::Slant, Kind::Flex, Kind::Hinge, Kind::Poster];
    for p in &mut score.phrases {
        let Shot(mut kind, place) = shot(p.line);
        let starts: Vec<f32> = score.words[p.first..p.first + p.n].iter().map(|w| w.from).collect();
        if kind != Kind::World && !CALM.contains(&kind) && hurried(&starts) {
            kind = STEADY[p.line % STEADY.len()];
        }
        (p.kind, p.place, p.letters, p.swapped) = (kind, place, None, false);
    }
    (score.backdrop, score.between) = (show.backdrop, show.between);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::party_styles::score;

    /// A song of these lines, one every four seconds, its own words made up.
    fn song(lines: &[&str]) -> Lyrics {
        Lyrics { lines: lines.iter().enumerate().map(|(i, text)| Line { at: 2.0 + 4.0 * i as f32, text: text.to_string(), words: Vec::new() }).collect(), source: "test".into(), placed: true }
    }

    const VERSE: [&str; 3] = ["the lantern sways above the gate", "a river hums beneath the stones", "we count the windows one by one"];
    const CHORUS: [&str; 3] = ["oh paper moon", "hold the silver line", "and never let it go"];

    #[test]
    fn a_show_is_found_by_its_title_and_artist() {
        assert_eq!(of("Fairy", "John Michael Howell").map(|s| s.title), Some("fairy"));
        assert_eq!(of("Highway to Hell", "AC/DC").map(|s| s.title), Some("highwaytohell"));
        assert_eq!(of("...Baby One More Time (from Kung Fu Panda 4)", "Tenacious D").map(|s| s.title), Some("babyonemoretime"));
        assert_eq!(of("Paint It, Black", "The Rolling Stones").map(|s| s.title), Some("paintitblack"));
        assert_eq!(of("Ace of Spades", "Motörhead").map(|s| s.title), Some("aceofspades"));
        assert_eq!(of("Back In Black - Remastered", "AC/DC").map(|s| s.title), Some("backinblack"));
        // (Another singer's song of the same name, and another song of the same singer, have none.)
        assert!(of("...Baby One More Time", "Britney Spears").is_none());
        assert!(of("Fairytale", "John Michael Howell").is_none());
        assert!(of("", "").is_none());
    }

    #[test]
    fn the_chorus_is_what_comes_again_and_its_lines_keep_their_places() {
        let mut lines: Vec<&str> = VERSE.to_vec();
        lines.extend(CHORUS);
        lines.extend(["the second verse begins", "with other words"]);
        lines.extend(CHORUS);
        lines.push(CHORUS[2]);
        let lyrics = song(&lines);
        let found = parts(&sung_lines(&lyrics));
        let chorus: Vec<bool> = found.iter().map(|p| p.0).collect();
        assert_eq!(chorus, [false, false, false, true, true, true, false, false, true, true, true, true]);
        assert_eq!(found[8..12].iter().map(|p| p.1).collect::<Vec<_>>(), vec![0, 1, 2, 3], "the same words again are the next line");
        assert_eq!((found[2], found[6]), ((false, 2), (false, 0)), "a verse is counted from its start");
        // (Verses alone, never sung again, are counted from their start.)
        let alone = song(&["one small light", "two small lights", "three small lights"]);
        assert_eq!(parts(&sung_lines(&alone)), vec![(false, 0), (false, 1), (false, 2)]);
        assert!(parts(&[]).is_empty());
    }

    #[test]
    fn fairy_is_the_videos_film_line_by_line() {
        let mut lines: Vec<&str> = VERSE.to_vec();
        lines.extend(CHORUS);
        lines.extend(CHORUS);
        let lyrics = song(&lines);
        let show = of("Fairy", "John Michael Howell").unwrap();
        let mut s = score(&lyrics, &Kind::turns(""), 1);
        stage(&mut s, &lyrics, show);
        assert!(s.phrases.iter().all(|p| p.kind == Kind::World && p.place.is_some()), "every line in the world of blocks");
        let place = |line: usize| s.phrases.iter().find(|p| p.line == line).and_then(|p| p.place);
        assert_eq!((place(0), place(3), place(4)), (Some(Place::Wander), Some(Place::Higher), Some(Place::Fall)));
        assert_eq!(place(6), Some(Place::Higher), "the chorus again begins where it began");
        assert_eq!(place(8), Some(Place::Real), "the song's last line");
        assert_eq!(s.between, Some(Place::Real));
        assert_eq!((Place::Wander.later(), Place::Fall.later()), (Place::Years, Place::Fall), "a later verse tells what came later");
        // (A chorus of ten lines whose tag comes twice, then the chorus with its tag three times.)
        let chorus = ["oh paper moon", "hold the silver line", "and never let it go", "the river knows", "the lantern sways", "we count the stars", "a bell above", "the stones remember", "only a dream", "only a dream"];
        let mut lines: Vec<&str> = VERSE.to_vec();
        lines.extend(chorus);
        lines.extend(["the lamp burns low", "a road runs on", "the fire is warm"]);
        lines.extend(chorus);
        lines.extend(["only a dream", "and the gate is open"]);
        let lyrics = song(&lines);
        let mut s = score(&lyrics, &Kind::turns(""), 1);
        stage(&mut s, &lyrics, show);
        let place = |line: usize| s.phrases.iter().find(|p| p.line == line).and_then(|p| p.place);
        assert!([11, 12, 24, 25, 26].iter().all(|l| place(*l) == Some(Place::Hum)), "every time the tag is sung: {:?}", (0..28).map(place).collect::<Vec<_>>());
        assert_eq!((place(16), place(27)), (Some(Place::Higher), Some(Place::Real)));
    }

    #[test]
    fn a_rock_show_keeps_quick_words_readable_and_its_backdrop() {
        let mut lyrics = song(&["the engine roars along the line", "and every wheel is turning", "the engine roars along the line", "and every wheel is turning"]);
        // (The second line rapped: a word every tenth of a second.)
        lyrics.lines[1].words = (0..5).map(|w| (6.0 + 0.1 * w as f32, 6.1 + 0.1 * w as f32)).collect();
        let show = of("Highway to Hell", "AC/DC").unwrap();
        let mut s = score(&lyrics, &Kind::turns(""), 1);
        stage(&mut s, &lyrics, show);
        assert_eq!(s.backdrop, Some(Backdrop::Inferno));
        assert!(s.phrases.iter().filter(|p| p.line == 1).all(|p| CALM.contains(&p.kind)), "{:?}", s.phrases);
        assert!(s.phrases.iter().all(|p| p.place.is_none() && p.letters.is_none()));
    }
}
