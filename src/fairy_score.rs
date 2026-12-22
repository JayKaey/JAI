//! Word entrances in milliseconds for the studio recording, including the split hums.
//! No words are bundled. All lettering comes from the current player's lyric sheet.

use crate::party_styles::Score;

pub(super) const END: f32 = 183.110;
const ONSETS: [&[u32]; 34] = [
    &[3680, 4215, 5151, 5501, 5717, 7073, 7474, 7775, 8417, 8609, 8976, 9695, 9711],
    &[11250, 11333, 11432, 11583, 13019, 13672, 16412, 16545, 16946],
    &[18950, 20414, 21216, 23222, 23757, 24158, 24307, 25361],
    &[26570, 27856, 28324, 28523, 29126, 29557, 30443, 30527, 31382],
    &[33520, 34021, 34772, 35341, 35809, 36059, 36359],
    &[37310, 37561, 37945, 38813, 39433],
    &[41110, 41628, 42364, 43516, 43699],
    &[45040, 45676, 45943, 46844, 47745],
    &[48560, 49311, 50412, 51652, 53523, 54008, 54726, 54926],
    &[57220, 58086, 59156, 59389, 59504, 59545],
    &[60120, 60504, 60754, 60954, 61824, 62426, 63027],
    &[65930, 66029, 66297, 66733, 68519, 69172, 70023, 70454, 71058, 71374],
    &[72610, 73010, 73278, 73561, 74012, 74514, 74664, 75605, 75784, 75938, 76084],
    &[77470, 78039, 78422, 78524, 80977, 81331, 81714, 82216],
    &[82620, 83156, 83874, 84208],
    &[86230, 87131, 87632, 88234],
    &[89930, 90648, 91015, 91684, 92269, 92402],
    &[93880, 94466, 95518, 95818],
    &[97650, 98368, 98802, 99621, 99922, 100657, 101391, 101525, 104013],
    &[104690, 105008, 105040, 105828, 106178, 106446, 106862],
    &[108340, 108657, 108941, 109676, 110011, 110530],
    &[112390, 112875, 113544, 114278, 114579],
    &[115970, 116354, 116488, 117525, 118542],
    &[119480, 120265, 121283, 122807, 124276, 124829, 125463, 125915],
    &[128080, 128666, 129599, 129866, 130134, 130268],
    &[131000, 131353, 131518, 131703, 132772, 133189, 133875],
    &[136830, 136931, 137317, 138101, 139620, 140054, 140522, 140806, 141339, 141642],
    &[143570, 143903, 144371, 144773, 145140, 145473, 145608, 146561, 147011, 147278, 147478],
    &[148260, 148728, 148879, 149347, 151733, 152016, 152417, 152784],
    &[153360, 155032, 155683, 156234],
    &[156910, 157695, 158296, 159265],
    &[160640, 161793, 162443, 163580],
    &[166520, 166670, 166906, 167256, 167590, 167908, 168073, 169127, 169460, 169678, 169862],
    &[171370, 171906, 172307, 172691, 175395, 175829, 176180, 176548],
];

pub(super) fn beat(line: usize, word: usize) -> f32 {
    ONSETS[line][word] as f32 * 0.001
}

pub struct Song {
    pub(super) studio: bool,
    rows: [Vec<String>; 34],
    // A different song explicitly shown in Block World keeps its own phrase lengths.
    pub(super) other: Vec<(f32, f32, String)>,
}

impl Song {
    pub fn of(score: &Score) -> Self {
        let mut song = Self { studio: score.film, rows: std::array::from_fn(|_| Vec::new()), other: Vec::new() };
        if !score.film {
            for p in &score.phrases {
                let text = score.words[p.first..p.first + p.n].iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
                song.other.push((p.from, p.until, text));
            }
            return song;
        }
        // Some providers split the chorus on different lines. Assign groups by their
        // time as well as by index, then put each syllable back on its musical beat.
        let by_index = score.phrases.last().is_some_and(|p| p.line + 1 == ONSETS.len());
        for p in &score.phrases {
            for w in &score.words[p.first..p.first + p.n] {
                let i = if by_index { p.line.min(33) } else { ONSETS.partition_point(|line| line[0] as f32 * 0.001 <= w.from + 0.33).saturating_sub(1) };
                let time = w.from + 0.05;
                let mut row = i;
                let mut text = w.text.trim_matches(|c: char| !c.is_alphanumeric());
                // A joined hum on the printed page is two separate attacks in the audio.
                if matches!(row, 14 | 15 | 29..=31) {
                    song.rows[row].extend(text.split(['-', '‑', '–']).filter(|s| !s.is_empty()).map(str::to_owned));
                    continue;
                }
                if !by_index && song.rows[row].len() >= ONSETS[row].len() && row < 33 && time > beat(row + 1, 0) - 0.8 {
                    row += 1;
                }
                // Restore an opening apostrophe when present, preserving the sheet's spelling.
                if w.text.starts_with(['\'', '’']) {
                    text = w.text.trim_end_matches(|c: char| !c.is_alphanumeric());
                }
                if !text.is_empty() {
                    song.rows[row].push(text.to_owned());
                }
            }
        }
        song
    }

    pub(super) fn word(&self, line: usize, k: usize) -> &str {
        self.rows[line].get(k).map_or("", String::as_str)
    }

    pub(super) fn phrase(&self, line: usize, from: usize, to: usize) -> String {
        self.rows[line].iter().take(to).skip(from).map(String::as_str).collect::<Vec<_>>().join(" ")
    }
}

pub(super) fn count(line: usize) -> usize {
    ONSETS[line].len()
}
