//! A quiz for the evening ("let's do a quiz"): a question stands on the TV and is read out, the guests answer it on their
//! phones, on the page `party_guests` opened, and who is right and quick gets the points. He begins by himself once nobody
//! new joins, asks ten questions and names the winner. The questions are these, in English and in German (the small
//! language model's own had wrong answers), none twice before all were asked.

use crate::pattern::{re, Regex};
use serde_json::{json, Value};
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tracing::info;

const ROUNDS: usize = 10;
/// Nobody new for so long, and it begins; one alone waits longer for company, and nobody comes at all in the last.
const STILL: Duration = Duration::from_secs(20);
const ALONE: Duration = Duration::from_secs(60);
const NOBODY: Duration = Duration::from_secs(240);
/// How long a question stands (its reading is part of it), its answer, and the winners.
const THINK: Duration = Duration::from_secs(20);
const TOLD: Duration = Duration::from_secs(7);
const OVER: Duration = Duration::from_secs(25);
const MOST: usize = 40;

/// (the question, in German; the four answers with the right one first, in German where they differ)
type Question = (&'static str, &'static str, &'static str, &'static str);

const QUESTIONS: &[Question] = &[
    ("Which planet is closest to the Sun?", "Welcher Planet ist der Sonne am nächsten?", "Mercury|Venus|Mars|Earth", "Merkur|Venus|Mars|Erde"),
    ("Which is the hottest planet in our solar system?", "Welcher Planet unseres Sonnensystems ist der heißeste?", "Venus|Mercury|Mars|Jupiter", "Venus|Merkur|Mars|Jupiter"),
    ("Which planet has the most known moons?", "Welcher Planet hat die meisten bekannten Monde?", "Saturn|Jupiter|Uranus|Neptune", "Saturn|Jupiter|Uranus|Neptun"),
    ("How long does light take from the Sun to the Earth?", "Wie lange braucht das Licht von der Sonne zur Erde?", "About 8 minutes|About 1 second|About 8 hours|About a day", "Etwa 8 Minuten|Etwa 1 Sekunde|Etwa 8 Stunden|Etwa einen Tag"),
    ("Who was the first person on the Moon?", "Wer betrat als Erster den Mond?", "Neil Armstrong|Buzz Aldrin|Yuri Gagarin|John Glenn", "Neil Armstrong|Buzz Aldrin|Juri Gagarin|John Glenn"),
    ("In which year did a human first walk on the Moon?", "In welchem Jahr betrat der erste Mensch den Mond?", "1969|1959|1965|1975", ""),
    ("How many bones does an adult human normally have?", "Wie viele Knochen hat ein erwachsener Mensch normalerweise?", "206|156|256|306", ""),
    ("Which is the largest organ of the human body?", "Welches ist das größte Organ des Menschen?", "The skin|The liver|The lungs|The brain", "Die Haut|Die Leber|Die Lunge|Das Gehirn"),
    ("How many teeth does an adult have, wisdom teeth included?", "Wie viele Zähne hat ein Erwachsener, die Weisheitszähne mitgezählt?", "32|28|30|36", ""),
    ("How many hearts does an octopus have?", "Wie viele Herzen hat ein Oktopus?", "Three|One|Two|Eight", "Drei|Eins|Zwei|Acht"),
    ("How many legs does a spider have?", "Wie viele Beine hat eine Spinne?", "Eight|Six|Ten|Twelve", "Acht|Sechs|Zehn|Zwölf"),
    ("How many eyes does a bee have?", "Wie viele Augen hat eine Biene?", "Five|Two|Four|Eight", "Fünf|Zwei|Vier|Acht"),
    ("Which is the fastest animal on land?", "Welches Tier ist an Land das schnellste?", "The cheetah|The lion|The horse|The greyhound", "Der Gepard|Der Löwe|Das Pferd|Der Windhund"),
    ("Which is the largest animal alive today?", "Welches ist das größte heute lebende Tier?", "The blue whale|The African elephant|The giraffe|The whale shark", "Der Blauwal|Der Afrikanische Elefant|Die Giraffe|Der Walhai"),
    ("Which of these birds cannot fly?", "Welcher dieser Vögel kann nicht fliegen?", "The ostrich|The swan|The eagle|The owl", "Der Strauß|Der Schwan|Der Adler|Die Eule"),
    ("What colour is a polar bear's skin, under the fur?", "Welche Farbe hat die Haut eines Eisbären unter dem Fell?", "Black|White|Pink|Brown", "Schwarz|Weiß|Rosa|Braun"),
    ("Which is the only mammal that can really fly?", "Welches Säugetier kann als einziges wirklich fliegen?", "The bat|The flying squirrel|The lemur|The ferret", "Die Fledermaus|Das Flughörnchen|Der Lemur|Das Frettchen"),
    ("What do bees make honey from?", "Woraus machen Bienen Honig?", "Nectar|Wax|Dew|Resin", "Nektar|Wachs|Tau|Harz"),
    ("Which is the largest ocean?", "Welches ist der größte Ozean?", "The Pacific|The Atlantic|The Indian Ocean|The Arctic Ocean", "Der Pazifik|Der Atlantik|Der Indische Ozean|Der Arktische Ozean"),
    ("Which is the smallest country in the world?", "Welches ist das kleinste Land der Welt?", "Vatican City|Monaco|San Marino|Liechtenstein", "Vatikanstadt|Monaco|San Marino|Liechtenstein"),
    ("Which is the largest country in the world by area?", "Welches ist flächenmäßig das größte Land der Welt?", "Russia|Canada|China|The USA", "Russland|Kanada|China|Die USA"),
    ("Which country has the most inhabitants?", "Welches Land hat die meisten Einwohner?", "India|China|The USA|Indonesia", "Indien|China|Die USA|Indonesien"),
    ("What is the capital of Australia?", "Wie heißt die Hauptstadt von Australien?", "Canberra|Sydney|Melbourne|Perth", ""),
    ("What is the capital of Canada?", "Wie heißt die Hauptstadt von Kanada?", "Ottawa|Toronto|Vancouver|Montreal", ""),
    ("What is the capital of Turkey?", "Wie heißt die Hauptstadt der Türkei?", "Ankara|Istanbul|Izmir|Antalya", ""),
    ("What is the capital of New Zealand?", "Wie heißt die Hauptstadt von Neuseeland?", "Wellington|Auckland|Christchurch|Hamilton", ""),
    ("Which desert is the largest, the icy ones included?", "Welche Wüste ist die größte, die Eiswüsten mitgezählt?", "Antarctica|The Sahara|The Gobi|The Kalahari", "Die Antarktis|Die Sahara|Die Gobi|Die Kalahari"),
    ("Which is the highest mountain in Germany?", "Welches ist der höchste Berg Deutschlands?", "Zugspitze|Watzmann|Brocken|Feldberg", ""),
    ("In which country does Machu Picchu lie?", "In welchem Land liegt Machu Picchu?", "Peru|Mexico|Chile|Bolivia", "Peru|Mexiko|Chile|Bolivien"),
    ("Which country do the Canary Islands belong to?", "Zu welchem Land gehören die Kanarischen Inseln?", "Spain|Portugal|Italy|Morocco", "Spanien|Portugal|Italien|Marokko"),
    ("Which language do most people in Brazil speak?", "Welche Sprache sprechen die meisten Menschen in Brasilien?", "Portuguese|Spanish|French|Italian", "Portugiesisch|Spanisch|Französisch|Italienisch"),
    ("Which language has the most native speakers?", "Welche Sprache hat die meisten Muttersprachler?", "Mandarin Chinese|English|Spanish|Hindi", "Mandarin|Englisch|Spanisch|Hindi"),
    ("Which country gave the Statue of Liberty to the USA?", "Welches Land schenkte den USA die Freiheitsstatue?", "France|Great Britain|Spain|Italy", "Frankreich|Großbritannien|Spanien|Italien"),
    ("What is the currency of Japan?", "Wie heißt die Währung Japans?", "Yen|Won|Yuan|Baht", ""),
    ("What is the Eiffel Tower made of?", "Woraus besteht der Eiffelturm?", "Iron|Steel|Copper|Concrete", "Eisen|Stahl|Kupfer|Beton"),
    ("In which year did the Berlin Wall fall?", "In welchem Jahr fiel die Berliner Mauer?", "1989|1985|1991|1979", ""),
    ("In which country were the first modern Olympic Games held?", "In welchem Land fanden die ersten Olympischen Spiele der Neuzeit statt?", "Greece|France|Great Britain|Italy", "Griechenland|Frankreich|Großbritannien|Italien"),
    ("Which ship sank on its first voyage in 1912?", "Welches Schiff sank 1912 auf seiner ersten Reise?", "Titanic|Lusitania|Britannic|Queen Mary", ""),
    ("What did Johannes Gutenberg become famous for?", "Wofür wurde Johannes Gutenberg berühmt?", "Printing with movable type|The telescope|The steam engine|The pocket watch", "Den Druck mit beweglichen Lettern|Das Fernrohr|Die Dampfmaschine|Die Taschenuhr"),
    ("Who discovered penicillin?", "Wer entdeckte das Penicillin?", "Alexander Fleming|Louis Pasteur|Robert Koch|Marie Curie", ""),
    ("Who developed the theory of relativity?", "Wer entwickelte die Relativitätstheorie?", "Albert Einstein|Isaac Newton|Niels Bohr|Max Planck", ""),
    ("Who painted the Mona Lisa?", "Wer malte die Mona Lisa?", "Leonardo da Vinci|Michelangelo|Raphael|Van Gogh", "Leonardo da Vinci|Michelangelo|Raffael|Van Gogh"),
    ("In which museum does the Mona Lisa hang?", "In welchem Museum hängt die Mona Lisa?", "The Louvre|The Prado|The Uffizi|The British Museum", "Im Louvre|Im Prado|In den Uffizien|Im British Museum"),
    ("Which gas makes up most of the air?", "Aus welchem Gas besteht die Luft zum größten Teil?", "Nitrogen|Oxygen|Carbon dioxide|Hydrogen", "Stickstoff|Sauerstoff|Kohlendioxid|Wasserstoff"),
    ("Which element has the symbol Au?", "Welches Element hat das Zeichen Au?", "Gold|Silver|Copper|Argon", "Gold|Silber|Kupfer|Argon"),
    ("What is frozen carbon dioxide called?", "Wie nennt man gefrorenes Kohlendioxid?", "Dry ice|Black ice|Crushed ice|Clear ice", "Trockeneis|Schwarzeis|Blitzeis|Klareis"),
    ("What does a barometer measure?", "Was misst ein Barometer?", "Air pressure|Temperature|Humidity|Wind speed", "Den Luftdruck|Die Temperatur|Die Luftfeuchtigkeit|Die Windgeschwindigkeit"),
    ("Which of these numbers is a prime?", "Welche dieser Zahlen ist eine Primzahl?", "97|91|93|99", ""),
    ("What is the smallest prime number?", "Welches ist die kleinste Primzahl?", "2|0|1|3", ""),
    ("What is twelve times twelve?", "Was ist zwölf mal zwölf?", "144|124|132|148", ""),
    ("How many seconds does an hour have?", "Wie viele Sekunden hat eine Stunde?", "3600|2400|3000|6000", ""),
    ("What does CPU stand for?", "Wofür steht CPU?", "Central Processing Unit|Computer Power Unit|Core Program Unit|Central Power Unit", ""),
    ("How many bits are in a byte?", "Aus wie vielen Bits besteht ein Byte?", "8|4|10|16", ""),
    ("Which operating system has a penguin as its mascot?", "Welches Betriebssystem hat einen Pinguin als Maskottchen?", "Linux|Windows|macOS|Android", ""),
    ("Which company makes the PlayStation?", "Welche Firma baut die PlayStation?", "Sony|Nintendo|Microsoft|Sega", ""),
    ("Which creature in Minecraft creeps up and explodes?", "Welches Wesen in Minecraft schleicht sich an und explodiert?", "The creeper|The zombie|The skeleton|The enderman", "Der Creeper|Der Zombie|Das Skelett|Der Enderman"),
    ("What is the frame of a Nether portal built from?", "Woraus baut man den Rahmen eines Netherportals?", "Obsidian|Bedrock|Diamond blocks|Iron blocks", "Obsidian|Grundgestein|Diamantblöcke|Eisenblöcke"),
    ("Which colour is Pac-Man?", "Welche Farbe hat Pac-Man?", "Yellow|Red|Blue|Green", "Gelb|Rot|Blau|Grün"),
    ("How many squares does a chess board have?", "Wie viele Felder hat ein Schachbrett?", "64|48|81|100", ""),
    ("Which chess piece moves only diagonally?", "Welche Schachfigur zieht nur diagonal?", "The bishop|The rook|The knight|The king", "Der Läufer|Der Turm|Der Springer|Der König"),
    ("Which band recorded \"Bohemian Rhapsody\"?", "Welche Band nahm \"Bohemian Rhapsody\" auf?", "Queen|The Beatles|ABBA|Pink Floyd", ""),
    ("Which country does ABBA come from?", "Aus welchem Land kommt ABBA?", "Sweden|Norway|Denmark|Finland", "Schweden|Norwegen|Dänemark|Finnland"),
    ("Which band does the guitarist Angus Young play in?", "In welcher Band spielt der Gitarrist Angus Young?", "AC/DC|Metallica|Iron Maiden|Black Sabbath", ""),
    ("Which city do the Beatles come from?", "Aus welcher Stadt kommen die Beatles?", "Liverpool|London|Manchester|Birmingham", ""),
    ("Who was called the King of Pop?", "Wer wurde King of Pop genannt?", "Michael Jackson|Elvis Presley|Prince|Freddie Mercury", ""),
    ("How many strings does an ordinary guitar have?", "Wie viele Saiten hat eine gewöhnliche Gitarre?", "Six|Four|Five|Eight", "Sechs|Vier|Fünf|Acht"),
    ("How many keys does a full piano have?", "Wie viele Tasten hat ein großes Klavier?", "88|64|76|100", ""),
    ("What was Beethoven's first name?", "Wie hieß Beethoven mit Vornamen?", "Ludwig|Johann|Wolfgang|Franz", ""),
    ("Who is Iron Man without the suit?", "Wer ist Iron Man ohne den Anzug?", "Tony Stark|Bruce Wayne|Peter Parker|Steve Rogers", ""),
    ("In which city does Batman live?", "In welcher Stadt lebt Batman?", "Gotham City|Metropolis|New York|Star City", ""),
    ("What is Harry Potter's owl called?", "Wie heißt die Eule von Harry Potter?", "Hedwig|Errol|Scabbers|Fawkes", "Hedwig|Errol|Krätze|Fawkes"),
    ("Who is Luke Skywalker's father?", "Wer ist der Vater von Luke Skywalker?", "Darth Vader|Obi-Wan Kenobi|Han Solo|Yoda", ""),
    ("What kind of fish is Nemo?", "Was für ein Fisch ist Nemo?", "A clownfish|A goldfish|A pufferfish|A swordfish", "Ein Clownfisch|Ein Goldfisch|Ein Kugelfisch|Ein Schwertfisch"),
    ("In which film does a DeLorean travel through time?", "In welchem Film reist ein DeLorean durch die Zeit?", "Back to the Future|Terminator|Ghostbusters|Blade Runner", "Zurück in die Zukunft|Terminator|Ghostbusters|Blade Runner"),
    ("Who wrote \"Romeo and Juliet\"?", "Wer schrieb \"Romeo und Julia\"?", "William Shakespeare|Charles Dickens|Goethe|Molière", ""),
    ("Who won the football World Cup in 2014?", "Wer wurde 2014 Fußballweltmeister?", "Germany|Argentina|Brazil|Spain", "Deutschland|Argentinien|Brasilien|Spanien"),
    ("How long does a football match last, without extra time?", "Wie lange dauert ein Fußballspiel ohne Verlängerung?", "90 minutes|80 minutes|60 minutes|100 minutes", "90 Minuten|80 Minuten|60 Minuten|100 Minuten"),
    ("What is hummus made of?", "Woraus macht man Hummus?", "Chickpeas|Lentils|Beans|Peas", "Kichererbsen|Linsen|Bohnen|Erbsen"),
    ("Which nut goes into marzipan?", "Welche Nuss kommt ins Marzipan?", "Almonds|Hazelnuts|Walnuts|Cashews", "Mandeln|Haselnüsse|Walnüsse|Cashews"),
    ("What is guacamole made of?", "Woraus macht man Guacamole?", "Avocado|Cucumber|Peas|Limes", "Avocado|Gurke|Erbsen|Limetten"),
    ("What do people in Spain eat at midnight on New Year's Eve?", "Was isst man in Spanien an Silvester um Mitternacht?", "Twelve grapes|Twelve olives|Twelve almonds|Twelve cherries", "Zwölf Trauben|Zwölf Oliven|Zwölf Mandeln|Zwölf Kirschen"),
    ("Which of these countries sees the new year first?", "Welches dieser Länder begrüßt das neue Jahr zuerst?", "Kiribati|Japan|Iceland|Brazil", "Kiribati|Japan|Island|Brasilien"),
    ("In which city does a ball come down at midnight on New Year's Eve?", "In welcher Stadt senkt sich an Silvester um Mitternacht ein leuchtender Ball?", "New York|Paris|Sydney|Rio de Janeiro", ""),
    ("How many days does a leap year have?", "Wie viele Tage hat ein Schaltjahr?", "366|364|365|367", ""),
];

#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
enum Stage {
    Joining,
    Asking,
    Told,
    Over,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Player {
    /// What the phone calls itself.
    id: String,
    name: String,
    points: u32,
    /// What the last answer brings (it counts, and is seen, once the right one is told), and the answer itself.
    gained: u32,
    pick: Option<usize>,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct Quiz {
    run: u64,
    german: bool,
    stage: Stage,
    #[serde(with = "crate::goes_on::clock")]
    since: Instant,
    /// When the last one joined, or answered.
    #[serde(with = "crate::goes_on::clock")]
    came: Instant,
    at: usize,
    question: usize,
    /// Which answer stands at which place.
    order: [usize; 4],
    players: Vec<Player>,
    /// Sir won't wait any longer.
    go: bool,
}

pub(crate) static QUIZ: Mutex<Option<Quiz>> = Mutex::new(None);

fn lock() -> MutexGuard<'static, Option<Quiz>> {
    QUIZ.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn on() -> bool {
    lock().is_some()
}

/// Those who play, for the other games of the evening.
pub fn names() -> Vec<String> {
    lock().iter().flat_map(|quiz| quiz.players.iter().map(|p| p.name.clone())).collect()
}

impl Quiz {
    fn new(german: bool, now: Instant) -> Self {
        static RUNS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let run = RUNS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Self { run, german, stage: Stage::Joining, since: now, came: now, at: 0, question: 0, order: [0, 1, 2, 3], players: Vec::new(), go: false }
    }

    fn enter(&mut self, stage: Stage, now: Instant) {
        (self.stage, self.since, self.came, self.go) = (stage, now, now, false);
    }

    /// What is due now: the stage it went to, if it went anywhere. `next`: the question that comes, and the places of its answers.
    fn step(&mut self, now: Instant, next: impl FnOnce() -> (usize, [usize; 4])) -> Option<Stage> {
        let (stood, still) = (now.saturating_duration_since(self.since), now.saturating_duration_since(self.came));
        let ask = match self.stage {
            Stage::Joining => match self.players.len() {
                0 if stood > NOBODY => { self.enter(Stage::Over, now); return Some(Stage::Over); }
                0 => false,
                1 => self.go || still > ALONE,
                _ => self.go || still > STILL,
            },
            Stage::Asking => {
                // (Everybody has answered: nobody waits for the clock.)
                let all = self.players.iter().all(|p| p.pick.is_some()) && still > Duration::from_millis(1200);
                if self.go || all || stood > THINK {
                    for player in &mut self.players {
                        player.points += player.gained;
                    }
                    self.enter(Stage::Told, now);
                    return Some(Stage::Told);
                }
                false
            }
            Stage::Told => stood > TOLD || self.go,
            Stage::Over => false,
        };
        if !ask {
            return None;
        }
        if self.stage == Stage::Told {
            self.at += 1;
        }
        if self.at >= ROUNDS {
            self.enter(Stage::Over, now);
            return Some(Stage::Over);
        }
        (self.question, self.order) = next();
        for player in &mut self.players {
            (player.pick, player.gained) = (None, 0);
        }
        self.enter(Stage::Asking, now);
        Some(Stage::Asking)
    }

    /// A phone's answer; the first one counts. Who is right gets a hundred points, and up to a hundred more for being quick.
    fn answer(&mut self, id: &str, at: usize, pick: usize, now: Instant) -> bool {
        let (left, right) = (THINK.saturating_sub(now.saturating_duration_since(self.since)), self.order.get(pick) == Some(&0));
        if self.stage != Stage::Asking || at != self.at || pick > 3 {
            return false;
        }
        let Some(player) = self.players.iter_mut().find(|p| p.id == id && p.pick.is_none()) else { return false };
        player.pick = Some(pick);
        if right {
            player.gained = 100 + (100 * left.as_millis() / THINK.as_millis()) as u32;
        }
        self.came = now;
        true
    }

    fn text(&self) -> &'static str {
        let (english, german, ..) = QUESTIONS[self.question];
        if self.german { german } else { english }
    }

    /// The four answers as they stand.
    fn answers(&self) -> Vec<&'static str> {
        let (.., english, german) = QUESTIONS[self.question];
        let all: Vec<&str> = if self.german && !german.is_empty() { german } else { english }.split('|').collect();
        self.order.iter().map(|i| all[*i]).collect()
    }

    /// The best first.
    fn ranking(&self) -> Vec<&Player> {
        let mut players: Vec<&Player> = self.players.iter().collect();
        players.sort_by_key(|p| std::cmp::Reverse(p.points));
        players
    }

    /// What he says as a stage begins.
    fn line(&self) -> String {
        let de = self.german;
        match self.stage {
            Stage::Joining => String::new(),
            Stage::Asking if self.at + 1 == ROUNDS => format!("{} {}", if de { "Die letzte Frage." } else { "The last question." }, self.text()),
            Stage::Asking => format!("{} {}. {}", if de { "Frage" } else { "Question" }, self.at + 1, self.text()),
            Stage::Told => {
                let right: Vec<&str> = self.players.iter().filter(|p| p.gained > 0).map(|p| p.name.as_str()).collect();
                let who = match (right.len(), right.len() == self.players.len() && right.len() > 1) {
                    (0, _) => if de { "Das wusste niemand.".to_string() } else { "Nobody had it.".into() },
                    (_, true) => if de { "Das wussten alle.".into() } else { "You all had it.".into() },
                    (1..=3, _) => format!("{} {}", listed(&right, de), match (de, right.len()) { (true, 1) => "wusste es.", (true, _) => "wussten es.", _ => "had it." }),
                    (n, _) => if de { format!("{n} von euch wussten es.") } else { format!("{n} of you had it.") },
                };
                format!("{}. {who}", self.answers()[self.right()])
            }
            Stage::Over => {
                let ranking = self.ranking();
                let Some(best) = ranking.first() else { return if de { "Niemand spielt mit, Sir.".into() } else { "Nobody joined the quiz, Sir.".into() } };
                let first: Vec<&str> = ranking.iter().take_while(|p| p.points == best.points).map(|p| p.name.as_str()).collect();
                let points = best.points;
                match (first.len(), de) {
                    _ if points == 0 => if de { "Kein einziger Punkt. Darauf stoßen wir an.".into() } else { "Not a single point. That deserves a toast.".into() },
                    (1, true) => format!("{} gewinnt mit {points} Punkten.{}", first[0], ranking.get(1).map(|p| format!(" Zweiter Platz: {}.", p.name)).unwrap_or_default()),
                    (1, false) => format!("{} wins with {points} points.{}", first[0], ranking.get(1).map(|p| format!(" {} comes second.", p.name)).unwrap_or_default()),
                    (_, true) => format!("{} teilen sich den ersten Platz mit {points} Punkten.", listed(&first, de)),
                    (_, false) => format!("{} share first place with {points} points.", listed(&first, de)),
                }
            }
        }
    }

    /// What the last answer brought him, as soon as everybody may know.
    fn brought(&self, player: &Player) -> u32 {
        if self.stage == Stage::Asking { 0 } else { player.gained }
    }

    /// The place of the right answer.
    fn right(&self) -> usize {
        self.order.iter().position(|i| *i == 0).unwrap_or(0)
    }

    /// What everybody may see: the right answer only once it was told.
    fn view(&self, now: Instant) -> Value {
        let mut view = json!({
            "stage": match self.stage { Stage::Joining => "join", Stage::Asking => "ask", Stage::Told => "told", Stage::Over => "over" },
            "german": self.german, "at": self.at, "of": ROUNDS, "run": self.run,
            "answered": self.players.iter().filter(|p| p.pick.is_some()).count(),
            "players": self.ranking().iter().take(8).map(|p| json!({ "name": p.name, "points": p.points, "gained": self.brought(p) })).collect::<Vec<_>>(),
            "count": self.players.len(),
        });
        if matches!(self.stage, Stage::Asking | Stage::Told) {
            view["question"] = json!(self.text());
            view["answers"] = json!(self.answers());
            view["left"] = json!(THINK.saturating_sub(now.saturating_duration_since(self.since)).as_millis() as u64);
        }
        if self.stage == Stage::Told {
            view["right"] = json!(self.right());
        }
        view
    }
}

/// "Anna, Max and Tom".
fn listed(names: &[&str], german: bool) -> String {
    match names {
        [] => String::new(),
        [one] => one.to_string(),
        [first @ .., last] => format!("{} {} {last}", first.join(", "), if german { "und" } else { "and" }),
    }
}

// ------------------------------------------------------------------------------------ the orders ----

/// The orders of a quiz, as actions of `party_guests`.
pub fn command(s: &str) -> Option<Value> {
    static START: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:(?:ok |okay |come on |so )?(?:(?:lets|let us|can we|could we|shall we|we want to|we wanna|i want to) )?(?:do|play|start|have|make|begin|open|host|run) (?:a |the |another |our |some )?(?:(?:party |pub |guest |group |new years |little |short |big |trivia )?quiz(?: night| game| round| show)?|trivia (?:night|game|round))",
            r"|quiz (?:us|us all|everyone|everybody|my (?:guests|friends|family)|the guests)|quiz (?:time|night)",
            r"|(?:(?:lass|lasst) uns |wir wollen |wollen wir |können wir |komm |los |jetzt )*(?:spielen wir |machen wir |spiel |spiele |starte |mach |beginne )?(?:mal )?(?:ein |das |noch ein )?(?:party ?)?quiz(?: für (?:alle|uns|meine gäste|die gäste))?(?: spielen| machen| starten)",
            r"|(?:spielen wir|machen wir|starte|spiel|mach|beginne) (?:mal )?(?:ein |das |noch ein )?(?:party ?)?quiz(?: für (?:alle|uns|meine gäste|die gäste))?)",
            r"(?: (?:with|for|mit) (?:us|us all|everyone|everybody|all of us|my (?:guests|friends|family)|the guests|the others|allen))?(?: on (?:the |my )?tv| auf dem (?:tv|fernseher))?(?P<de> in german| auf deutsch)?(?: now| jetzt| please| bitte)?$"
        ))
    });
    static GOES: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:ok |okay )?(?:begin|start|go|lets go|lets begin|lets start|we are ready|were ready|everyone is in|everybody is in|everyones in|start now|begin now|los|los gehts|alle da|fang an|wir sind bereit|alle sind da)|(?:the )?next question|(?:go )?on to the next(?: question)?|skip (?:this|the|that) question|(?:die )?nächste frage)$"));
    static ENDS: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:stop|end|finish|quit|cancel|close|abort) (?:the |this |our )?quiz|(?:the )?quiz is over|(?:beende|stoppe?|schließ|schließe) (?:das )?quiz|(?:das )?quiz (?:beenden|stoppen|abbrechen|ist vorbei))(?: now| please| bitte| jetzt)?$"));
    static SCORE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:whos (?:winning|leading|ahead|in the lead|first)|who is (?:winning|leading|ahead|in the lead|first)|(?:whats|what is) the score|how many points (?:do|does) .{2,30} have|wer (?:führt|gewinnt|liegt vorn)|wie steht es|wie ist der punktestand|(?:show )?(?:me )?the (?:score|scores|ranking))$"));
    let running = on();
    let action = |what: &str| Some(json!({ "action": what }));
    if running && GOES.is_match(s) {
        return action("quiz_on");
    }
    if running && ENDS.is_match(s) {
        return action("quiz_end");
    }
    if running && SCORE.is_match(s) {
        return action("quiz_score");
    }
    let c = START.captures(s)?;
    let german = c.name("de").is_some() || s.split(' ').any(|w| matches!(w, "ein" | "das" | "wir" | "uns" | "starte" | "spiel" | "mach"));
    Some(json!({ "action": "quiz", "german": german }))
}

/// Carries one of them out; the guests' page is open by now.
pub fn run(args: &Value) -> Result<String, String> {
    let now = Instant::now();
    match args["action"].as_str().unwrap_or("") {
        "quiz" => {
            let run;
            {
                let mut quiz = lock();
                if let Some(quiz) = quiz.as_mut().filter(|quiz| quiz.stage != Stage::Over) {
                    quiz.go = true;
                    return Ok(if quiz.players.is_empty() { "Nobody has joined yet, Sir.".into() } else { "Very well, Sir.".into() });
                }
                let new = Quiz::new(args["german"] == true, now);
                run = new.run;
                *quiz = Some(new);
            }
            info!("[PARTY] A quiz begins");
            tell();
            tokio::spawn(conduct(run));
            Ok("The quiz is open, Sir. Whoever scans the code plays.".into())
        }
        "quiz_on" => {
            let mut quiz = lock();
            let quiz = quiz.as_mut().ok_or("No quiz is running, Sir.")?;
            quiz.go = true;
            Ok(if quiz.players.is_empty() { "Nobody has joined yet, Sir.".into() } else { "Very well, Sir.".into() })
        }
        "quiz_end" => {
            let was = lock().take();
            tell();
            let best = was.as_ref().and_then(|quiz| quiz.ranking().first().filter(|p| p.points > 0).map(|p| format!(" {} was ahead with {} points.", p.name, p.points)));
            Ok(format!("The quiz is over, Sir.{}", best.unwrap_or_default()))
        }
        _ => {
            let quiz = lock();
            let quiz = quiz.as_ref().ok_or("No quiz is running, Sir.")?;
            let all: Vec<String> = quiz.ranking().iter().take(5).map(|p| format!("{} has {}", p.name, p.points)).collect();
            Ok(if all.is_empty() { "Nobody has joined yet, Sir.".into() } else { format!("{}, Sir.", all.join(", ")) })
        }
    }
}

// -------------------------------------------------------------------------------------- the quiz ----

/// After a restart (`goes_on`) it goes on with everybody's points. (As number nought: a new one counts from one.)
pub fn take_up(was: Value) {
    let Ok(quiz) = serde_json::from_value::<Quiz>(was) else { return };
    *lock() = Some(Quiz { run: 0, ..quiz });
    tell();
    tokio::spawn(conduct(0));
}

/// Leads through it: each stage when it is due, said and shown.
async fn conduct(run: u64) {
    let mut answered = usize::MAX;
    loop {
        tokio::time::sleep(Duration::from_millis(200)).await;
        // (Without their page nobody can answer.)
        let open = crate::party_guests::is_open();
        let (stage, line, count) = {
            let mut quiz = lock();
            let Some(quiz) = quiz.as_mut().filter(|quiz| quiz.run == run) else { return };
            if !open || quiz.stage == Stage::Over && quiz.since.elapsed() > OVER {
                break;
            }
            let stage = quiz.step(Instant::now(), next);
            (stage, quiz.line(), (quiz.players.len(), quiz.players.iter().filter(|p| p.pick.is_some()).count()))
        };
        if stage.is_some() {
            crate::kit_games::alert(line);
        }
        let seen = count.0 * 100 + count.1;
        if stage.is_some() || seen != answered {
            tell();
        }
        answered = seen;
    }
    *lock() = None;
    tell();
}

/// The question that comes, none twice before all were asked, and the places of its answers.
fn next() -> (usize, [usize; 4]) {
    let mut order = [0, 1, 2, 3];
    for i in (1..4).rev() {
        order.swap(i, crate::kit_quick::below(i as u64 + 1).unwrap_or(0) as usize);
    }
    (crate::light_talk::next("quiz", QUESTIONS.len()), order)
}

/// The quiz as the TV's page draws it; null: there is none.
pub fn view() -> Value {
    lock().as_ref().map_or(Value::Null, |quiz| quiz.view(Instant::now()))
}

fn tell() {
    crate::tv::tell(&json!({ "quiz": view() }));
}

/// What a guest's phone does: it joins, answers, or only looks.
pub fn phone(id: &str, name: &str, body: &Value) -> Result<Value, &'static str> {
    let (mut quiz, now) = (lock(), Instant::now());
    let Some(quiz) = quiz.as_mut() else { return Ok(json!({ "stage": "none" })) };
    let id: String = id.chars().filter(char::is_ascii_alphanumeric).take(24).collect();
    if body["join"] == true && !id.is_empty() && quiz.stage != Stage::Over && !quiz.players.iter().any(|p| p.id == id) {
        if quiz.players.len() >= MOST {
            return Err("full");
        }
        // (Two of a name are told apart.)
        let same = quiz.players.iter().filter(|p| p.name == name || p.name.starts_with(&format!("{name} "))).count();
        quiz.players.push(Player { id: id.clone(), name: if same > 0 { format!("{name} {}", same + 1) } else { name.to_string() }, points: 0, gained: 0, pick: None });
        quiz.came = now;
    }
    if let (Some(at), Some(pick)) = (body["at"].as_u64(), body["pick"].as_u64()) {
        quiz.answer(&id, at as usize, pick as usize, now);
    }
    let mut view = quiz.view(now);
    let place = quiz.ranking().iter().position(|p| p.id == id);
    if let (Some(place), Some(me)) = (place, quiz.players.iter().find(|p| p.id == id)) {
        view["me"] = json!({ "name": me.name, "points": me.points, "gained": quiz.brought(me), "pick": me.pick, "place": place + 1 });
    }
    // (Who else plays stands on the TV.)
    if let Some(view) = view.as_object_mut().filter(|_| quiz.stage != Stage::Over) {
        view.remove("players");
    }
    Ok(view)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_question_has_four_different_answers_in_both_languages() {
        let mut seen = std::collections::HashSet::new();
        for (english, german, answers, answers_de) in QUESTIONS {
            assert!(seen.insert(english) && english.ends_with('?') && german.ends_with('?'), "{english}");
            for all in [answers, answers_de].into_iter().filter(|all| !all.is_empty()) {
                let all: std::collections::HashSet<&str> = all.split('|').collect();
                assert!(all.len() == 4 && all.iter().all(|a| !a.trim().is_empty() && a.chars().count() < 34), "{english}: {all:?}");
            }
        }
        assert!(QUESTIONS.len() >= 80);
    }

    #[test]
    fn a_quiz_goes_from_joining_to_its_winner() {
        let begin = Instant::now();
        let at = |secs: f32| begin + Duration::from_secs_f32(secs);
        let mut quiz = Quiz::new(false, begin);
        let next = || (22, [2, 0, 3, 1]); // the capital of Australia, the right one second
        quiz.players = ["a", "b"].map(|id| Player { id: id.into(), name: if id == "a" { "Anna" } else { "Max" }.into(), points: 0, gained: 0, pick: None }).into();
        quiz.came = at(5.0);
        assert_eq!(quiz.step(at(20.0), next), None);
        assert_eq!(quiz.step(at(26.0), next), Some(Stage::Asking));
        assert_eq!(quiz.line(), "Question 1. What is the capital of Australia?");
        assert_eq!(quiz.answers(), ["Melbourne", "Canberra", "Perth", "Sydney"]);
        assert!(quiz.view(at(26.0)).get("right").is_none() && quiz.view(at(31.0))["left"] == 15000);
        // (A restart in the middle of it: it goes on with the question, the places of its answers and everybody's points.)
        let (since, came) = (quiz.since, quiz.came);
        let mut quiz: Quiz = serde_json::from_str(&json!(quiz).to_string()).unwrap();
        assert!(quiz.since.max(since) - quiz.since.min(since) < Duration::from_millis(700), "its clock is right to the second");
        (quiz.since, quiz.came) = (since, came);
        // The first answer counts, one for another question or from a stranger doesn't.
        assert!(!quiz.answer("a", 1, 1, at(27.0)) && !quiz.answer("c", 0, 1, at(27.0)) && !quiz.answer("a", 0, 4, at(27.0)));
        assert!(quiz.answer("a", 0, 1, at(31.0)) && !quiz.answer("a", 0, 0, at(32.0)));
        assert_eq!(quiz.step(at(33.0), next), None);
        assert!(quiz.answer("b", 0, 0, at(34.0)));
        let open = quiz.view(at(34.0));
        assert!(open["answered"] == 2 && open["players"].as_array().unwrap().iter().all(|p| p["points"] == 0 && p["gained"] == 0), "nobody sees yet who had it: {open}");
        assert_eq!(quiz.step(at(36.0), next), Some(Stage::Told), "both have answered");
        assert_eq!((quiz.players[0].points, quiz.players[1].points), (175, 0));
        assert_eq!(quiz.line(), "Canberra. Anna had it.");
        assert_eq!(quiz.view(at(36.0))["right"], 1);
        let mut now = 36.0;
        while quiz.stage != Stage::Over {
            now += 21.0;
            quiz.step(at(now), next);
        }
        assert_eq!(quiz.at, ROUNDS);
        assert_eq!(quiz.line(), "Anna wins with 175 points. Max comes second.");
    }

    #[test]
    fn a_quiz_is_asked_for_in_many_ways() {
        let _one = crate::kit::test_lock();
        *lock() = None;
        let order = |said: &str| command(&crate::intents::normalize_phrase(said));
        for (said, german) in [
            ("Let's do a quiz", false),
            ("Start a trivia quiz", false),
            ("Let's play a trivia game with everyone", false),
            ("Start a quiz for my guests", false),
            ("Quiz us", false),
            ("Let's play a quiz on the TV", false),
            ("Can we do a quiz in German?", true),
            ("Lass uns ein Quiz machen", true),
            ("Starte das Quiz", true),
        ] {
            assert_eq!(order(said), Some(json!({ "action": "quiz", "german": german })), "{said}");
        }
        for other in ["Quiz me", "Quiz me on capitals", "Next question", "Who's winning?", "Go", "What is a quiz?", "Open the quiz app"] {
            assert_eq!(order(other), None, "{other}");
        }
        *lock() = Some(Quiz::new(false, Instant::now()));
        for (said, action) in [("Next question", "quiz_on"), ("We're ready", "quiz_on"), ("Stop the quiz", "quiz_end"), ("Who's winning?", "quiz_score")] {
            assert_eq!(order(said), Some(json!({ "action": action })), "{said}");
        }
        // Two phones of one name, and what a phone sees.
        let first = phone("0a", "Max", &json!({ "join": true })).unwrap();
        assert!(first["me"]["place"] == 1 && first.get("players").is_none());
        assert_eq!(phone("0b", "Max", &json!({ "join": true })).unwrap()["me"]["name"], "Max 2");
        assert_eq!(phone("0c", "Tom", &json!({})).unwrap().get("me"), None);
        assert_eq!(names(), ["Max", "Max 2"]);
        *lock() = None;
        assert_eq!(phone("0a", "Max", &json!({})).unwrap()["stage"], "none");
    }
}
