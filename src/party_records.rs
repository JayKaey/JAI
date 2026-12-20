//! Arrangements for individual recordings. Each row selects a grid, face, entrance,
//! two surface passes and a third light or motif that opens up in instrumental gaps.
//! The cue range in seconds is the longest vocal rest (zero if none was identified).
//! Only the fallback without timed lyrics needs those recording-specific landmarks.
use crate::party_scenes::{look, song, Edge, Layer, Level, Paint, Song};
use crate::party_styles::{Air, Exit, Stage, Type};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion { Lift, Cut, Snap, Sweep, Glide, Drift, Fade, Press, Plain }

pub struct Record {
    pub song: Song,
    pub seconds: u16,
    pub rest: [u16; 2],
    pub motion: Motion,
}

const CITY: Paint = Paint::Skyline { horizon: 0.79, height: 0.42, seed: 13 };
const RAIN: Paint = Paint::Rain { n: 130, slant: 0.18, speed: 0.18 };
const BEAM: Paint = Paint::Beams { n: 3, from: Edge::Top, spread: 0.75, sweep: 0.035 };
const VEINS: Paint = Paint::Marble { veins: 19 };
const SCAN: Paint = Paint::Scan { gap: 0.013 };
const SLASH: Paint = Paint::Stripes { n: 5, angle: 0.62, speed: 0.0 };
const RIG: Paint = Paint::Truss { lamps: 6 };
const CROWD: Paint = Paint::Crowd { n: 29, height: 0.18 };
const FLASH: Paint = Paint::Beams { n: 2, from: Edge::Right, spread: 0.35, sweep: 0.02 };
const ARCADE: Paint = Paint::Arches { n: 5, height: 0.87 };
const GOLD: Paint = Paint::Light { at: (-0.65, -0.5), r: 1.24 };
const ROAD: Paint = Paint::Road { horizon: 0.33, speed: 0.055 };
const BLINDS: Paint = Paint::Stripes { n: 21, angle: 1.38, speed: 0.0 };
const DUST: Paint = Paint::Stars { n: 150, drift: 0.002 };
const FENCE: Paint = Paint::Fence { top: 0.26, cell: 0.13 };
const THREAD: Paint = Paint::Rules { n: 13, at: -0.9, gap: 0.15, across: false };
const RIDGE: Paint = Paint::Ridge { horizon: 0.88, height: 0.42, rough: 0.9, speed: 0.003, rows: 3 };
const CASTLE: Paint = Paint::Castle { horizon: 0.83, height: 0.68, seed: 5 };
const RAYS: Paint = Paint::Rays { at: (0.62, -0.63), n: 14, turn: 0.003 };
const MIST: Paint = Paint::Fog { n: 6, y: 0.38, size: 0.78, speed: 0.018 };
const SATIN: Paint = Paint::Ribbons { n: 3, y: -0.45, waves: 0.82, speed: 0.06 };
const KEYS: Paint = Paint::Stripes { n: 36, angle: 0.0, speed: 0.0 };
const PAPER: Paint = Paint::Rules { n: 21, at: -0.9, gap: 0.09, across: true };
const DOTS: Paint = Paint::Dots { size: 0.06 };
const SMOKE: Paint = Paint::Fog { n: 8, y: -0.57, size: 0.54, speed: 0.012 };
const WEDGE: Paint = Paint::Wedge { n: 4, at: (0.91, 0.9) };
const WATER: Paint = Paint::Ribbons { n: 6, y: 0.65, waves: 1.55, speed: 0.095 };
const STARS: Paint = Paint::Stars { n: 340, drift: 0.001 };

const BASE: Level = Level { intro: 0.88, verse: 0.63, build: 0.72, chorus: 0.85, solo: 0.95, outro: 0.6 };
const LIFT: Level = Level { intro: 0.38, verse: 0.26, build: 0.53, chorus: 0.92, solo: 0.6, outro: 0.18 };
const OPEN: Level = Level { intro: 0.8, verse: 0.12, build: 0.24, chorus: 0.38, solo: 1.0, outro: 0.72 };

macro_rules! record {
    ($title:literal, $artist:literal, $seconds:literal, $rest:expr, $stage:ident, $face:ident, $motion:ident, $base:ident, $lift:ident, $open:ident, $a:literal, $b:literal) => {
        Record {
            seconds: $seconds, rest: $rest, motion: Motion::$motion,
            song: song($title, $artist,
                look(0xFFF9EE, 0xD6D4CF, 0xA9A9AE, $a, 0x0C0D10, 0x0C0D10, [$a, $b, $a], 0x08080B, Air::Grain, Type::$face),
                &[], &[], Stage::$stage, Exit::Fade, &[
                    Layer { paint: $base, colours: [$b, $a], level: BASE },
                    Layer { paint: $lift, colours: [$a, $b], level: LIFT },
                    Layer { paint: $open, colours: [$a, $b], level: OPEN },
                ]),
        }
    };
}

pub static RECORDS: &[Record] = &[
    // After-hours sax above wet rooftops
    record!("urgent", "foreigner", 271, [162, 207], Left, Narrow, Glide, CITY, RAIN, BEAM, 0xEF733B, 0x356388),
    // Acid wash over cracked chrome
    record!("toxic", "blowsight", 181, [0, 0], Right, Heavy, Cut, VEINS, SCAN, SLASH, 0xB7F751, 0x62568C),
    // Scarlet tour lights over the cheap seats
    record!("yougiveloveabadname", "bonjovi", 223, [8, 31], Low, Wide, Lift, RIG, CROWD, FLASH, 0xFF415D, 0x805438),
    // A mock society ball in burgundy stone
    record!("bigballs", "acdc", 159, [0, 0], Whole, Retro, Drift, ARCADE, VEINS, GOLD, 0xB95F74, 0xEBB665),
    // Lonely boulevard after closing
    record!("boulevardofbrokendreams", "greenday", 262, [161, 187], High, Bold, Drift, ROAD, RAIN, CITY, 0x9AA764, 0x36505E),
    // Cold chalk lines through schoolroom blinds
    record!("numb", "linkinpark", 188, [0, 0], Left, Bold, Fade, BLINDS, DUST, SCAN, 0x7992A4, 0xD4B697),
    // Steel shutters behind a police cordon
    record!("breakingthelaw", "judaspriest", 154, [100, 128], Right, Sign, Cut, FENCE, BLINDS, FLASH, 0xC74531, 0x697F99),
    // Strings descending onto a grave ridge
    record!("masterofpuppets", "metallica", 515, [213, 319], Low, Heavy, Cut, THREAD, RIDGE, ARCADE, 0xD95B39, 0x876F64),
    // High mountain pass under a burning sky
    record!("throughthefireandflames", "dragonforce", 439, [201, 364], Cinema, Serif, Glide, CASTLE, RIDGE, RAYS, 0xFF8B37, 0x427DBC),
    // Footlights climbing through stage smoke
    record!("letmeentertainyou", "robbiewilliams", 262, [216, 231], Whole, Sign, Lift, CROWD, MIST, RIG, 0xD8AD69, 0xB34F67),
    // Daylight slipping through open blinds
    record!("iwanttobreakfree", "queen", 223, [125, 152], Right, Bold, Sweep, BLINDS, SATIN, GOLD, 0xF9CE91, 0x999FC4),
    // Ivory keys under blue stage spots
    record!("holdtheline", "toto", 236, [108, 150], Left, Serif, Lift, KEYS, BEAM, SATIN, 0xEAB870, 0x487FA2),
    // Searchlights cutting a fenced skyline
    record!("seekdestroy", "metallica", 415, [192, 294], High, Narrow, Cut, CITY, FENCE, BEAM, 0xB7C4AF, 0x953C27),
    // Frosted cathedral at first light
    record!("bringmetolife", "evanescence", 236, [89, 97], Cinema, Serif, Fade, ARCADE, RAIN, MIST, 0x84BEE0, 0x444572),
    // Dog-eared school notebook and bleachers
    record!("teenagedirtbag", "wheatus", 242, [55, 71], Left, Marker, Snap, PAPER, DOTS, FENCE, 0xECB674, 0x705274),
    // Blue electric footlights in a hot club
    record!("youshookmeallnightlong", "acdc", 210, [143, 168], Low, Heavy, Lift, RIG, SMOKE, RAYS, 0x5BAAEA, 0xFFAC49),
    // Mechanical scratches on a damaged film print
    record!("closer", "nineinchnails", 373, [172, 225], Cinema, Narrow, Fade, VEINS, THREAD, SCAN, 0xAC804A, 0x814533),
    // Ink skyline with a high comic-book spotlight
    record!("whosthebatman", "patrickstump", 184, [68, 78], High, Sign, Snap, CITY, DOTS, GOLD, 0xFFD351, 0x486291),
    // Gold seams through a dusty quarry
    record!("glittergold", "barnscourtney", 176, [0, 0], Right, Serif, Lift, RIDGE, DUST, VEINS, 0xE9B451, 0x754933),
    // Silver subway blades on black
    record!("bad", "michaeljackson", 247, [147, 169], Left, Wide, Cut, BLINDS, SCAN, SLASH, 0xD5D7DF, 0xC62938),
    // Red backlight on a packed balcony
    record!("ifyouwantblood", "acdc", 277, [151, 188], High, Heavy, Lift, CROWD, RIG, MIST, 0xE53E2A, 0x713C28),
    // Floodlit wall of death and steel mesh
    record!("bigdawgs", "hanumankind", 191, [0, 0], Left, Heavy, Snap, FENCE, DUST, RIG, 0xEFAC57, 0x567782),
    // Silver choir loft in curling smoke
    record!("engel", "rammstein", 264, [163, 193], Low, Serif, Fade, ARCADE, SMOKE, THREAD, 0xB4BFD4, 0x53506E),
    // Gold light shafts inside a deep mine
    record!("sonne", "rammstein", 272, [8, 33], Whole, Heavy, Cut, RIDGE, VEINS, BEAM, 0xF2BB4D, 0x815127),
    // Distant roofs seen through torn film
    record!("somewhereibelong", "linkinpark", 214, [0, 0], Right, Bold, Drift, CITY, VEINS, MIST, 0xA8BFBD, 0x726854),
    // Torn two-colour mod sleeve
    record!("youreallygotme", "thekinks", 134, [76, 94], Left, Retro, Snap, DOTS, WEDGE, SLASH, 0xFFAD4A, 0x935034),
    // Stencilled protest broadside
    record!("americanidiot", "greenday", 176, [100, 134], Right, Narrow, Snap, PAPER, SLASH, DOTS, 0xE24B46, 0x9DA678),
    // Ironworks over a basalt ridge
    record!("ironman", "blacksabbath", 354, [188, 249], Low, Sign, Cut, BLINDS, RIDGE, SMOKE, 0xB35A33, 0x686A6C),
    // Roller press and fluorescent afterimage
    record!("theemptinessmachine", "linkinpark", 190, [0, 0], High, Wide, Glide, KEYS, SCAN, THREAD, 0xE56694, 0x45ABA3),
    // Headlights down a midnight drag strip
    record!("dragula", "robzombie", 223, [11, 30], High, Sign, Glide, ROAD, DUST, SLASH, 0xA0C650, 0x843788),
    // Silhouette behind scratched wire
    record!("monster", "skillet", 178, [0, 0], Right, Heavy, Lift, FENCE, VEINS, FLASH, 0xDA6A42, 0x657178),
    // Light from the stands across the terraces
    record!("wewillrockyou", "queen", 121, [0, 0], Whole, Heavy, Lift, CROWD, BEAM, RIG, 0xFFE1A4, 0xB87950),
    // Green freeway into the sunset skyline
    record!("paradisecity", "gunsnroses", 406, [41, 90], Low, Narrow, Glide, CITY, ROAD, RAYS, 0x6CCC99, 0xF8AF5A),
    // Racing violin strings against cold glass
    record!("faint", "linkinpark", 162, [0, 0], Right, Narrow, Glide, THREAD, RAIN, SCAN, 0xA5D4DE, 0x44708A),
    // Fractured asphalt at the skate fence
    record!("breakstuff", "limpbizkit", 167, [0, 0], Left, Sign, Snap, VEINS, FENCE, DOTS, 0xEB7135, 0x91796B),
    // Motorcade lane markings through mist
    record!("rollin", "limpbizkit", 214, [0, 0], Low, Wide, Snap, ROAD, MIST, BLINDS, 0xAECDDF, 0x406396),
    // Picket lines on a photocopied handbill
    record!("killinginthename", "rageagainstthemachine", 314, [0, 0], Left, Heavy, Cut, PAPER, FENCE, SLASH, 0xEE5134, 0xAB9276),
    // Sealed factory doors split by white light
    record!("duhast", "rammstein", 236, [59, 77], Whole, Narrow, Cut, BLINDS, THREAD, BEAM, 0xCAD8DB, 0x8E301F),
    // Neon jukebox through smoky bar glass
    record!("iloverocknroll", "joanjett", 175, [99, 108], Right, Retro, Lift, KEYS, SMOKE, WEDGE, 0xFF617A, 0x6CA9B1),
    // Surveillance scan over a rain-slick city
    record!("takealookaround", "limpbizkit", 321, [0, 0], Cinema, Wide, Glide, RAIN, CITY, SCAN, 0x6DCBC1, 0x415068),
    // Monolithic stone under raking steel light
    record!("sadbuttrue", "metallica", 325, [168, 218], Whole, Sign, Cut, VEINS, RIDGE, BLINDS, 0x969C9D, 0x4C525A),
    // Long claw scores in corroded metal
    record!("animalihavebecome", "threedaysgrace", 231, [0, 0], High, Heavy, Cut, VEINS, SLASH, THREAD, 0xC86645, 0x716853),
    // Battlefield dust over a torn standard
    record!("thetrooper", "ironmaiden", 253, [122, 203], Right, Serif, Glide, RIDGE, DUST, SLASH, 0xDE6446, 0x7E91AD),
    // Violet lake haze with a copper reflection
    record!("smokeonthewater", "deeppurple", 341, [161, 235], High, Serif, Drift, WATER, SMOKE, CITY, 0xC89BEB, 0xDD773F),
    // Reverse rain on a screened manga page
    record!("breakingthehabit", "linkinpark", 196, [0, 0], Left, Bold, Glide, DOTS, RAIN, THREAD, 0x89C2CB, 0x706784),
    // Caravan crossing bronze desert foothills
    record!("whereverimayroam", "metallica", 404, [255, 294], Cinema, Heavy, Drift, RIDGE, DUST, GOLD, 0xE3A865, 0x895A38),
    // Ribbed concrete loading dock
    record!("walk", "pantera", 315, [181, 224], Left, Narrow, Cut, BLINDS, FENCE, VEINS, 0xA7B5B8, 0x7B5639),
    // Conductor strings over a ruined opera hall
    record!("symphonyofdestruction", "megadeth", 242, [141, 171], Right, Sign, Cut, ARCADE, THREAD, VEINS, 0xC6B082, 0x98332F),
    // Moonlit ramparts emerging from fog
    record!("fearofthedark", "ironmaiden", 438, [196, 298], Cinema, Narrow, Fade, CASTLE, STARS, MIST, 0x829FC0, 0x384D72),
    // Bruised paper with bleeding seams
    record!("heartshapedbox", "nirvana", 281, [163, 183], Right, Marker, Drift, PAPER, VEINS, SMOKE, 0xB45D86, 0x9C804C),
    // Closing perspective of a steel corridor
    record!("onestepcloser", "linkinpark", 157, [0, 0], High, Narrow, Snap, THREAD, BLINDS, SLASH, 0xF08343, 0x696157),
    // Honey light on a faded family print
    record!("sweetchildomine", "gunsnroses", 356, [212, 278], Low, Serif, Sweep, PAPER, GOLD, BEAM, 0xFFC68E, 0xB98471),
    // Bleached negative of a suburban sky
    record!("blackholesun", "soundgarden", 319, [172, 206], Whole, Retro, Fade, CITY, RAYS, VEINS, 0xE59353, 0x656568),
    // Rough pavement in streaming streetlight
    record!("evenflow", "pearljam", 293, [180, 230], Left, Marker, Drift, ROAD, RAIN, MIST, 0x77A4AE, 0xD4A470),
    // Floodlit parade behind a club barricade
    record!("byob", "systemofadown", 255, [13, 21], High, Wide, Snap, FENCE, CROWD, RAYS, 0xD55444, 0xDBB875),
    // Overprinted screen dots and split ink
    record!("song2", "blur", 121, [0, 0], Whole, Bold, Snap, PAPER, DOTS, WEDGE, 0x68BCD2, 0xD9AC4D),
    // Moonlit sleepers converging uphill
    record!("crazytrain", "ozzyosbourne", 293, [163, 213], Right, Sign, Glide, ROAD, RIDGE, KEYS, 0x8B82D0, 0xC98155),
    // Venetian shadows cut across sanctuary glass
    record!("chopsuey", "systemofadown", 210, [5, 46], Left, Serif, Snap, ARCADE, BLINDS, SLASH, 0xDEAC6A, 0x99472B),
    // Candy-coloured summer stage canopy
    record!("nothinbutagoodtime", "poison", 223, [145, 169], High, Retro, Lift, RIG, WEDGE, CROWD, 0xFF77BA, 0x54CABA),
    // Grease on a scored metal press
    record!("machinehead", "bush", 256, [0, 0], Low, Bold, Cut, VEINS, KEYS, SCAN, 0xB88662, 0x4A6466),
    // Skate-zine xerox against chain link
    record!("fatlip", "sum41", 178, [0, 0], Right, Marker, Snap, FENCE, PAPER, WEDGE, 0xA3C050, 0xB06652),
    // Submerged ink and refracted blue type
    record!("comeasyouare", "nirvana", 219, [112, 152], Low, Serif, Drift, WATER, VEINS, THREAD, 0x6EBBDA, 0x315065),
    // Military diagonal ranks on newsprint
    record!("bullsonparade", "rageagainstthemachine", 229, [156, 182], High, Sign, Cut, PAPER, SLASH, CROWD, 0xD74136, 0x9FA480),
    // Amber drapery over a small soul stage
    record!("hardtohandle", "theblackcrowes", 188, [120, 136], Left, Brush, Lift, THREAD, SMOKE, RIG, 0xF5BA63, 0x9B4A37),
    // A black-and-white cut-paste sleeve
    record!("hatetosayitoldyouso", "thehives", 201, [125, 141], Right, Bold, Snap, DOTS, BLINDS, PAPER, 0xEDE9DA, 0x918979),
    // Cold monitor glow bleeding into red
    record!("panic", "fromashestonew", 201, [72, 82], Left, Wide, Glide, SCAN, THREAD, FLASH, 0xDE5862, 0x5799AB),
    // Departure lights over a starry horizon
    record!("thefinalcountdown", "europe", 310, [195, 244], Low, Wide, Glide, STARS, RIDGE, RAYS, 0x73A8FF, 0xE5B57D),
    // Ripped street flyers on a city wall
    record!("schreinachliebe", "diearzte", 253, [80, 89], Left, Bold, Snap, PAPER, CITY, SLASH, 0xE3B752, 0xAE3831),
    // A citadel reflected in fractured silver
    record!("mirrormirror", "blindguardian", 306, [175, 227], Cinema, Serif, Fade, CASTLE, WATER, VEINS, 0xD4E6F3, 0x447992),
    // Curved space-age sleeve among the stars
    record!("supersonicrocketship", "thekinks", 212, [98, 122], High, Retro, Drift, STARS, WEDGE, SATIN, 0xDD8F58, 0x798FD3),
    // Dawn filtered through old parlour windows
    record!("houseoftherisingsun", "theanimals", 270, [103, 147], Left, Serif, Drift, ARCADE, BLINDS, GOLD, 0xE98F4B, 0x79432B),
    // Club soundcheck under chrome strips
    record!("letsgetitstarted", "blackeyedpeas", 218, [0, 0], Right, Wide, Snap, RIG, KEYS, SCAN, 0xA5CEE1, 0x846ABC),
    // Faded theatre programme in rose velvet
    record!("jane", "thelongfaces", 187, [140, 153], Right, Serif, Fade, ARCADE, PAPER, SATIN, 0xC88584, 0x84656D),
    // Coral guitar filaments below the tide
    record!("lobster", "rjpasin", 117, [0, 0], Low, Bold, Glide, WATER, THREAD, RAYS, 0xFF714E, 0x297B86),
    // Weathered stripes under helicopter haze
    record!("fortunateson", "creedenceclearwaterrevival", 141, [77, 89], High, Bold, Snap, PAPER, STARS, SMOKE, 0xD26046, 0x586E8D),
    // Slashed film exposure in a dark hall
    record!("paranoid", "blacksabbath", 168, [85, 117], Left, Heavy, Glide, SLASH, ARCADE, DUST, 0xBA60A6, 0x538297),
    // Dusty Texas turnoff at sundown
    record!("lagrange", "zztop", 230, [0, 0], High, Brush, Lift, ROAD, DUST, GOLD, 0xD58A44, 0xB74521),
    // Chrome grille at a roadside dive
    record!("badtothebone", "georgethorogood", 292, [147, 221], Low, Narrow, Snap, ROAD, KEYS, SMOKE, 0xD3DBDE, 0x80573A),
    // Striped guitar lacquer in rehearsal light
    record!("ainttalkinboutlove", "vanhalen", 228, [168, 178], Right, Heavy, Glide, SLASH, THREAD, RIG, 0xF45B43, 0xCFB79D),
    // Warm motor oil and curved sleeve stripes
    record!("startmeup", "therollingstones", 250, [0, 0], Whole, Brush, Lift, WEDGE, VEINS, GOLD, 0xEE734A, 0xDAA546),
    // Sunset flight over a distant city
    record!("morethanafeeling", "boston", 285, [142, 183], High, Serif, Sweep, CITY, STARS, SATIN, 0xF0AB7A, 0x6575BC),
    // Open highway through mountain haze
    record!("borntobewild", "steppenwolf", 213, [92, 129], High, Narrow, Lift, ROAD, RIDGE, MIST, 0xE7A456, 0x617E95),
    // Mauve dusk seen through bedroom blinds
    record!("yourlove", "theoutfield", 223, [56, 73], Left, Bold, Sweep, CITY, BLINDS, SATIN, 0xE083AB, 0x766EBA),
    // Split gold foil over a black amplifier
    record!("heartbreaker", "ledzeppelin", 254, [125, 221], Right, Narrow, Lift, VEINS, KEYS, SLASH, 0xE8AA53, 0x785533),
    // Hot pink stage graffiti above raised hands
    record!("iwannarock", "twistedsister", 183, [132, 144], Low, Marker, Snap, CROWD, DOTS, RIG, 0xFC67A6, 0x9377B9),
    // Pinstripe tailoring under a sharp spotlight
    record!("sharpdressedman", "zztop", 258, [78, 146], Left, Wide, Lift, THREAD, KEYS, BEAM, 0xEBE1C6, 0x913A33),
    // Red window light reflected on wet streets
    record!("roxanne", "thepolice", 192, [0, 0], Right, Bold, Drift, CITY, RAIN, BLINDS, 0xFD5248, 0x7E4659),
    // Layered mountain watercolour and lake
    record!("roundabout", "yes", 512, [348, 424], Cinema, Serif, Drift, RIDGE, WATER, STARS, 0x83B9A5, 0xCF9B63),
    // Deep violet nave above a smoking fault
    record!("nib", "blacksabbath", 366, [173, 221], Low, Heavy, Fade, ARCADE, VEINS, SMOKE, 0x9772B6, 0xC36C3E),
];
