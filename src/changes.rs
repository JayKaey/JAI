//! What changed in J.A.I., and when (Sir, 2026-11-13: "a button that shows a very structured
//! and clean list of all changes over time ... new features should have a link that shows an
//! explanation of that feature in a new window").
//!
//! `RELEASES` is the list, newest first: each day's work with what is new, what got better
//! and what was put right. A feature that needs explaining names its `EXPLANATIONS` entry:
//! what it does, what to say, what is good to know. The block (`show`) lists them with a
//! search field and a filter by kind; "HOW IT WORKS" opens the explanation in a window of its
//! own. The `[ CHANGES ]` box of the header strip, "what's new" and "show the changes" open it.
//!
//! Whoever adds a feature adds its line here (and its explanation): a test checks that every
//! link leads somewhere and every explanation is linked.

use crate::kit::say;
use crate::holo::{font as face, Face};
use eframe::egui::{self, RichText, Sense};
use crate::pattern::Regex;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// What kind of change an entry is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    New,
    Better,
    Fixed,
}

impl Kind {
    pub fn tag(self) -> &'static str {
        match self {
            Kind::New => "NEW",
            Kind::Better => "BETTER",
            Kind::Fixed => "FIXED",
        }
    }
}

pub struct Entry {
    pub kind: Kind,
    pub title: &'static str,
    /// One line: what it is.
    pub what: &'static str,
    /// The id of its explanation, when it has one.
    pub explain: Option<&'static str>,
}

pub struct Release {
    /// The day ("2026-11-13").
    pub date: &'static str,
    pub name: &'static str,
    pub entries: &'static [Entry],
}

pub struct Explanation {
    pub id: &'static str,
    pub title: &'static str,
    /// What it does, in a few sentences.
    pub what: &'static str,
    /// What to say (or do).
    pub say: &'static [&'static str],
    /// Good to know.
    pub know: &'static str,
}

const fn new(title: &'static str, what: &'static str, explain: &'static str) -> Entry {
    Entry { kind: Kind::New, title, what, explain: Some(explain) }
}

const fn added(title: &'static str, what: &'static str) -> Entry {
    Entry { kind: Kind::New, title, what, explain: None }
}

const fn better(title: &'static str, what: &'static str) -> Entry {
    Entry { kind: Kind::Better, title, what, explain: None }
}

const fn better_see(title: &'static str, what: &'static str, explain: &'static str) -> Entry {
    Entry { kind: Kind::Better, title, what, explain: Some(explain) }
}

const fn fixed(title: &'static str, what: &'static str) -> Entry {
    Entry { kind: Kind::Fixed, title, what, explain: None }
}

/// Every change, newest first.
pub const RELEASES: &[Release] = &[
    Release {
        date: "2026-12-26",
        name: "A word is enough to put an order right",
        entries: &[
            better("Both hands hold on", "Size a window with both hands as fast as you like: he no longer loses it on the way."),
            fixed("A resting hand stays out of it", "Lying in view, it could turn a move into a resize. Now only a hand that joins in counts."),
            fixed("Windows half off the screen", "Your hands couldn't size one whose middle was outside. Now they can."),
            new("“Take a photo of me”", "He counts down over your picture and keeps the clearest of six in your Pictures folder.", "room_photo"),
            better("His camera knows more small things", "On a quick PC a finer eye finds a third more of them: a pen, a bottle, a microphone."),
            better("His ears work less", "In the other language he listened to a sentence twice. Now once will do, in a game above all."),
            fixed("A sentence after a silence", "Said softly, right after a clip without words, it could be dropped unheard. Now it isn't."),
            better("“When is the next public holiday?”", "Also “is tomorrow one?”. He knows those of all of Germany, and which only some states have."),
            fixed("“On what day does Christmas fall this year?”", "Asked after Christmas he told you next year's. Now “this year” is this year."),
            fixed("“Lösche alle Termine aus meinem Kalender”", "He only showed you the calendar. Now he asks which, as he does in English."),
            better("“Delete this appointment”", "That is the one he has just told you of. He names it and asks before it goes."),
            better("“Turn off the kitchen”, “Stecker aus”", "A room alone means its lights, and he knows plugs, sockets and lamps by more names."),
            fixed("Doing is no longer taken for asking", "An order he half knew, like “mail Max”, could end in a look at your inbox. Now it doesn't."),
            fixed("His pointer isn't taken for your mouse", "On a busy PC he could mistake one for the other, and your hand let go. Now he doesn't."),
            new("“No, Firefox”", "Any order is put right in a word: “no, Megadeth”, “I meant Hamburg”, “Spanish instead”.", "corrections"),
            better_see("“Make it 40”", "After “volume up” or “brighter” the figure alone will do. Before, he had to think about it.", "corrections"),
            better_see("“And Discord too”", "The same once more with something else: a program, a lamp, a town, a language.", "corrections"),
            better_see("“Do that again”", "Your last order once more, just as you said it. “Wrong one” makes him ask which.", "corrections"),
            better_see("“When's my alarm?” – “Make it eight”", "The alarm, timer or reminder you ask after is the one you change next.", "right_after"),
            better_see("“Type hello world”", "He types these very words into the window you are in, with Enter if you say so.", "snippets"),
            better("“Look up …”, “look it up”", "He starts looking at once, and “it” is the question you asked just before."),
            fixed("“Skip thirty seconds”", "Without “ahead”, or with the figure in words, he had to think about it. Now he simply skips."),
            fixed("“Delete that rule”", "He knew none of that name. Now the only rule goes, and of several he asks which."),
            fixed("Your hand keeps its hold", "When the webcam stopped for a moment, the hand let go of your PC. Now it holds on."),
        ],
    },
    Release {
        date: "2026-12-25",
        name: "Hand signs of your own, and hands that hold what they take",
        entries: &[
            new("A hand sign of your own", "Hold up any shape for two seconds: he learns it on the spot, and it does what you like.", "own_signs"),
            new("Your own way to click", "“Let me show you my right click”, then your sign for it. For any gesture he keeps missing.", "own_signs"),
            better_see("Show it, then say what it does", "Once he has seen your gesture he asks what it shall do. Your next words are the order.", "own_gestures"),
            fixed("Rules with two orders", "“Every day at 7 open Discord and play music” played the music at once. Now both wait."),
            new("Your friends in the call", "While he listens to your call, whoever says his name is answered, and you both hear it.", "friends_call"),
            fixed("What they say stays in the call", "His log file held their words, though he promised it would not. Now it doesn't."),
            better("His windows keep up in a call", "The one you are at draws as fast as your screen can. In a call it was thirty times a second."),
            better("His windows open sooner", "They stand after four tenths of a second instead of six, and show something after one."),
            better("Friends cost your game nothing", "Beside a game his small ear screens what is said. His large one stays off your graphics card."),
            better("Pen and target sight without a lag", "They are the mouse pointer itself now, not a picture of it that comes along behind."),
            better_see("Your mouse comes first", "Move it, and the hand that steers lets go at once. Your raised palm takes hold again.", "hand_control"),
            new("Windows go where you mean", "Throw one to the next screen, or push it to an edge for a half. A frame shows where it goes.", "hand_windows"),
            better_see("The window your finger means", "Brackets show it before you take it. A finger that slips over an edge takes no other.", "hand_windows"),
            better_see("He learns your places", "Where a program's windows usually stand, the next one goes by itself. Kept on this PC.", "hand_windows"),
            better("A carried window keeps up", "It goes with your finger itself, and one that filled the screen gets its own size back."),
            fixed("“What timers are running?”", "He had to think about it. Now he names them at once, each with the time it has left."),
            better_see("A sharper look at your hand", "A larger hand reader: your fingertips jitter less, and more of your clicks come through.", "hand_control"),
            fixed("Pointing with the thumb out", "It took hold of the window and stopped the pointer. Now only slow fingers size a window."),
            fixed("A hand that rests on the desk", "It could join in as a second pinching hand. After three seconds of rest it has no say."),
            fixed("“What am I holding?”", "The model that names it could not be loaded since 3.41.0. Now it can, and he names far more."),
            better_see("Things he has no name for", "“Where is my blanket?”, “show me my jacket”: he looks at the picture and tells you.", "room_objects"),
            fixed("“Shut up”, the first time", "Over his own voice he misheard it and talked on. Now it stops him, whoever says it."),
            better("Quiet means quiet", "Told to be quiet, he keeps his remarks to himself for five minutes. Timers still speak."),
            better("His first answer after a rest", "His voice and his ear stay in memory while there is plenty. Before, he loaded them anew."),
            better("What came in while you played", "He offers to read it: “yes”, “read them” or “what came in?” tells the newest."),
            fixed("“Moon phase tonight”", "He asked you for the hour. Now he simply tells it."),
            new("Your day, told", "“What's on tomorrow?”, “am I free at four?”, “when's my dentist appointment?”: at once.", "his_day"),
            new("An order for another day", "“Shut down the PC on Friday at ten”, “music every Monday at eight”: kept until then.", "orders_by_day"),
            new("Lists of any name", "“Make a packing list”, “put socks on it”, “are socks on my list?”: as many as you like.", "lists"),
            new("“Make it eight”", "Right after an alarm, a reminder, a timer or an appointment he knows which one you change.", "right_after"),
            better_see("“Undo that” reaches further", "Alarms, reminders and appointments you cancelled or moved come back as they stood.", "right_after"),
            better("What today holds", "“What do I have to do today?” tells your calendar, reminders and open to-dos, nothing made up."),
            fixed("“Lock the screen this evening”", "An order for later without its hour was carried out at once. Now he asks when."),
            better_see("Appointments, changed by word", "“Push the dentist back by an hour”, “when is gym?”: any entry, by its name alone.", "his_day"),
            fixed("Appointments go only after your yes", "“Cancel my meeting with Max” deleted it at once. Now he names it with its day and asks."),
            better_see("Right after a list", "“And eggs”, “take off the last one”, “cross off the milk”: he knows the list is meant.", "lists"),
            fixed("The right click by hand", "A pinch with the middle finger hardly came through since 3.64.0. Now it does again."),
            better_see("A reminder before something", "“An hour before my dentist appointment”, “a week before Max's birthday”: he knows when.", "his_day"),
            better_see("Small talk without a wait", "“Good morning”, “how are you?”, “I'm bored”: answered in thousandths of a second.", "light_talk"),
            better("Capitals and currencies", "“What's the capital of Canada?”, “the currency of Poland?”: known without the internet."),
            better("Clocks side by side", "“The time difference to Tokyo?”, “what time is it in UTC?”, “… on the west coast?”: told."),
            better("The weather of any day", "“Sunny on Friday?”, “how high is the UV index?”, “can I wear shorts?”: from the numbers."),
            better("The song that plays", "“What album is this?”, “who sings this?”, “how long is left?”: as far as your player knows."),
            better_see("Music by a wish", "“I feel like some jazz”, “play heavy metal”, “something by Queen”: no title needed.", "music_moods"),
            better("Alarms in your own words", "“I need to get up at six”, “don't wake me tomorrow”, “is my alarm on?”: he knows them all."),
            better("Feasts are days", "“Wake me at nine on New Year's Day”, “remind me on Christmas Eve”: no date needed."),
            better("Quiet for a while", "“Don't talk for an hour”, “be quiet until six”: he writes instead, then speaks again."),
            better("“One second”", "“Hold on”, “let me think”: he waits, and what he just asked you still stands."),
            better("Timers, changed and to the second", "“Two minutes longer”, “make it ten”: the same timer, told as “2 minutes and 30 seconds”."),
            better("Reminders every month or year", "“Every month on the first”, “every year on March 5th”. “What's my next reminder?” works too."),
            better_see("Your day by its hours", "“Am I free after five on Friday?”, “anything between one and three?”: only those hours count.", "his_day"),
            fixed("A day said after the hour", "“A meeting at three with Dr Mueller on Friday” was entered for today. Now it is Friday's."),
            added("Entries that repeat", "“Add gym to my calendar every Monday at six”, “… every other week”, “… every month”."),
            better("The weather at an hour", "“Will it rain at three?”, “how cold will it be at eight tonight?”: that hour, not the day."),
            better("Who sings it?", "“Who sings Hotel California?”: out of your own library, at once, else he looks it up."),
            better("Hours in every spelling", "“Three p.m. tomorrow”, “9 am CST in New York”, “how long until midnight?”: all understood."),
            new("He knows what you mean", "“Freeze the song for a sec”, “heads or tails, you decide”: any wording does it, at once.", "meaning"),
            new("Facts from Wikipedia", "“How high is the Zugspitze?”, “who painted the Mona Lisa?”: looked up while you speak.", "facts"),
            better_see("Read out, not retold", "Dates, heights and numbers of people come straight from the article, in a fifth of a second.", "facts"),
            better_see("A question goes on", "“When was he born?”, “and the Zugspitze?”, “something with rice”: he knows what you mean.", "facts"),
            new("Sums and days, worked out", "“Half of 250”, “19 percent on top of 80”, “when is Easter?”: exact, and at once.", "sums"),
            added("How long the drive takes", "“How long does it take to drive from Berlin to Munich?”: by road, with the kilometres."),
            fixed("Closing one program closed others", "“Close Chrome” could end Discord or Steam while Chrome wasn't even running. Never again."),
            fixed("What uses your memory", "He counted a program once for each of its threads: “118 gigabytes”. Now it is right."),
            added("What one program uses", "“How much memory is Firefox using?”: its true share, and how busy it keeps the processor."),
            added("Who won it?", "“Who won the World Cup in 2014?”: read out of the article on that year's, never guessed."),
            added("What did I just ask you?", "He reads back the last thing he heard from you, word for word."),
            fixed("“And tomorrow?” in a long talk", "After some twenty questions he no longer knew what the next one hung on. Now he does."),
            better("“Another one”", "After a joke, a fact or a riddle it brings the next one of its kind, not the next song."),
            better("“Okay” and “yes”", "Said when nothing waits for them, they no longer set him thinking for five seconds."),
            added("Is there an update for you?", "He looks on GitHub, and fetches it only when you say yes."),
            better("Small steps and small questions", "“A tiny bit louder”, “one tab to the right”, “how full are my drives?”: done at once."),
            fixed("A hand on its way down", "Lowering your raised hand closed it to a fist, and your music paused. Not any more."),
            fixed("The first order after a start", "His small ear could take half a minute over it. The large one takes over once it is there."),
            better_see("Pinches he used to miss", "He also sees your fingertips come together, so a click counts near the camera too.", "hand_control"),
            better_see("Windows stay in your hand", "Closed fingers that look like a fist still hold it, and nothing leaps as you let go.", "hand_control"),
            better_see("A window's size with one hand", "Hold thumb and finger closed a moment, then open them: it grows from the size it has.", "hand_control"),
            better_see("The window you mean", "He goes by where you pointed before your fingers closed, not by where they ended.", "hand_control"),
            fixed("A hand that rests on the desk", "It took the pointer from the hand that points. Now the one that works steers."),
            better_see("Every screen has a way of its own", "Showing him your screens may be as rough as pointing is: he no longer turns it down.", "hand_aim"),
            better_see("The pointer without the rings", "It goes as far as your finger, near or far: 36 centimetres are the main screen.", "hand_aim"),
            better_see("Hands close to the camera", "Right before the lens, or half out of the picture, your hand is found and its sign read.", "hand_control"),
            better_see("Near or far, it points the same", "Your palm tells him how near your hand is: he knows in centimetres where your finger is.", "hand_aim"),
            better_see("Every edge from right before the lens", "Close to the camera he sees little of the room, and the pointer still gets everywhere.", "hand_aim"),
            better_see("A calm and quick pointer", "It follows a slow finger at once and hardly trembles, however close your hand is.", "hand_aim"),
            better_see("Your screens want showing once more", "What he kept before were no centimetres. He asks you after your hand has steered.", "hand_aim"),
            better_see("Rings from the bottom up", "Held where the camera sees it at the lower corners, your hand is seen at all of them.", "hand_aim"),
            fixed("Rings that would not close", "They asked you to hold your finger stiller than an arm in the air can. Now they don't."),
            fixed("The top left corner", "A hand passing through it opened KDE's overview, and your pointer stood still. Not any more."),
            better_see("The ring says what is missing", "It tells you when the camera sees no hand, or a hand and no finger that points.", "hand_aim"),
            fixed("The pointer slid away by itself", "Whenever he misjudged how near your hand is, and when you moved your head. Now it rests."),
            better("Your raised hand takes hold", "One blurred picture no longer starts the third of a second over again."),
            new("When school starts, what comes next", "“When does school start tomorrow?”, “what do I have next?”, “when is my next exam?”: he knows.", "school_hours"),
            new("He asks for what is missing", "“Set a timer.” “For how long, Sir?” “Ten minutes.” He used to guess the rest.", "asks_for_detail"),
            new("Music for a mood", "“Play something calm”, “some jazz”, “Christmas songs”: from your own playlists first.", "music_moods"),
            new("Jokes, riddles and facts", "Hand-picked, and none twice before all were told. He takes your guess at a riddle too.", "light_talk"),
            better_see("Appointments you tell him of", "“I have a dentist appointment on Friday at three.” He offers to enter it in your calendar.", "asks_for_detail"),
            better("The weather anywhere, at once", "“Will it rain in New York tomorrow?”, “is it cold this weekend?”: told without a wait."),
            added("Two questions in one breath", "“What's the weather and what time is it?” Both are answered at once, without the model."),
            added("Is it on?", "“Is night light on?”, “are the subtitles off?” He looks, and offers to switch it on."),
            added("Your lists read back", "“What's on my shopping list?”, “what did I note yesterday?”: he says what is still open."),
            added("Restart a program", "“Restart Discord” closes it and opens it again."),
            added("The program you just closed", "“Reopen the last program I closed” brings it back."),
            added("What did I just download?", "He names the newest file and how long it has been there, and offers to open it."),
            added("What date is that?", "“What date is next Friday?”, “what day is the 3rd of March?”: told without a calendar."),
            added("How long the PC has been on", "“What's my uptime?”: how long, and since when."),
            added("Do not disturb", "“Turn on do not disturb” holds back your desktop's messages until you turn it off again."),
            added("The next bus", "“When does the next bus leave?” looks at the nearest stop where buses call."),
            better("Reminders for a day", "“Remind me tomorrow to call Max” is at nine, “in the evening” at seven."),
            better("A remark and “remind me”", "“I have to call Max, remind me at five”, “… remind me an hour before”: he knows of what."),
            better("Dinner at eight is in the evening", "So are the film, the concert and the party, in your calendar and in your reminders."),
            better("Times said in words", "“Move the training to Friday at half past four”, “from three to five”: read as you say them."),
            better("Stories and poems", "What he is to make up he writes in one go. It is never looked up on the web any more."),
            better("Everyday orders without a wait", "“Did anyone message me?”, “play that again”, “is my Minecraft server up?”: done at once."),
            fixed("Words that went missing", "What stood between two stars in an answer, like the title of a film, was neither shown nor said."),
            fixed("Wikipedia answers him again", "It turned him away, so many questions of knowledge were answered from memory alone."),
            fixed("Answers beside the point", "A page of search results that has nothing to do with your question is no longer read out."),
        ],
    },
    Release {
        date: "2026-12-24",
        name: "Pointing at your screens, gestures of your own and a new chess board",
        entries: &[
            new("Twelve more songs with their own show", "From Painkiller to Drink, each has a stage, a hero and lettering made for it alone.", "party_lyrics_twelve"),
            better_see("What the sung word does", "A saw cuts it, a card turns over, beer rises in it or a sword is drawn under it.", "party_lyrics_twelve"),
            new("Show him where your screens are", "Point at a few rings once, and the pointer goes where your fingertip is, on every screen.", "hand_aim"),
            new("He learns how you point", "Your clicks teach him more, and if the camera is turned he sees it and allows for it.", "hand_aim"),
            better_see("Gestures without delay", "He reads your hand in every picture and takes hold in a third of a second.", "hand_control"),
            better("The pointer keeps up with your hand", "On a quick way it runs 50 ms behind your finger, not 70, and it stops where you stop."),
            better("The right gesture", "In test films, wrong clicks while pointing fell from 33 a minute to under one."),
            added("Two more hand signs", "Four fingers and the little finger. Give each a deed on the page of your gestures."),
            new("A chess board as on chess.com", "Its colours, marks and arrows, what each side has taken and every move beside it.", "chess"),
            new("Eleven chess opponents with their Elo", "From Toby at 250 to J.A.I. at 2200. Pick one from the list, by name or by Elo.", "chess"),
            new("Chess puzzles", "2,991 positions from real games. Find the best move; the next one fits your own puzzle rating.", "chess_puzzles"),
            added("Chess by the clock", "From one minute a side to thirty, with seconds a move adds if you like. Blitz is five."),
            added("A chess move made ahead", "Make it while the other side thinks: it is played the moment it is your turn."),
            new("Every chess move judged", "When a game is over: brilliant, best, mistake or blunder, what it cost and what was better.", "chess_review"),
            new("How accurately you played", "Both sides in percent, and a graph of the whole game. A click on it goes there.", "chess_review"),
            new("Bring a game from chess.com", "Copy it there, press Ctrl+V on the board and look through it. Yours goes out the same way.", "chess_review"),
            new("Who stands better", "A bar beside the chess board shows it, and he tells you when you ask.", "chess_review"),
            better_see("Play on from any move", "Take a finished chess game up again at the move where it went wrong.", "chess_review"),
            added("The opening's name", "Beside the board stands what you are playing: 3,800 lines, from the Italian to the Orangutan."),
            added("The sound of the pieces", "Wood on wood for every chess move, a note for check. Off with one switch under LOOK."),
            new("Chess arrows and marked squares", "Draw them with the right mouse button. Shift, Ctrl and Alt give you other colours.", "chess"),
            new("Your own chess board", "24 boards or any two colours, and eight sets of pieces or pictures of your own.", "chess"),
            new("Chess pieces that glide", "At chess.com's speeds, or livelier. Taken pieces fade, and the end is marked on both kings.", "chess"),
            added("Look back through a chess game", "The arrow keys or a click on a move show the board as it stood then."),
            added("Chess for two at one PC", "Play a friend beside you. J.A.I. keeps the rules and writes the moves down."),
            fixed("Chess games that stood still", "A review that never came, and an opponent that never moved after another game was shown."),
            fixed("Your own chess game is safe", "“Play from here” in a puzzle replaced it, and “next” during a solution solved that one too."),
            better("J.A.I. plays stronger chess", "He looks much further ahead now, in a second and a half at the most."),
            new("Make every gesture your own", "See each one as a drawn hand, change it with a click or show J.A.I. a new one.", "own_gestures"),
            new("Gestures with several steps", "Signs one after the other, both hands at once, or a shape you draw in the air.", "own_gestures"),
            new("Gestures by voice", "“When I make a fist, open Spotify” adds one. With “when I do this” you show it to him.", "own_gestures"),
            new("Your hand is the mouse", "Point, click, double-click, right-click, drag and scroll without touching anything.", "hand_control"),
            new("Pick up windows", "Pinch a window and carry it. Pull your fingers or hands apart to make it bigger.", "hand_control"),
            new("Holograms in your hand", "Pinch a 3D model, the Earth or his mind and turn it in the air. Two hands size it.", "hand_hologram"),
            new("Target practice", "Shoot targets with a pinch or the mouse. He learns from every shot where your finger points.", "target_practice"),
            new("Translate what you point at", "Your finger or the mouse on some words: “translate that”, “read that to me”, “copy that”.", "point_words"),
            new("Shut the PC down at a time", "“In half an hour”, “at 23:00”: he shut down, slept or locked it at once before.", "power_later"),
            fixed("The alarm is set before the PC sleeps", "“Set an alarm for 7 and put the PC to sleep” did only the second half."),
            better("Times said in words", "“Half past six”, “halb sieben”, “an hour and a half”: for alarms, reminders and timers."),
            fixed("“At 3” is by day", "A reminder or an appointment at 3 was put at three in the night."),
            better("Timers for something", "“Ten minutes for the pasta” gives the timer its name."),
            fixed("“Mach um 22 Uhr die Musik aus”", "With the time right after the verb he looked for a program called “22 Uhr die Musik”."),
            better("Reading your screen takes less", "He reads the part that changed, and has a tenth of one core for it at most."),
            new("When this is done, do that", "“When the download is done, shut down the PC”, “stop the music after this song”.", "when_done"),
            better_see("“No, when it's done”", "Asked whether to shut down in the middle of a download or a build, you can answer that.", "when_done"),
            new("Screens off by word", "“Turn off the screens”, or “… when the film is over”. A touch of the mouse brings them back.", "screens_off"),
            better_see("Hand control rebuilt", "Your hand is read in every picture, also with both hands up, and a lost one is found at once.", "hand_control"),
            better_see("The pointer gets to every screen", "Hold your hand at the edge of the camera's picture and it runs on, to the screens out there.", "hand_aim"),
            better_see("The rings show your hand", "Beside each one you see what the camera sees. One where it sees no hand is left out sooner.", "hand_aim"),
            better("Closer behind your finger", "The pointer trembles less, goes in finer steps and stays closer behind a quick hand."),
            fixed("Clicks you did not make", "A thumb that only lies near the finger is no pinch: in the test films half as many."),
            fixed("Skipping a song by hand", "Sonora did not always hear your swipe. And a second fist resumes just what the first one paused."),
            better("Camera orders in more words", "“Activate the room camera”, “camera off”, “keep an eye on my room while I'm gone”."),
            better("A yes needs no name", "After a “Shall I …?” of his, your yes or no counts without his name for twenty seconds."),
            better_see("Hands from odd angles", "A second finder knows your hand from the side too, so he loses it less often.", "hand_control"),
            better("Quick pictures by dim light", "While your hand steers, the webcam keeps its full speed in the evening too."),
            fixed("A hand that was gone for a moment", "It is found again wherever it comes back. While he showed you the rings it was refused."),
            better("Two hands, no jerks", "Your other hand is looked for on the side. What you hold never waits for it."),
            fixed("Your hand goes first", "Its pointer waited behind every other program, and a busy PC did not see a raised hand."),
            better("Orders with a reason", "“Pause it, my mom is calling”, “close Discord, it's lagging”: he does it at once."),
            better("One verb for several things", "“Open Discord and Spotify”, “send Discord to the left and Chrome to the right”."),
            better("Skip one alarm", "“Cancel my alarm for tomorrow” leaves the other days. “Move my alarm to 8” moves it."),
            better("Alarms and reminders on a date", "“Wake me on January 3rd at 9”, “on school days at 6:30”, “remind me every evening at 7”."),
            better("Longer timers", "“Add two minutes to the timer” also when it has rung, or “take a minute off the pizza timer”."),
            better("Mail from one sender", "“Did I get an email from Amazon?” looks for theirs, read or not."),
            better("What you downloaded", "“Open the file I downloaded yesterday” finds it, “what's in my downloads?” opens the folder."),
            fixed("A timer beside a game", "It had all of J.A.I. drawn 180 times a second, and the game lost 5 % of its pictures."),
            better("Lighter windows", "The radar, the simulation lab, gauges and bars take a third of the pictures they took."),
            better("New folders where you say", "“Make a new folder called school on the desktop” puts it there."),
            better("Sums in passing", "“So what's 9 times 9 again?”, “can you work out 15 percent of 80?”: answered at once."),
            fixed("Talk is not an order", "“It rained all day yesterday” looked up the weather, and “restaurant” the traffic."),
            fixed("Messages said in your words", "“Tell Tim on WhatsApp I'm late” and “text dad and say I'm done” are written now."),
            fixed("“Don't stop listening”", "It switched his ear off, as did talk of someone who stopped listening to a song."),
            fixed("Your speakers by name", "On Linux his voice moves to the speaker you choose. It had always stayed where it was."),
            fixed("Crashes while starting", "A sound device another program had left half set up could end him. And quit is heard at once."),
            better("Answers without a wait", "What he has said before is kept ready on your disk, so a common answer begins at once."),
            better("A lost hand is found sooner", "With no hand in the picture he looks for it in two ways at once, not one after the other."),
            better("The weather, told at once", "“Will it rain tomorrow?”, “how warm is it?”: he reads the forecast out without thinking first."),
            fixed("A question among several orders", "“What's the weather and what's on my calendar?” is answered whole, not with “Done, Sir”."),
            new("Guess the song", "“Song quiz”: he plays twelve seconds of a song of yours, and you say what it is.", "song_quiz"),
            fixed("Your friends in a Discord call", "“Listen to the call” heard nobody on Linux, and gave up if nobody was speaking yet."),
            better("Minecraft on Linux", "Prism, Modrinth, LabyMod and more: he reads their crashes and copies your worlds once a week."),
            fixed("Orders to your Minecraft server", "It was sent “on my server” as well. And a server you name is asked, not your own."),
            fixed("Which mod Fabric misses", "He knows it from the short lines too, where only the mod's id is named."),
            fixed("Corrections in one breath", "“Open Discord, no, I meant Spotify”, “5 minutes, no, make it 10”: he does what you mean."),
            fixed("Reminders from while he was off", "They were dropped when he started, before he could say them."),
            fixed("Only the one you name", "To cancel a reminder or delete a macro could take another with a name like it."),
            fixed("Only files you have marked", "With nothing marked, “move these files” took those you had copied last."),
            fixed("Homework without WebUntis", "“What homework is left?” shows what itslearning has when WebUntis does not answer."),
            fixed("Your study plan in the calendar", "Added twice it stood there twice, and today's hour could be over already."),
            fixed("Flashcards keep to their deck", "After the first answer a quiz went on with the cards of every deck."),
            fixed("Formulas as you write them", "CoCl2 and SnO2 were taken for other substances and weighed wrong."),
            fixed("Millions and dates in his voice", "“$3.5 million” became three dollars and fifty cents, “am 21. November” two sentences."),
            fixed("A new project only when you ask", "“Start the project timer” made a folder for a new program."),
            fixed("What a stopped command had started", "A server or a build of the Workshop ran on when its command was ended."),
            fixed("Tiling keeps to one desktop", "“Tile my windows” fetched those of your other virtual desktops too."),
            fixed("Background films that will not play", "One he can't show was read for ever, and its sound went on with nothing drawn."),
            fixed("A step on YouTube", "“Skip two seconds” did nothing and was called done. Five seconds is the least."),
            fixed("A layout he does not know", "“Load my TV layout” opened one of his own instead of saying so."),
            fixed("When he may speak", "“Mute Discord while I'm gaming” silenced J.A.I. instead, for good."),
            fixed("Keys go to your program", "On KDE “new tab”, typed in his window, was pressed into his window."),
            fixed("What you said a while ago", "“What did I say two minutes ago?” could answer with that very question."),
            fixed("Prices without a dot", "“€ 1299” was read as 129 euros, and he told you of a deal that was none."),
            fixed("Wi-Fi codes", "A password with a semicolon or a backslash in it came out wrong."),
            fixed("Sites left out of research", "He skipped every address that ends like x.com: Phoronix, Vox, Netflix."),
            fixed("Faults said as they are", "On Linux a missing permission was told as “Windows refused that”."),
            fixed("Discord breaking off", "A large message that came as he said he is still there broke the connection."),
            fixed("Sums with a million in them", "“5 million divided by 2” and “two hundred plus fifty” glued their numbers together."),
            fixed("1,200 euros are 1,200 euros", "Your expenses booked 200, or 1.20. And a question with a price in it is no expense."),
            fixed("Undo takes the right file back", "With another file opened since the edit, “undo that” restored that one instead."),
            fixed("Ben is not Ruben", "On WhatsApp a part of a name was enough to pick somebody else."),
            fixed("The numbers of your contacts", "A stranger of the same name on WhatsApp could replace the number you had saved."),
            fixed("Answers he kept back", "One that differed from the last in a word was dropped, and he said nothing had changed."),
            fixed("The latest mail from one person", "He took the newest of all, whoever had sent it."),
            fixed("Pictures that came together", "Of an album on WhatsApp only the last picture of each second was kept."),
            fixed("Another part of the same video", "It was called ready, but the file was the one you had already."),
            fixed("“Schreibtisch aufräumen”", "He would have tidied your downloads. He names the folder now before he asks."),
            new("One monitor goes dark alone", "“Turn off the left monitor”, “black out the side monitors”. A click on it lights it again.", "screens_off"),
            fixed("The monitor you name", "“Dim the left monitor” dimmed them all, and on KDE monitor 2 and 3 were mixed up."),
            better("Subtitles in time", "Behind a fullscreen film a line came up to half a second late. Now it shows at once."),
            better_see("A plain order costs no frames", "“What time is it?” in a game is heard beside the graphics card now, and answered sooner.", "game_frames"),
            new("“Do you see my hand?”", "He tells you how well he does, or what stands in the way of your gestures.", "hand_control"),
            fixed("One monitor by a number", "\"Dim the right monitor to 40 percent\" dimmed all three. \"To forty\" works as well."),
            better("Steam's downloads count too", "“Tell me when my download is done” waits for what Steam fetches as well."),
            better("Several orders at a time", "“In half an hour pause the music and lock the PC” does both, not only the last one."),
            fixed("The right days in your calendar", "“On 12 May” and “this weekend” are read as those days, not as today or the whole week."),
            fixed("“Tonight at 8” is 20:00", "The appointment was entered at 08:00, and “tonight at 5” at 05:00."),
            fixed("The right appointment", "Moving or deleting “Art” no longer catches “Party”: whole words decide."),
            fixed("School, truly read", "WebUntis stays signed in, and when it is silent he says so instead of “no exams”."),
            fixed("Old homework is not new", "After one reading of itslearning that failed he announced all of it again."),
            fixed("“I have to do my homework”", "It asks for nothing. “What homework do I have?” shows what WebUntis has as well."),
            fixed("“Open itslearning”", "It opens your school's page instead of telling you what is new there."),
            fixed("Not everything with rain is weather", "He searches for “Purple Rain” itself, in the language you ask in."),
            fixed("“How far is it to my school?”", "He goes by the places you saved. “Frankfurt am Main” is one city, not a stop called Main."),
            fixed("The Earth goes where you ask", "Another place, another flight or closing it ends the flight it was following."),
            fixed("Models in their real size", "Measuring, exporting and the printer's check go by it for downloaded models too."),
            fixed("Parts a model does not have", "“Make the helmet glow” on a model of one piece: he says so and changes nothing."),
            fixed("The disk map on Linux", "It measures the drive you ask for, without the other drives and the system's own folders."),
            fixed("An update proves itself first", "The new version is tried before it takes his place, and the last good one is kept."),
            fixed("Settings that cannot be read", "They are set aside before he starts with fresh ones, so nothing is lost."),
            fixed("Ticks in a kept window", "What you ticked or added to a list is still there after a restart."),
            fixed("Dictating into a terminal", "On Linux it types there now. “Delete that” takes back the whole of a long sentence."),
            fixed("Programs you want to keep", "One that lives only in the tray was closed all the same."),
            fixed("“Lock my screen after five minutes”", "That locked it at once. It sets the automatic lock, and switches it on where it was off."),
            fixed("“After ten minutes” is a time", "“Open the mixer after ten minutes” had opened it at once. Now the order waits."),
            fixed("Forgetting", "He forgets only what you name, and says so when he never knew it."),
            fixed("Watched pages and prices", "A long feed no longer announces old entries, and stopping number 1 leaves number 10 alone."),
            fixed("Research reads numbers right", "1,500 and 1500 are the same, so sources that agree are no longer called at odds."),
            fixed("What a guest does", "It is not learnt as a habit of yours, and accounts that could not be read are read again."),
            fixed("The Workshop asks first, always", "Scripts, “git stash” and commands hidden inside other calls had run without a question."),
            fixed("A “yes” answers what he just asked", "Not a question from long ago, and not a card that came up quietly meanwhile."),
            fixed("Guests stay guests", "From a guest account nobody answers your questions, sees your selection or fills your log."),
            fixed("Weather for the day you name", "“The day after tomorrow” was tomorrow, and a day further off an absurd number."),
            fixed("“Can I ride tomorrow?”", "The ride advice judged every later day by the weather of the next six hours."),
            fixed("Percent and thousands", "200 plus 15 percent is 230, and 1.250 in a German sentence is more than a thousand."),
            fixed("Replies to a group chat", "He says that “reply that …” goes to the whole group before he sends it."),
            fixed("Two contacts of one name", "He names both and sends nothing, where he took the first of them."),
            fixed("“Skip” in a quiz", "It skips the question, not your music. “Passive transport” is an answer, not a pass."),
            fixed("Nothing is written over", "A second clip, a tidied file and the backup of a second world get names of their own."),
            fixed("Answers on your phone", "Each question gets its own answer, and what he sends after a restart arrives."),
            fixed("Hold to talk on your phone", "Let go before the microphone was open, it kept on recording."),
            fixed("Lyrics of the right song", "Not another artist's song of the same name. A paused song gets its words too."),
            fixed("Auto-replies", "He says truly whether he answers for you, and whom he answered."),
            new("Draw with light on your screen", "Over whatever it shows, by hand or mouse. Rest at a line's end and it is put right.", "light_pen"),
            new("Put that over there", "Point at a window as you say it, then at a place. “Close that” means the same window.", "hand_that"),
            added("Models spin on", "Give a 3D model a flick, with the mouse or your hand, and it turns on until it comes to rest."),
            better_see("Turn it again and again", "The pointer goes back to where you took hold, so the next pinch finds the model there.", "hand_hologram"),
            fixed("A pinch on the empty board", "It dragged his whole board away for a moment. Now it carries only the core."),
            fixed("An OK sign that clicked", "Held up by itself it pressed the mouse button, though your hand was not steering."),
            fixed("The camera after the rings", "If he wasn't watching before, he stops again once he knows where your screens are."),
            fixed("Hand control stays off", "Switched off while no camera was plugged in, it was on again after the next start."),
            fixed("The hand's pointer on Windows", "It missed with a screen left of or above the main one, and two pinches were three clicks."),
            new("Deafen me in Discord", "He presses Discord's own mute and deafen, so your friends see it as well.", "call_mute"),
            fixed("“Shut up” leaves your music on", "It silences him. Music stops only if he was the one who put it on."),
            fixed("“Shut up” while he talks", "Said over his voice it still paused your player. It no longer does."),
            fixed("“Unmute me” in two calls", "You are heard in both of them again, not in Discord alone."),
            fixed("Your webcam in Discord", "Pictures of a second webcam he looks through no longer get into J.A.I. Camera."),
            better("Far lighter on your PC", "At rest he takes a sixth of the processor time he took and half the graphics power."),
            better("Quiet behind your windows", "Where they cover him he draws next to nothing, and your graphics card goes idle."),
            better("He begins to speak sooner", "A sentence starts a fifth earlier. After a start his voice is ready in 3 seconds, not 8."),
            better("Less memory", "He needs 400 MB less, and hands back what a busy minute had taken."),
            better("One small look instead of many", "Every 5 seconds he woke all your processor's cores to list programs. He no longer does."),
            better("He writes things down at once", "Nothing he does waits for your disk any more when he remembers something."),
            new("He knows whether you mean him", "Talk with your friends while he speaks: he pauses, and goes on if it was not for him.", "meant_for_him"),
            better_see("His name anywhere in a sentence", "In front, in the middle or at the end, with or without a comma, and with talk around it.", "meant_for_him"),
            new("Hold on, go on", "“Hold on” keeps him quiet in the middle of an answer. “Go on” has him finish it.", "hold_on"),
            new("Up for a moment", "Tell him you are off to the toilet or to eat: a video waits, your music plays on.", "step_out"),
            better("Orders he had to think about", "“Update”, “how far is my timer” or “open your camera” now happen at once."),
            fixed("Orders he misheard", "“Learn my faith” is your face, and an order you say twice is carried out once."),
            better("Party orders", "“Let's get the party going” starts it, and “party diricks” is heard as party lyrics."),
            better("Your own protocols' phrases", "One that starts with “the party is over” starts with “the party's over” as well."),
            added("A pink theme", "Neon Rose. “Make the interface pink” and “rose” used to give you the red one."),
            fixed("The core's settings beside a game", "What you changed while the orb stood alone was lost."),
            better("Alarms on the day you name", "“Every weekday”, “on Saturday” and “tomorrow” count, as do “quarter to 7” and “7 tonight”."),
            fixed("Stopping a wake-up with music", "“Turn off the alarm” ends the one that rings. It used to cancel every alarm you had."),
            fixed("Snooze knows what it was for", "The alarm that comes back still tells you why, and plays what it was to play."),
            fixed("“Pause” and “next” find what plays", "They go to the player you hear, not to one that only stands open."),
            fixed("The song by the artist you name", "He took another artist's song of the same name if that one was in your library."),
            fixed("“Undo that” after “mute”", "Every output is heard again, not the main one alone."),
            fixed("“Undo that” leaves the rest alone", "It takes back his last change, not what you have set by hand since."),
            fixed("“Reset the colours” is about colours", "It wiped your address, the voice lock, the quiet hours and your wallpaper as well."),
            fixed("Themes called “My …”", "They were saved and could never be worn. Saving the one you wear again shows at once."),
            fixed("The orb more or less transparent", "“Make the orb more transparent” changed nothing."),
            fixed("The right window by its name", "A browser tab about a program is no longer taken for the program itself."),
            fixed("Windows that stepped aside", "They come back even if you have gone to another virtual desktop meanwhile."),
            fixed("Push-to-talk with the microphone off", "What you said was thrown away the moment you let go of the key."),
            fixed("“Yes” in another voice", "With the voice lock on, an answer from somebody else in the room could confirm an order."),
            fixed("“Don't listen until 7”", "It ends at 7, also if your PC slept in between."),
            fixed("“At 2 tonight” is in the night", "An order put off to the small hours was carried out the next afternoon."),
            fixed("Orders your PC slept through", "He tells you of them. He used to carry them out as it woke, hours late."),
            fixed("His language model comes back", "After a failed start or five crashes in a long session, nobody restarted it any more."),
            fixed("Silent after a focus session", "If he was restarted in the middle of one, he answered in writing alone from then on."),
            fixed("Reminders with a day and a time", "One he wrote down himself for “tomorrow 9:00” was refused."),
            fixed("“Stop the timer” means the timer", "With a stopwatch started after it, the stopwatch stopped and the timer rang."),
            fixed("“Schule” and “commute” are words", "He took them for a mistyped “schedule” and “computer” and answered something else."),
            better("A lost hand steers on", "Out of sight for up to two and a half seconds? No raising your palm again when it is back."),
            better("Your real hand goes first", "Where he doubts that something is a hand, a clear one beside it takes over the pointer."),
            better("Even less to do beside a game", "He no longer goes through your files then, and looks far less at what runs and is copied."),
        ],
    },
    Release {
        date: "2026-12-23",
        name: "Eyes for J.A.I., smoother games and rock shows",
        entries: &[
            new("He sees you at all times", "Say “start watching” once. He needs no window, and stops when you say “stop watching me”.", "room_camera"),
            new("How many fingers am I holding up?", "He counts them, and tells you what you hold in your hand, wear or do.", "camera_questions"),
            new("Steer the PC with your hand", "Hold up an open palm, then point, pinch, swipe or close your hand.", "hand_control"),
            new("One camera for him and Discord", "He keeps watching while you use the same webcam in a video call.", "camera_share"),
            new("Was anyone in my room?", "He notes when you leave and return and who comes in, in words and never in pictures.", "camera_memory"),
            better_see("One webcam is enough", "He sees you leave, return, sit, stand and wear your headset, with nothing to teach first.", "camera_triggers"),
            better_see("A new Room camera window", "Your outline and hands in lines of light, what he reads in them and what just happened.", "room_camera"),
            better("Many more things", "He tells 365 kinds of everyday things apart instead of 80, and finds small ones more often."),
            better("Your video waits for you", "What you watch pauses as you leave and plays on when you return, unless you tell him not to."),
            better("Camera rules in either order", "“Pause the music when I leave the room” sets the same rule as the other way round."),
            better("No more “say this, say that”", "He tells you how things are or asks, and your yes is enough. He never teaches you a phrase."),
            fixed("Camera format unsupported", "His own small camera window held the webcam. Now all his views share one picture."),
            fixed("The orb stays under your mouse", "Dragged during a call, the big orb trailed your hand by a tenth of a second."),
            fixed("Roblox is a game too", "With Sober open he took it for an ordinary app. Now he spares it as he does the others."),
            better_see("Smoother games", "Beside a game he draws far less and keeps talk in the room off the graphics card.", "game_frames"),
            new("How are my frames?", "Ask for your frame rate, what slows the game down and how your last game ran.", "game_frames"),
            new("Chess against J.A.I.", "Say your moves or click them. Three levels, hints and take-backs, and the game is kept.", "chess"),
            new("Mute me in Discord", "He mutes just your microphone in the call and still hears you. It ends with the call.", "call_mute"),
            new("Does it run on Linux?", "Name a game and he checks Steam, ProtonDB and the anti-cheat list.", "linux_games"),
            new("Screenshots by voice", "He takes your monitor, the window in front, one monitor or all of them.", "screenshots"),
            better("“Close that”", "It means the window he opened last, not the program you used before."),
            better("Apps by what they are for", "“Start Roblox” opens Sober. If no name fits, he offers the closest app."),
            better("Party mode", "“Let's party” starts the party lyrics, and “party mode” does unless a protocol has that name."),
            better("Fewer misheard orders", "He understands “was 5 plus 5”, “OpenKitty” and “move the party lyrics back to monitor one”."),
            better("Pairing mode", "“Pairing mode” alone shows the code for your phone."),
            fixed("Discord no longer crashes beside him", "Pausing music in a screen share with sound made Discord crash. His silence set it off."),
            fixed("Fewer questions to the sound server", "He asked it several times a second. Now he listens for changes, which spares every program."),
            fixed("Apps he starts stay open", "On Linux they no longer close with him when you close J.A.I."),
            fixed("Windows opening again", "His views stood up again and again while the monitors slept."),
            fixed("Parts of the desktop", "On a busy PC he no longer offers to close KDE's own programs."),
            better_see("A consistent voice", "His private English voice stays consistent across numbers, longer replies and night mode.", "private_voice"),
            fixed("Close a finished timer", "After a timer rings, “close that window” dismisses it. Start runs the same countdown again."),
            new("Thirteen rock shows", "From a burning house on a lake to an astronaut in orbit, each song has its own scene.", "party_lyrics_rock"),
            better_see("Money for Nothing", "The words switch between block letters and pink marker on a curved CRT television.", "party_lyrics_rock"),
            added("Master of Puppets", "The album cover fills the stage. If it is missing, strings hang over a field of crosses."),
            fixed("Party Lyrics export on Linux", "A video can render while the HUD is open on an NVIDIA desktop."),
            new("A card for every word", "In Ace of Spades each word slides in from the side. The refrain deals all four aces.", "party_lyrics_deal"),
            better_see("More of each song's own effects", "Signature effects lead at least three lines out of four, including the title refrains.", "party_lyrics_shows"),
            better_see("Quicker changes in the mix", "The mix changes with each sung line and at phrase breaks in longer lines.", "party_lyrics_rotation"),
            fixed("A clear intro", "Party Lyrics skips artist and song title labels that were timed as sung words."),
        ],
    },
    Release {
        date: "2026-12-22",
        name: "Private voice, object tracking and music videos",
        entries: &[
            new("A story for It's me, It's Verity", "A paper bird asks a talking radio a question. Then the radio starts asking its own.", "party_lyrics_verity"),
            better_see("A gentler voice", "The natural mix softens the treble and lets quiet syllables fade more gently.", "private_voice"),
            better_see("Bohemian Rhapsody", "Follow a path of piano keys into a storm and watch the stars form a crown as the song ends.", "party_lyrics_shows"),
            new("Twelve more shows for Focus", "Party Lyrics now has a show for all 84 songs, from N.I.B. to War Machine.", "party_lyrics_focus"),
            better_see("Seventy Party Lyrics shows reworked", "The scenery follows each song and the lettering changes as verses give way to the chorus.", "party_lyrics_shows"),
            better_see("Hells Bells in the belfry", "A bronze bell swings between arched windows, beside the words or below them on a phone.", "party_lyrics_shows"),
            better_see("A closer voice", "His private voice sounds brighter, with less lingering echo and clearer word endings.", "private_voice"),
            fixed("German pronunciation", "Short German replies about devices and object locations stay in German."),
            fixed("Hologram labels", "Open Back in Black mid-song and both labels appear with the armour on the first frame."),
            new("A private voice", "Give J.A.I. a voice from a local sample. His replies sound close, with no added echo.", "private_voice"),
            new("Show me where my mouse is", "Find and highlight objects across cameras. Recall where and when he last saw them.", "room_objects"),
            new("Export a song's party lyrics", "Save the full show with music as a 1080p video in Downloads.", "party_export"),
            new("Fairy from the pier to the last page", "Follow both characters through a continuous 3D story with words built into the world.", "fairy_film"),
            better_see("Inside the reactor", "In Back in Black, the reactor powers a holographic breastplate and a moving gauntlet.", "party_lyrics_shows"),
            fixed("Which lights", "Ask about the lights at home or switch the HUD's edge light separately."),
            new("Room camera", "Watch a Tapo and a USB webcam together. Aim the camera, follow a person or find an object.", "room_camera"),
            new("Camera triggers for protocols", "React when you stand, sit, leave, return or put your headset on or take it off.", "camera_triggers"),
            new("Smart home", "Control selected Shelly, WLED and Home Assistant devices on your local network.", "smart_home"),
            better_see("Back in Black on the visor", "A red and gold visor tracks each word above a glowing reactor for the whole song.", "party_lyrics_shows"),
            fixed("Return times", "Saying when you'll be back leaves your sound and schedule alone."),
            fixed("Opening a video", "He gives the browser time to show all your tabs before picking one."),
            new("Everyday context", "Going to bed, taking a call or needing quiet can change what he does with the music.", "everyday_context"),
            new("YouTube in your browser", "He picks from open videos first, then recommendations, and can drive the player.", "youtube_player"),
            new("Quieter replies", "A window opening can be enough. He can also give a short, varied reply.", "quieter_replies"),
            better("Follow-up questions", "A short follow-up can use the last lookup without learning a permanent order."),
            fixed("Sleep questions", "He tells bedtime apart from asking how much time you have until you get up."),
            fixed("Pausing a song", "The words, lighting and effects hold still. Seek to another line or resume from there."),
            better("Lighter party lyrics", "J.A.I. reuses drawing work and skips browser tabs while following the music player."),
        ],
    },
    Release {
        date: "2026-12-21",
        name: "Making things, everyday questions and lighter games",
        entries: &[
            better("Lighter speech", "J.A.I. uses less CPU time to speak with the same voice while you play."),
            better("Earlier answers", "He can start speaking at a natural pause while the rest of his answer is still coming."),
            fixed("Checking each action", "He checks later sentences too before saying he opened an app or paused your music."),
            fixed("Gaming with J.A.I.", "Your game keeps the keyboard when J.A.I. starts."),
            better("Fullscreen games", "His voice stays on. His animation moves to a second screen or pauses on a single screen."),
            better_see("Speaking light", "A bright line and finer strands move with his voice in the colours of your theme.", "voice_waves"),
            better_see("Faster lyric changes", "Automatic styles change every one or two sung lines, even in custom shows. A named style stays.", "party_lyrics_rotation"),
            fixed("Centred lyrics", "Lyrics sit in the middle, even in narrow layouts. Hells Bells leaves room for its bell."),
            better("Hells Bells", "A bronze bell swings and the clapper follows each strike, even after you skip ahead."),
            fixed("Maximised apps", "Windows open in front. Only “show me your brain” moves the app aside, then puts it back."),
            better("Numbers in words", "Try “How many minutes are in two hours?” in English or German for an immediate calculation."),
            better("GitHub quick start", "The shorter README links straight to both installers and the full guide."),
            new("ESP32 serial monitor", "Read the board's output and graph the last 60 samples of each measurement.", "esp32_monitor"),
            fixed("Open from the tray", "The 3D print desk and ESP32 workbench now open even if the main window has never been shown."),
            fixed("Spoken filament names", "PLACF and PLA CF now update the PLA-CF spool and leave plain PLA alone."),
            fixed("Board IDs and spool prices", "J.A.I. no longer fills in unknown board IDs or missing prices from a similar request."),
            better("Filament estimates", "Try another weight or price per kilo on the open estimate. Saved stock stays the same."),
            fixed("Weighing a spool", "“Wiegt” now needs the empty spool weight, just like “weighs”."),
            fixed("Switch styles by voice", "“Switch to the next style” and “turn the word effects back on” now act on the lyrics."),
            fixed("Keep playing beside the lyrics", "On two screens the game keeps the keyboard when lyrics open. Click the words to use their keys."),
            better("A lighter Highlighter", "When the printed page hides everything behind it, J.A.I. skips that hidden work."),
            new("Centauri 2 print desk", "Check fit, rotate or scale a part, inspect an STL and troubleshoot your first layers.", "print_desk"),
            new("A parts tray to your measurements", "Say the dimensions in words or digits and save a ready-to-slice tray STL.", "print_tray"),
            new("Spools and print costs", "Read slicer estimates, check filament stock and calculate the material cost.", "print_stock"),
            new("ESP32 workbench", "Choose a board, add parts, keep existing pins and tick off each wire.", "esp32_design"),
            new("ESP32 builds and uploads", "Save code, compile it locally and review the exact board and port before flashing.", "esp32_build"),
            new("Lent and borrowed", "Keep track of who has your things and what you still need to return.", "item_loans"),
            new("Compare package prices", "Compare different sizes and multipacks by price per unit.", "unit_prices"),
            new("Finish together", "Work backwards from one deadline and set a start reminder for each task.", "finish_together"),
            new("Follow the conversation", "End the lyrics without stopping the music, adjust a sound or change the beat by feel.", "context_orders"),
            new("This gaming session", "Ask which game is running and how long J.A.I. has seen it.", "current_game"),
            new("Minecraft crafting recipes", "Check ingredients and placement in your installed Java Edition.", "minecraft_crafting"),
            better("Shorter game context", "J.A.I. reads fewer words before answering while keeping the game and play time in mind."),
            better("Less work behind a game", "A covered desktop takes fewer frames while you talk. The microphone stays ready."),
            better("Quicker speech recognition", "Whisper uses less graphics memory on GeForce RTX 30 cards while keeping the same speech model."),
            better("Less CPU time per reply", "The stock model can use one fewer thread per answer on eight-core, 16-thread PCs."),
            better("Lighter voice synthesis", "The CPU voice spends less time waiting between steps on an eight-core, 16-thread PC."),
            better("Lighter system checks", "Linux checks the running game first and reads CPU speeds on one thread."),
            fixed("Minecraft game detection", "Linux recognises the game even when its launcher hides the path to Java."),
            fixed("Comparisons in conversation", "Repeating a title in a question no longer makes a command more likely."),
            fixed("Quiet audio tails", "Filters settle after sound ends without slowing the next quiet phrase."),
        ],
    },
    Release {
        date: "2026-12-20",
        name: "A lighter J.A.I. and changing party lyrics",
        entries: &[
            fixed("When an audio device disconnects", "He closes the failed stream before waiting to retry, freeing the processor straight away."),
            better("Less CPU while audio is idle", "The speaker and call output wake when a device changes, even during a retry."),
            better("Less work while listening", "Sound wakes the listener. He still checks every frame for speech."),
            better("Less memory to load his voice", "He loads one stage at a time and reuses 42 common replies across compatible updates."),
            better("Quicker commands", "He keeps an index of the words for each tool and updates it when a skill changes."),
            better("Less work drawing the HUD", "The glow and app icon take fewer calculations at the same resolution and frame rate."),
            fixed("Your first request", "Startup checks have their own history so he never summarises them or erases your first turn."),
            new("Changing party lyrics", "Styles change every 2–4 sung lines, including in custom shows and genre scenes.", "party_lyrics_rotation"),
            better_see("47 new song backgrounds", "Scenery replaces permanent icons. Words still trigger their own effects.", "party_lyrics_shows"),
            fixed("Smoother Highlighter", "The page stays steady and the marker follows held notes, pauses and quick words."),
            new("Party lyrics by genre", "A song without a show of its own wears its genre's look: rock, metal, hip-hop, pop and more.", "party_lyrics_genres"),
            better_see("Party lyrics without the jitter", "Nothing behind the words shakes, jumps or pumps with the beat any more: no rings, no flashes.", "party_lyrics_shows"),
            better_see("Words on a grid, not in boxes", "The words stand free on a calm grid; a frame only where the song's world has one.", "party_lyrics_shows"),
            better_see("Back In Black's new arc reactor", "A machined reactor with copper coils and a crystal emitter; the visor reads round the words.", "party_lyrics_shows"),
            better_see("Juke Box Hero on a marquee", "Under a jukebox's chrome arch in tungsten light; each chorus steps into stadium beams.", "party_lyrics_shows"),
            better_see("Loser over the rooftops", "Comic capitals over a city at dusk, still webs in its corners, red-cyan ink on strong words.", "party_lyrics_shows"),
            better_see("What I've Done as end credits", "A 2.39:1 letterbox: title cards in the verses, and each chorus rolls the end credits.", "party_lyrics_shows"),
            better_see("Every show and scene its own", "The scenes and shows now differ in layout, type, light and how their words leave.", "party_lyrics_shows"),
            better("Word effects without the shake", "Words that act out what they say now do it calmly: no shaking, strobing lightning or hopping."),
            better("Title cards stand with the words", "A show's title card now stands where its words do: left, right, low or high."),
            fixed("Slant reads in its order", "Slant's leaning capitals now stand two to a row and read in the order they are sung."),
            fixed("Colour words stay readable", "A word that names a colour, like black, no longer sinks into a dark scene or glows as a box."),
            fixed("The covered board leaves the lyrics alone", "Behind the party lyrics his covered board rests; his orb keeps their pace while he speaks."),
        ],
    },
    Release {
        date: "2026-12-19",
        name: "Stop, close and sixteen shows",
        entries: &[
            new("Close all but a few", "\"Close everything except Discord\" or \"close all but a few\": the rest close gracefully.", "close_applications"),
            new("A stop that knows what you mean", "\"Stop\" or \"that's enough\" ends what he just started, else his own doings, else the music.", "stop_activity"),
            better("Quiet means the music too", "\"Shut up\" or \"be quiet\" while he is not speaking pauses the music instead."),
            better("Lock in", "\"I can't focus\" or \"lock in mode\" starts a focus session, and the party lyrics turn off with it."),
            better("My ears", "\"My ears!\" turns the sound well down."),
            better_see("Back In Black in an iron suit", "From inside the helmet: the visor boots, locks onto each word, goes supersonic in the chorus.", "party_lyrics_shows"),
            better_see("Sixteen more songs with a show", "Thunderstruck, Bohemian Rhapsody and fourteen more Focus songs each wear a look of their own.", "party_lyrics_shows"),
            better_see("Fifty more songs with a scene", "Every other Focus song, from Crab Rave to The Bidding, has its own scene, emblem and colours.", "party_lyrics_shows"),
            fixed("Fairy's film without stutters", "Fairy no longer stutters as its words first appear, or goes blank when its lyrics are retimed."),
            fixed("Fairy even at 180 Hz", "On a 180 Hz screen Fairy draws fewer pixels rather than show its frames two at a time."),
            fixed("In step after a late frame", "On KDE, one late frame no longer puts his windows off the screen's refreshes for seconds."),
            fixed("Fairy's cuts without a pop", "A flash between two of Fairy's scenes now fades into the next one instead of switching off."),
            fixed("Fairy's camera without jumps", "Fairy's camera no longer jumps between shots or passes through the ground, fairy or letters."),
            fixed("Every word of Fairy in view", "Fairy's words no longer stand outside the picture, behind a wing or over one another."),
            fixed("Fairy's time-lapse without glitches", "In Fairy's time-lapse the seasons change one at a time, cleanly, the snow on snowy grass."),
            fixed("Fairy's words never cut off", "Words in Fairy's time-lapse, library, climb and dives are no longer cut off at the edge."),
            fixed("Party lyrics smooth beside the board", "The party lyrics no longer stutter at each minute's turn or while he speaks."),
            fixed("The scenes let the words through", "No sun stands behind the words, emblems step back while a line is sung, and no word is too dark."),
            fixed("The helmet's readings in the clear", "In Back In Black the altitude, speed and lock readings no longer stand under the words."),
            fixed("Houdini smoother at 180 Hz", "Houdini's stardust and the scenes behind the words take less work: fewer frames come in pairs."),
        ],
    },
    Release {
        date: "2026-12-18",
        name: "Shows of their own",
        entries: &[
            fixed("Fairy ends in black without the card", "Where the graphics card cannot draw Block World, Fairy's show still ends going down to black."),
            better_see("Fairy as a Minecraft film", "All of Fairy plays in the game's own blocks and light, its chorus shot for shot after the video.", "party_lyrics_shows"),
            added("Skins for Block World", "Block World's hero and fairy wear the skins of the Minecraft names set under LOOK."),
            better_see("Fairy in shader light", "Fairy's blocks cast sun shadows, lamps light what is near, water mirrors and clouds drift by.", "party_lyrics_shows"),
            better_see("Every Fairy scene fits its line", "Each line of Fairy plays where it is about: a stair into the clouds, a library, a moonlit pond.", "party_lyrics_shows"),
            added("Words built of what they mean", "In Block World \"fire\" is built of embers, \"glass\" of glass and \"roses\" of roses."),
            fixed("Butterflies stay in the meadow", "Fairy's butterflies no longer hang before the camera as it flies: they perch and fly off."),
            better_see("Fairy as the video's film", "Fairy plays as a film after its fan video, shot by shot, the boy in Sir's own skin.", "party_lyrics_shows"),
            added("Graves and the dead", "A grave rises behind \"grave\", and \"dead\" beats on a monitor until it flatlines: 73 effects."),
            better("Paint It, Black painted for real", "Its words are brushed on and painted over in black, beside a red door turning black."),
            fixed("Song titles steady under heavy bass", "Between lines the song's title no longer blurs into a solid block when the bass is strong."),
            new("Songs with a show of their own", "Fairy plays out in a world of blocks, and five rock songs wear looks made for them alone.", "party_lyrics_shows"),
            better_see("52 lyrics styles", "Block World, Forge, Vinyl, Brushwork, Pow and Deal are new, in all styles or by name.", "party_lyrics"),
        ],
    },
    Release {
        date: "2026-12-17",
        name: "Word play",
        entries: &[
            better_see("Three lyrics styles fewer", "Arcade, Departures and Highway are gone from party lyrics: 46 styles remain.", "party_lyrics"),
            new("Words that act out what they say", "In party lyrics \"fire\" burns, a goblin grins, a fairy flies and the sun comes up: 71 effects.", "party_lyrics_effects"),
            better_see("Lyrics in time with the singing", "He hears in the music itself how far a song's lyrics are off, and moves them to fit.", "party_lyrics"),
            better("Exact word times for more songs", "Word times now come from Sonora's own lyrics or the Better Lyrics service first."),
            better("Quick lines you can read", "Fast singing only gets lyrics styles in which every word can still be read."),
            added("Batman, billionaires and the seven sins", "Batman stands in his searchlight, a billionaire on gold bars, and each sin has its picture."),
            added("Colours in their own light", "In party lyrics a word that names a colour glows in it, in English and German."),
            better("Smoother party lyrics", "Words and title pictures move evenly: his other windows draw less while the lyrics show."),
            fixed("Words written as one", "Two words run together in a song's lyrics are taken apart, and each comes in its own time."),
            fixed("Water that was cut off", "In the Tide style the sea no longer drops and starts anew at every quick word."),
            fixed("Yellow is yellow", "A song with a yellow cover gets yellow words in amber light; both were a dull olive."),
            fixed("Two of him at once on Linux", "Started twice in one moment he ran twice; now the second start only shows the first."),
            better_see("49 lyrics styles", "18 are his own, such as Arcade, Neon Sign and Tide; 39 take turns, the rest come by name.", "party_lyrics"),
            added("A picture in every break", "While nobody sings, the party lyrics show the song's title moving with the music."),
            better("Only what is sung", "Titles and credits written between a song's lines no longer show as its words."),
            better("Party lyrics on a portrait monitor", "Every lyrics style keeps its words within a tall, narrow screen."),
        ],
    },
    Release {
        date: "2026-12-16",
        name: "In time",
        entries: &[
            better_see("Party lyrics on the beat", "The words follow the player's own clock, and stop, jump and change with it at once.", "party_lyrics"),
            added("Lyrics timed by the word", "Word times come from NetEase; where it has none, Whisper hears them on this PC."),
            added("Lyrics earlier or later", "\"The lyrics are too late\" or the arrow keys move them, for this song or for every song."),
            added("The lyrics' timing on show", "\"Show the lyrics timing\" or D shows the clock, the source and the word it is at."),
            fixed("Built with the newest tools", "On an up-to-date Arch Linux, J.A.I. can be built from source again."),
            fixed("Another song's lyrics", "Lyrics now have to fit the song's title, artist and length, and are kept on this PC."),
            better("Lyrics at once", "A new song's lines show as soon as one service has them; its word times follow when they come."),
            better_see("Party lyrics in a glow", "The words stand on black in a flowing glow, in styles that take turns through the song.", "party_lyrics"),
            added("The cover's colours", "Party lyrics take their colours from the song's cover, and the next song's fade in over them."),
            added("A style of your choice", "\"Party lyrics in the Torque style\", the S and C keys or the settings keep a style or colours."),
            better("Letters sharp at any size", "Party lyrics draw each letter as a shape: no blur, no stutter, and symbols beside the words."),
            fixed("No recorder left behind", "Closed while he listens to the music, J.A.I. no longer leaves his recorder running."),
            fixed("Party lyrics in time", "The party lyrics no longer run late: each word comes a breath early, and nothing jumps."),
            fixed("Party lyrics run smoothly", "The party lyrics no longer stutter: each word is set once and drawn at any size."),
            fixed("The light hears the music on Linux", "On Linux the party lyrics' light now moves with the kick and the snare of what plays."),
            fixed("Party lyrics to another monitor", "\"Move the party lyrics to my second monitor\" now moves them there; before, they stayed put."),
            fixed("Party lyrics in front", "The music player that party lyrics start no longer covers them."),
        ],
    },
    Release {
        date: "2026-12-15",
        name: "Out of the way",
        entries: &[
            fixed("Party lyrics by name, no pause needed", "He now hears \"Jay activate party lyrics mode\" said with no pause after his name."),
            new("Update yourself", "\"Update yourself\": he fetches his newest version from GitHub and restarts with it.", "update_yourself"),
            fixed("A new version really starts", "On Linux a new version from GitHub was fetched, but he restarted with the old one."),
            fixed("Old guesses give way", "\"Activate party lyrics mode\" no longer turns on the HUD's lyrics: his old guess is forgotten."),
            better("More strings, and they wave", "While he speaks he is strings alone again, 42 of them, each rippling like a sound wave."),
            fixed("No glass box round his windows", "On KDE a glass effect put a rounded grey frame round each of his windows and cards. It is gone."),
            fixed("Only his own close on KDE", "When one of his windows closes on KDE, only his own fade plays, not KDE's as well."),
            new("Party lyrics", "\"Party lyrics\": a song's words fill a monitor in time, in one of 39 looks and 27 typefaces.", "party_lyrics"),
            new("Room for what he shows", "Windows in front of his brain or a window of his step aside, and go back when you close it.", "room_to_see"),
            new("An icon in his colours", "His icon in the taskbar, the start menu and the tray takes the colours of his theme.", "icon_colours"),
            better_see("His voice, string by string", "While he speaks every one of his strings bends on its own, with its own part of his voice.", "voice_waves"),
            better("His brain turns softly", "Drag it whichever way you like: it follows your hand softly and glides to rest."),
            better("Muting fades, and fast", "What he mutes fades out in a fifth of a second, and comes back just as softly."),
            fixed("No glass box round his small ring", "On KDE a glass effect put a frame round his ring in the corner. It is gone."),
            fixed("The corner shows him speaking", "His small ring in the corner turns into his voice while he speaks, as the large one does."),
        ],
    },
    Release {
        date: "2026-12-14",
        name: "A brain to look into",
        entries: &[
            new("Show me your brain", "His files as a human brain, each in the lobe that does its work. The busy ones light up.", "his_brain"),
            new("He knows who you are talking to", "Your words, your tone and who spoke last tell him whether you mean him or your friend.", "who_is_meant"),
            new("He is his voice while he speaks", "His core falls in to a point, and veils of light woven from his real voice rise out of it.", "voice_waves"),
            new("The core view, rebuilt", "His mind is a globe cut open, his files a galaxy, and his rings say what each one shows.", "core_versions"),
            added("A key for how he listens", "MODE in the strip at the top: free hand, where he needs no name, or his wake word."),
            better("He speaks like a person", "The words of a phrase run together, its end takes time, and he is a little quicker."),
            better("Cracked fingers are no snap", "He tells a finger crack from a snap. \"That wasn't a snap\" teaches him if one slips through."),
            fixed("No black pane on closing", "On KDE a closing window left a black pane behind its fold. Now only the light folds up."),
            fixed("No hole after his sentences", "Half a second of silence followed every sentence. He goes on now as a person would."),
            fixed("A quiet voice moves his core too", "His core shows his voice as strongly at 20 % volume as at full volume."),
            fixed("A window's title stays readable", "Theme, opacity and text size lay over it. Now its key LOOK opens them in a row of their own."),
        ],
    },
    Release {
        date: "2026-12-13",
        name: "Programs from GitHub",
        entries: &[
            new("Programs from GitHub", "\"Install that on my screen\", a link or a name: he installs it and shows how far he is.", "github_programs"),
            better("\"Install it\" is a yes", "\"Install it\" and \"remove it\" answer his \"Shall I install it?\" as a yes does."),
            fixed("Instant answers beside the orb", "An answer that came at once was missing beside the corner orb. Now it stands there."),
            fixed("A late yes", "A \"yes\" long after his question now does exactly what he had asked about."),
        ],
    },
    Release {
        date: "2026-12-12",
        name: "Beeps, sums and a desktop in his colours",
        entries: &[
            new("A desktop in his colours", "On KDE, Plasma's whole colour scheme follows his theme; switch it off for your own again.", "plasma_colours"),
            new("A metronome that keeps time", "\"A metronome at 120\": he ticks, higher on the one. \"Faster\", \"slower\", \"in three four\".", "metronome"),
            new("Morse code, both ways", "\"Say SOS in Morse\" beeps it; \"what does dot dot dot mean?\" reads Morse back to you.", "morse_code"),
            new("Rounds for a workout", "\"Eight rounds of 20 seconds on and 10 seconds off\": beeps start and end every round.", "interval_timer"),
            new("Mental maths, drilled aloud", "\"Quiz me on the 7 times table\": he asks, you answer, and the score comes at the end.", "maths_drill"),
            new("Sleep in cycles", "\"When should I go to bed if I have to get up at 6:30?\" He counts in 90-minute cycles.", "sleep_cycles"),
            added("Roman numerals", "\"What is 2026 in Roman numerals?\", and \"what is MMXXVI in numbers?\" the other way."),
            added("The next full moon, and the week", "\"When is the next full moon?\" to the day, and \"what week is it?\" as calendars count."),
            added("Two more desktop settings", "On KDE: \"make night light warmer\", and \"hide the title bars of maximized windows\"."),
            better("Microphone test", "The test now says when your microphone clips or is too quiet, not only that it works."),
            fixed("No tooltip from his orb in flight", "On its way to its corner his orb no longer raises its tooltip under your mouse."),
            fixed("\"Stop. Spanning.\"", "\"Stop spanning\", heard as two sentences by a British voice, is one order again."),
            fixed("Smooth behind a window", "With a window over part of his emblem its rings no longer move in jerks."),
            fixed("A chosen theme, at once", "A theme picked in his settings shows at once, and Plasma's colours follow with it."),
            fixed("Plasma's colours without the wait", "Plasma blends to a new theme at once, and GTK programs take it too, not at his next start."),
            fixed("No stray \"egui window\"", "An empty framed window no longer flickers over his windows after another one was closed."),
            fixed("Windows numbered right", "A closed window is no longer counted: his only open window wears \"01\" again, not \"02\"."),
            fixed("Plasma in the theme you chose", "KDE's programs showed the theme chosen before it. Now they take the one you choose, at once."),
        ],
    },
    Release {
        date: "2026-12-11",
        name: "Log in, and that's it",
        entries: &[
            fixed("Translations said right", "\"In Spanish: gracias\": the Spanish word in Spanish, the words around it in English."),
            new("Accents", "\"Speak with an American accent\", or a Scottish one: the same voice, other sounds.", "accents"),
            new("Other languages", "French, Spanish, Italian, Portuguese and Dutch sentences are said as they are spoken there.", "other_languages"),
            new("A voice that rises and falls", "His melody now follows the feeling, wide or level, and he leans on the words that matter.", "living_voice"),
            better("German you can understand", "His German is clear now: a tongue-tip r, and \"bitte\" no longer sounds like \"bitter\"."),
            fixed("\"Sir\" in German", "In a German sentence he says \"Sir\" the English way, no longer \"Sier\"."),
            new("Protocols that depend on more", "Two claps play music; two claps and \"party time\" do something else: ONLY IF in the window.", "protocol_conditions"),
            new("Toggles", "\"When I snap my fingers, play or pause the music\"; any protocol can do two things in turn.", "protocol_toggles"),
            better_see("A protocol in one sentence", "Type \"when I clap twice, open Spotify\" in the Protocol window; it even names itself.", "protocols"),
            fixed("Back from the corner", "His small window flies home to the middle in one smooth move; it no longer jumps about."),
            fixed("Quiet in the corner", "Talk that isn't meant for him no longer brings his small window out."),
            fixed("Samples look like samples", "The example in an empty text field is faint now; it looked as if you had typed it."),
            new("Signing in made simple", "\"Log into Google\": its own page opens, you log in, and he fills in and tests the rest.", "sign_in"),
            fixed("Opening apps on Linux", "\"Open Claude\" opens the app of your menu, in front; with no window to show he says so."),
            better("One note for lost logins", "Logins that no longer open are told once, with the words that fix them all."),
            better("No more memory notes", "When a game starts he no longer tells how much memory Firefox and others hold."),
            fixed("Steam is no game", "Starting Steam on Linux no longer counts as starting a game."),
            fixed("Your journal by the weekday", "\"What did I do on Friday?\" works on a Friday too: he reads last Friday's entry."),
        ],
    },
    Release {
        date: "2026-12-10",
        name: "Sharper, lighter, on your iPhone",
        entries: &[
            fixed("His clock and windows are his own", "\"Clock with seconds\" and \"hide the network panel\" no longer change your taskbar."),
            better("A plainer plan in the workshop", "Each step of its plan reads DONE, NOW or TO DO instead of a symbol."),
            fixed("He never turns your apps down", "In a call or for an alert he no longer lowers Sonora or any app; only his own voice changes."),
            fixed("Discord screen sharing stays smooth", "Sharing or watching a screen in a call no longer lags or crashes the PC: he steps back."),
            better_see("Feelings you can hear", "He picks a feeling for each answer, warm, cheerful, concerned, sorry, and his voice carries it.", "human_voice"),
            better("He talks like a person", "He answers your news with a warm word: no praise for the question, no offer of more help."),
            better_see("The workshop hands you its files", "\"Give me the file\" puts what it coded on your desktop and opens the folder.", "workshop"),
            better_see("The workshop asks first", "An order he has no tool for is offered to the workshop; it starts only on your yes.", "workshop"),
            better("A more careful workshop", "It settles what done means, runs what it built to check it and says what it tested."),
            added("Private windows", "\"Open youtube.com in a private window\" opens it in your browser's private mode."),
            better("A tidier folder", "The settings as each update found them are kept in backups, not beside his program."),
            new("A more human voice", "Smoother and cleaner, with feeling: graver for bad news, warmer and brighter for good.", "human_voice"),
            fixed("Answers cut after a stop", "A reply right after \"stop\" is no longer swallowed: he waits for the sound to clear."),
            better_see("WhatsApp groups too", "\"Tell me when mom messages me\" now also hears what she writes in your groups.", "whatsapp_rules"),
            fixed("See-through on Linux", "\"Make your background transparent\" shows your wallpaper fully on KDE, not a dim quarter."),
            better_see("Pairing the iPhone app", "Tap SCAN CODE in the app and point it at any code in the pairing window: that is all.", "iphone_app"),
            better("iPhone app screen", "A scrolling conversation, a pairing card and a setup sheet with help for every step."),
            added("PC remote on the iPhone", "The app's PC key: music, volume, lock, sleep, open an app and run your protocols."),
            added("Find my phone", "\"Jay, find my phone\": it rings, buzzes and flashes while the J.A.I. app is open."),
            added("Phone settings by voice", "\"Turn off Wi-Fi on my phone\" runs your Shortcut JAI Wi-Fi Off; the app lists them all."),
            added("iPhone app stays installed", "A day before its signature runs out it warns you; SideStore re-signs it by itself."),
            new("J.A.I. for iPhone", "An iPhone app: talk or type, the PC answers in his voice and orders act on the phone.", "iphone_app"),
            added("Orders on the phone", "From the PC too: \"call Max on my phone\", \"set an alarm for 7 on my phone\"."),
            added("Hey Siri, Jay", "A Shortcut that opens jai://listen hands you from Siri to J.A.I., listening at once."),
            better("Pairing window", "A second code, IPHONE APP, pairs the iPhone app and pins exactly your PC's certificate."),
            better("His own core on the iPhone", "The phone app draws J.A.I.'s real core: orbits, the clock, the lit band and his voice ring."),
            new("Everyday helpers", "Coin, dice, date sums, hex and subnets, clipboard tools, passwords, bill split.", "quick_helpers"),
            better("Sun and moon", "Golden hour and the moon's phase at your home, worked out offline."),
            new("Recurring reminders", "\"Every weekday at 7 remind me to take my vitamins\": it repeats on the days you chose.", "recurring_reminders"),
            added("Recurring reminder list and cancel", "\"What are my recurring reminders\" lists them; \"cancel the Monday reminder\" ends one."),
            new("Habit streaks", "\"Log that I worked out\", \"show my streaks\": a streak per habit, one gentle nudge a day.", "habit_streaks"),
            new("Plan my day", "Today's events, lessons and reminders, the free gaps filled; \"accept the plan\" keeps it.", "plan_my_day"),
            new("Reading list", "\"Save this page for later\", \"what did I save\", \"open the first one\".", "reading_list"),
            new("Developer orders by voice", "A standup of your commits, git on the open project, containers, ports, release watching.", "developer_orders"),
            added("Standup", "\"My standup\" or \"what did I commit today\" lists your commits across your repositories."),
            added("Git by voice", "\"Pull\", \"stash my changes\", \"switch to branch fix-login\"; a push asks first, never forced."),
            added("Containers and ports", "\"Which containers are running\", \"restart the postgres container\", \"is port 5432 open\"."),
            added("Release and feed watcher", "\"Tell me when ripgrep ships a new release\": checked hourly, each new item said once."),
            added("Warns once, then obeys", "Before a delete or an overwrite he names the cost in one line; said again, it is done."),
            better("Shutdown names what it would cut short", "A running build, install, download or unsaved work is named before a shutdown."),
            added("One gate for unprompted speech", "Unasked lines wait out games, calls, focus, video, night and your talking."),
            better("Guardian warnings by severity", "Minor faults are a card, major ones are said when you are idle, critical ones at once."),
            better("Fewer Sirs", "Not every reply ends with Sir any more; warnings, offers and greetings keep it."),
            added("Late-night remark", "An order given past 2 am earns one dry line about the hour, once a night."),
            added("Welcome back, with only what changed", "Back after five minutes away: one line of what is due and what he raised meanwhile."),
            new("Quiet hours", "Night mode keeps hours you set (22:00 to 07:00); \"quiet mode on\" switches it by hand.", "quiet_hours"),
            added("Call mode", "In a Discord, Zoom or Teams call he stays quiet unasked and the music drops to a quarter."),
            better("Background jobs report a number", "A finished download names its size, a build its time, a 3D model its triangles."),
            better("A surer, faster router", "Tools are picked greedily, and he can name only a tool he was shown."),
            better("A leaner language engine", "Flash attention and an 8-bit cache: about 130 MB less memory at the same speed."),
            better("Memory given back when idle", "His speaker and sound recognisers free their memory after ten idle minutes."),
            better("2 frames a second unseen", "A covered, hidden or untouched window draws 2 frames a second instead of 10."),
            better("Rewording remembered longer", "A sentence heard again within ten seconds is not reworded a second time."),
            fixed("Sound device drops", "A dropped output device logs one line per 5 s instead of a flood, and reopens calmly."),
            fixed("Shutdown", "The language engine ending during shutdown is no longer reported as a crash."),
            fixed("Speech while Whisper loads", "What you say while speech recognition still loads is kept and heard once it is ready."),
            fixed("WebUntis without a sign-in", "With no saved password it asks you to sign in once instead of retrying every start."),
            fixed("Vault secrets of another key", "Reported once per run, with one card to enter the secret again."),
            fixed("Workout timer and the database", "The rest timer no longer fights the conversation for the database."),
            fixed("Turns wait for no log", "A turn no longer waits for the conversation log's database write."),
            fixed("Stale device names", "A saved microphone or speaker that is gone warns once, not at every start."),
            fixed("His name twice", "\"Jay use all monitors. Jay use all Mon\" is understood as one order."),
            fixed("Lost display", "A lost display connection ends J.A.I. with one log line instead of a crash."),
        ],
    },
    Release {
        date: "2026-12-08",
        name: "His workshop",
        entries: &[
            new("His workshop", "A coding model on this PC writes and fixes code and changes your PC, asking before each change.", "workshop"),
            new("Desktop settings by word", "Taskbar, night light, terminal font and more change at once by word; \"undo that\" puts them back.", "pc_settings"),
            fixed("Your VS Code project on Linux", "\"How's my project?\" finds the folder open in VS Code on Linux too."),
            fixed("Windows games on Linux", "Fortnite and other games under Wine or Proton count as games, so he steps back for them."),
        ],
    },
    Release {
        date: "2026-12-07",
        name: "He sees your screen",
        entries: &[
            new("He sees your screen", "He reads the window you work in as it changes; ask about it and he answers at once.", "screen_sense"),
            better("A more natural voice", "His pitch is no longer flattened clause by clause: he speaks with his own melody again."),
            better("A quicker first word", "No pitch analysis of each sentence before it is spoken: he starts speaking sooner."),
            fixed("No warning about /boot", "At start he no longer warns that /boot or the EFI partition is nearly full; they always are."),
            fixed("The song plays, then its playlist", "\"Play Highway to Hell from my rock playlist\" plays the song, then the playlist goes on."),
            fixed("The phone link on Linux", "On Linux he asks once, in KDE's password window, for what Tailscale's phone link needs."),
            fixed("Minecraft is a game on Linux", "On Linux Minecraft (\"java\" from its launcher) was no game to him; now it is."),
            better("Lighter screen reading", "While you type, reading the screen takes a quarter of one core at most, at the lowest priority."),
            fixed("Only the playlist you asked for", "A song from a playlist starts that playlist itself: never queued, never mixed with another."),
            fixed("Playlists start on Linux too", "On KDE he switches accessibility on for a moment to press the playlist's own Play in Sonora."),
        ],
    },
    Release {
        date: "2026-12-06",
        name: "He hears on the graphics card on Linux",
        entries: &[
            fixed("The playlist plays, not the queue", "\"Play Highway to Hell from my rock playlist\" plays that playlist from the song, nothing queued."),
            better("A song inside its playlist", "\"Play Highway to Hell from my rock playlist\" plays it as a click in that playlist: it goes on."),
            fixed("The phone's microphone", "On a real phone he asked for an input Android refuses; he opens the phone's own microphone now."),
            fixed("He stays open on a 6 GB phone", "Under 7 GB of memory a phone goes without the language model; with it Android closed him."),
            better("Whisper on the graphics card on Linux", "On Linux he hears with the larger model on the graphics card now, through Vulkan as on Windows."),
            fixed("One line for a lost sound device", "A sound device that went away at login filled his log with 34,000 lines; he says it once now."),
            fixed("PowerShell skills on Linux", "On Linux a PowerShell skill was fed to bash and failed; it is no tool there and says why."),
            fixed("No engine restart as he quits", "Ended by the system, his language engine was started again while he quit; it stops first now."),
            fixed("On every virtual desktop", "On KDE his keys and his orb were on one virtual desktop alone; now they are on every one."),
            better("A song from a playlist, alone", "\"Play Highway to Hell from my rock playlist\" plays that song, without the playlist queued."),
            better("Protocols at once", "On Linux a protocol that starts a playlist waited 9 seconds for Sonora's page; now at once."),
            fixed("No false muted microphone", "With the headset muted he hears you through another microphone, and now says so."),
            better("Logins saved on another PC", "A login sealed on Windows cannot be read on Linux; his log now says to enter it again."),
        ],
    },
    Release {
        date: "2026-12-05",
        name: "A journal, your documents, and Linux hears you",
        entries: &[
            fixed("He hears you on Linux", "Every microphone is his through PipeWire: a silent headset no longer leaves him deaf."),
            better_see("Beneath your icons on KDE", "Your icons, their selection and the desktop's menu stand in front of him; his keys still work.", "desktop_background"),
            fixed("Old pictures on the KDE desktop, gone", "Beneath your icons KWin drew nothing and the screen kept old pictures; he is drawn there now."),
            fixed("Other monitors keep their wallpaper", "On KDE a board on one monitor takes that monitor's desktop alone; the others stay yours."),
            fixed("A desktop left behind is black", "Killed, crashed or logged out early, he leaves the KDE desktop black, not a frozen picture."),
            fixed("His keys on several monitors", "On KDE a board over more than one monitor took no clicks on its keys; they answer again."),
            fixed("His global keys on KDE", "KDE takes Ctrl+Alt+J, Ctrl+Alt+K and his other global keys now; on Linux none had worked."),
            fixed("His orb on KDE", "On KDE his orb never came out in front of your windows; now it does, and takes no stray click."),
            fixed("No clear window over yours on KDE", "When the monitors woke or changed, a clear window of his lay over yours and your panel hid."),
            fixed("Beneath your icons, whatever else runs", "Other programs' KWin scripts (OpenDeck's) made him stand over your icons after a wake."),
            fixed("No old pictures as the monitors wake", "A monitor that dropped out as the screens woke left old pictures on the KDE desktop."),
            fixed("Your wallpaper back, whenever he quits", "A quit just as the monitors changed could leave the KDE desktop black; your wallpaper returns."),
            fixed("XWayland left in peace", "His board asked XWayland for the screen's refreshes 135,000 times a second; now once each."),
            fixed("His engine ends with him on Linux", "Killed or crashed, he no longer leaves his language engine running, a core busy for no one."),
            new("A voice journal", "\"Let's do my journal\": three questions about your day, kept by date; \"how was my week?\".", "journal"),
            new("Notes on the desktop", "\"Put a note on my screen: call mom at 5\": it stays in light until you say it's done.", "desktop_notes"),
            new("Find in my files", "\"Where did I write about the tax return?\": he finds your documents by what they say.", "find_in_my_files"),
            new("Ask a document", "\"What does this PDF say about the deadline?\": he reads it and answers with the page.", "ask_a_document"),
            new("Promises and dates, caught", "A message or e-mail names a date or a promise: he offers your calendar or a reminder.", "catcher"),
            new("WhatsApp pictures", "\"Show me the picture mom sent\": photos and documents from WhatsApp, kept, shown, read out.", "whatsapp_media"),
            fixed("Reminders on a weekday", "\"Remind me on Monday at 9 to …\" is set for Monday now, not for tomorrow at 9."),
            fixed("The WhatsApp card", "The card that asks before a WhatsApp message goes out stands whole in its column now."),
            fixed("Earlier lines keep their time", "The console shows when an earlier session's lines were said, not when they were read back."),
            added("J.A.I. as an Android app, begun", "He builds as an Android app and starts on Android 14. No release carries it yet: see the README."),
            added("A phone's screen", "On Android the settings, the changes, the Feature Lab and the console keep to a phone's width."),
            added("Android's Back", "Android's Back puts away what is on top: a menu, then a view, and at last J.A.I. himself."),
            fixed("Esc with a menu open", "Esc closed an open menu and what stood behind it at once; now the menu alone."),
            fixed("Ears at a busy start", "At a busy start Silero could be refused its engine; he then listened by loudness alone."),
        ],
    },
    Release {
        date: "2026-12-04",
        name: "WhatsApp himself, and protocols at once",
        entries: &[
            new("WhatsApp, linked", "He links to your WhatsApp as WhatsApp Web does: he reads, writes, answers and reacts for you.", "whatsapp_link"),
            new("When someone writes", "\"Whenever mom messages me, read it out\": a rule or a protocol; \"always\" says it in any mode.", "whatsapp_rules"),
            added("Your names for people", "\"Tim is saved as …\": he keeps what you call someone; \"mom\" finds \"Mama\" by himself."),
            new("A switch for every warning", "\"Stop warning me about memory\": each PC warning has its switch, in the settings too.", "pc_warnings"),
            better("Game mode is gone", "No game mode any more: he hears and answers the same whether a game runs or not."),
            new("Protocols at once", "Every step of a protocol starts at once; a step \"wait 10 seconds\" holds back the ones after it.", "protocols_at_once"),
            new("A protocol without a word", "A switch in the protocol window: the protocol starts without \"Activating the … Protocol\".", "protocol_quiet"),
            better("Orders in a row", "Say one order right after another: the next stops his voice, never the work of the one before."),
            fixed("Open the Earth and zoom in", "\"Open the Earth and zoom into New York\" does both now: the zoom follows as the Earth opens."),
            fixed("Claps after a rustle", "A double clap with a rustle of the hands before it counted as a sound and one clap; now as two."),
            better("Claps the model is unsure of", "A double clap counts when clapping is the sound model's surest word for it, even at 22 %."),
            better("Windows just open", "Asked to open a window, he opens it and says so: no list of what it can do."),
        ],
    },
    Release {
        date: "2026-12-03",
        name: "The Earth up close, and all sound at a word",
        entries: &[
            new("Four ways of thinking", "His rings think in one of four ways, picked at random each time he starts.", "thinking_ways"),
            new("You can see him speak", "While he speaks, rings of light leave his core with his voice, between his words too.", "voice_waves"),
            fixed("Windows open where you are", "Windows open on your main monitor, or on the monitor you clicked on in J.A.I."),
            fixed("The accounts list says when", "A friend's PC shows when it was last heard from and the J.A.I. it ran then, an old one too."),
            fixed("Windows close once", "Closed with its CLOSE key, a window played its closing animation twice; now once."),
            better("The orb snaps to the middle less", "Dragged by hand, the orb takes the middle only when let go right on it, not a hand away."),
            fixed("The angle stays when you zoom", "Zooming out no longer stands a tilted Earth up straight: it keeps its angle at every height."),
            fixed("Planes point the right way", "On a turned Earth, the planes pointed as if north were up; now each points along its track."),
            fixed("No old place named in flight", "On a flight from Tokyo to Berlin, the corner still named Japan over Germany; now it lets go."),
            better_see("A menu on the right-click", "Right-click the Earth: fly here, how far it is from home, its time, its weather, or save it.", "earth_measure"),
            new("Measure a path", "Shift + right-click marks points on the Earth: the path through them and its length.", "earth_path"),
            new("Search on the Earth", "Type a place into the field at the top of the Earth and press Enter: it flies there.", "earth_search"),
            new("A north needle", "While the map is turned, a needle by its keys points north; a click turns north up.", "earth_needle"),
            better("How long by plane", "Distances over 300 kilometres come with the flight time: \"about 2 hours by plane\"."),
            new("Fly from A to B", "\"Fly me from Berlin to Tokyo\": the route flown with a plane, its length and flight time said.", "earth_journey"),
            new("Your saved places", "\"Remember this place as the cabin\": kept, pinned on the map and found by its name.", "earth_places"),
            new("Voice memos", "\"Record a memo\": what you say next is kept with its words; \"play my last memo\" plays it.", "voice_memos"),
            new("Rain, sea and noise", "\"Play rain sounds\": rain, the sea or white, pink or brown noise, made by him, for an hour.", "focus_sounds"),
            new("Volumes he keeps", "\"Keep Discord at 30 percent\": set now and again whenever it starts to play.", "kept_volumes"),
            better("Mute fades", "\"Mute\" lowers the sound over half a second first; \"unmute\" brings it back up the same way."),
            added("A mark while all is muted", "While every output is muted, \"SOUND OFF\" stands under his core and in the corner orb."),
            new("The wind on the Earth", "\"Show the wind\": streaks of light drift with the wind over the Earth, brighter where it blows.", "earth_wind"),
            new("Temperatures across the map", "\"Show the temperatures\": the temperature now at points across the Earth, warm to cold.", "earth_temps"),
            new("World clocks", "\"Show the world clocks\": the local time of sixteen big cities on the Earth, ticking.", "earth_clocks"),
            new("The forecast there", "\"What's the weather there tomorrow?\": the days asked, said, and three on a card on the Earth.", "earth_forecast"),
            new("Where a photo was taken", "\"Where was this photo taken?\": the Earth flies to the spot in its EXIF, pinned with its day.", "photo_where"),
            better("Places fly at once", "A place found once is kept, so the next time the Earth flies there at once, without the network."),
            better("Tiles load ahead", "The map loads the tiles around the view, and where a flight will end, before you get there."),
            fixed("\"Show the wind\" is no place", "With the Earth up, \"show the wind\" flew to a place called Wind; now it draws the wind."),
            new("Any change for a while", "\"Make the HUD red for an hour\": done now, and put back by itself when the hour is up.", "for_a_while"),
            new("Find duplicate files", "\"Find duplicate files in my Downloads\": the copies in a window, and you pick what goes.", "duplicates"),
            new("Keep the PC awake", "\"Keep the PC awake for two hours\": it does not sleep until then, or until you say so.", "keep_awake"),
            new("Time limits for apps", "\"Warn me after two hours of Fortnite\": told once when today's time passes the limit.", "app_limits"),
            new("Remind me when I'm back", "\"Remind me to call Max when I'm back\": said once you are at the PC again.", "when_back"),
            new("Break reminders", "\"Remind me to take breaks\": after 50 minutes at the PC he suggests a short break.", "break_reminders"),
            better("Low disk space, once a day", "A drive low on space is named once a day, with the disk map offered; in a game, after it."),
            new("How far is it?", "\"How far is Paris?\": the great circle from your home, drawn on the Earth with its length.", "earth_distance"),
            better("Which way it lies", "A distance comes with its direction: \"London is about 345 kilometres north-west of Paris.\""),
            new("Measure with a right-click", "Right-click a spot on the Earth: the line from your home to it, with its length.", "earth_measure"),
            new("The time anywhere", "\"What time is it in Tokyo?\": the Earth shows the place and he reads its own clock.", "earth_time"),
            better("The time there", "With a place on the Earth, \"what time is it there?\" tells its time."),
            better("The weather there", "With a place on the Earth, \"what's the weather there?\" tells its weather, not your home's."),
            better("\"There\" after a distance", "\"How far is Tokyo?\", then \"what time is it there?\": Tokyo's time, the line left in place."),
            better("\"There\" in every order of the Earth", "\"Fly there\", \"the earthquakes there\": the place on the map, never a town of that name."),
            fixed("\"There\" is the place on the map", "\"What time is it there?\" found a town called Theresa; \"there\" is now the place on the map."),
            new("When the sun sets", "\"When does the sun set?\": worked out for your home, with how long until then.", "sun_when"),
            new("The Earth by keyboard", "Arrows move the map, plus and minus zoom, T tilts it to 3D, N turns north up, Home flies back.", "earth_keys"),
            better("The wheel zooms where you point", "The mouse wheel zooms in on the spot under the pointer, as maps do, not on the middle."),
            new("Your home and school on the map", "\"Show me my house\" or \"my school\" flies to the one in your settings; a house marks home.", "earth_home"),
            fixed("\"My house\" is your home", "\"Show me my house\" flew to a guest house of that name in the Philippines; now to your home."),
            better("The town you mean", "Of several towns of one name, the Earth shows the one near you or the biggest far away."),
            fixed("Mute silences everything", "\"Mute\" silences every output, not just the default one; \"unmute\" brings back what it muted."),
            fixed("A mute for a while ends whole", "\"Mute for ten minutes\" brings every output back when the time is up, not only the default one."),
            fixed("An alarm is heard after \"mute\"", "An alarm unmutes the sound first, so \"mute\" before bed never silences your wake-up."),
            fixed("The console moves", "\"Move the console to my second monitor\" moves it, instead of an answer naming a tool."),
            fixed("\"The other one\" is a monitor", "\"Move it to the other one\" went to monitor 1, for its \"one\"; now to the next monitor."),
            better("No tool names aloud", "A reply never reads out a tool's name: he says plainly that he couldn't do it."),
            fixed("The version in its properties", "JAI.exe's properties in Windows said version 3.1.0; now they show the version it is."),
        ],
    },
    Release {
        date: "2026-12-02",
        name: "Quick and right, and a face of his own",
        entries: &[
            better("He thinks like ROSE", "Thinking, he turns side on: rings on one lit axis, parted past his circle; then he faces you."),
            better("An icon that is him", "His core with \"J.A.I.\" in its middle; on the taskbar a white J in his yellow rings."),
            new("He thinks in depth", "Thinking, his rings part to the front and back; two inner rings rock and flare edge on.", "thinking_in_depth"),
            fixed("No flicker as he starts thinking", "His rings jumped by dozens of turns a frame as thinking began or ended, after a while."),
            better("Simple questions, answered at once", "The first word comes after about half a second, not one to three seconds as before."),
            better("Typed questions too", "Typed, muted and night-time questions carry the same one short note and answer as quickly."),
            better("Right more often", "One plain, exact sentence: 23 of 24 simple facts right in a test, up from 18."),
            better("Jokes stay fresh", "A joke, a story or a poem is still told a new way each time."),
            better("He says what he cannot do", "An order nothing carried out is answered with that, never with \"done\"."),
            fixed("Pause and stop reach Sonora", "\"Pause\" and \"stop\" pause Sonora through its own remote control, and check that it stopped."),
            fixed("A stop names only what stopped", "A player is named as stopped only when it took the pause."),
            fixed("No wait on the first order", "The voice model loads at the start, not with your first order (that took 8.6 s)."),
            fixed("No wait while he learns", "What he learns of your wording is written down in the background (one order waited 3.4 s)."),
            better("Scans keep out of the way", "His file, app and song indexes use the disk only when nothing else needs it."),
            fixed("German slips are caught", "An answer that slips into German is caught in its first words and asked again in English."),
            fixed("\"Who wrote Faust\" stands alone", "A short whole question is no longer taken for a follow-up and read with the last exchanges."),
        ],
    },
    Release {
        date: "2026-12-01",
        name: "A brain that needs no graphics card",
        entries: &[
            new("A brain on the processor", "He thinks on the processor alone: 1.3 GB on disk, 2.3 GB of memory, no video memory.", "brain"),
            new("He understands by example", "An order said a new way is matched to orders he knows; the model writes its call.", "by_example"),
            new("He learns your wording", "What he worked out once he knows at once next time. \"That's not what I meant\" undoes it.", "learnt_orders"),
            better("A small engine", "The model is one 1.3 GB file and its engine 47 MB; the old engine alone was 1.9 GB."),
            better("A short prompt", "For an order the model reads a few tools and examples, not all 140 tool descriptions."),
            better("He gives way to what you do", "His engine runs below everything else: a game or a video keeps the processor."),
            fixed("Sonora plays the playlist itself", "He presses the playlist's own Play in Sonora: it plays and shuffles as when you do it."),
            fixed("Cards open in the middle", "A report's cards come up together in the middle of your screen, not in its top left."),
            fixed("Only your own moves are remembered", "A window keeps the place you dragged it to, never one he pushed it to."),
            fixed("Cards keep off the system column", "The board lays its cards out beside the system column while that stands in its place."),
            fixed("Windows fit the monitor", "A window opens no larger than the monitor it opens on."),
            fixed("The corner orb keeps its place", "The orb was placed anew every two seconds, off whatever window stood near it."),
            fixed("\"Mach den Core zu\"", "It closes his core view, as \"put the core away\" does, not a program called core."),
            fixed("\"Skip this track\"", "\"Skip this track\", \"skip the song\" and \"next one\" are the next song."),
            fixed("J.A.I.OS: one desktop, not two", "His own board no longer opens fullscreen over J.A.I.OS's desktop and taskbar."),
            fixed("J.A.I.OS: it mends its graphics driver", "An NVIDIA card without its driver gets it installed by itself; he tells you to restart."),
            fixed("J.A.I.OS: old NVIDIA cards", "A card from before 2018 keeps the driver the hardware check chose for it."),
            fixed("J.A.I.OS: a microphone he hears you by", "At the start a real, plugged-in microphone becomes the default, unmuted and turned up."),
            better("J.A.I.OS: the brain is in the package", "llama.cpp's server comes with J.A.I.; no Ollama package or graphics add-on is needed."),
        ],
    },
    Release {
        date: "2026-11-27",
        name: "Sonora plays lists, windows keep apart, J.A.I.OS hears",
        entries: &[
            better("Playlists play as themselves on Sonora", "\"Play my Focus playlist\" starts it as Sonora's Play does, so shuffle mixes that list alone."),
            better("Sonora with any music service", "Playlists, albums and songs of any service Sonora is signed in to, not only Spotify's."),
            fixed("No music card in the corner", "Music playing no longer puts a card with its keys in the bottom right of your screen."),
            fixed("Windows no longer open on each other", "A card or the system column opens beside your other windows; growing, it pushes them aside."),
            fixed("J.A.I.OS: he hears you", "He waits for the sound server, takes your default microphone, and reopens one gone quiet."),
            fixed("J.A.I.OS: the graphics driver", "The installer gives an NVIDIA card its driver when the hardware check left it without one."),
            fixed("J.A.I.OS: laptop microphones", "Intel's Smart Sound firmware is installed, which a laptop's built-in microphone needs."),
            better("J.A.I.OS: smooth windows", "On Linux his windows draw together once per refresh instead of each waiting for one in turn."),
            fixed("J.A.I.OS: a quicker desktop", "The desktop draws four times quicker and the core twice as quick, so it answers clicks sooner."),
            better("J.A.I.OS: drawn on every core", "His desktop and core are drawn by all of the processor's cores together, several times quicker."),
        ],
    },
    Release {
        date: "2026-11-26",
        name: "Alarms, better ears and windows that make way",
        entries: &[
            new("Alarms", "\"Set an alarm in 20 minutes\" or \"for 7 pm to call mum\": it rings until you stop it.", "alarms"),
            new("How he listens", "\"Only answer when I say your name\", or \"answer when you're spoken to\".", "listening_modes"),
            new("Bless you", "He hears you sneeze and says \"Bless you, Sir.\"", "bless_you"),
            new("Apps by what they are", "\"Open the trash bin\", \"open my mail\": the place, or the app of that kind you have.", "apps_by_kind"),
            better_see("Protocols by voice", "\"Add play my rock playlist to the gaming protocol\"; rename, take out, delete.", "protocols"),
            added("Close your browser tab", "\"Close my current browser tab\": the browser's tab, even with another window in front."),
            better("Windows open in front, in the middle", "A window he opens comes up in front of every other, in the middle of your screen."),
            better("Others make way", "\"Move the earth window to the middle\": his windows standing there glide aside."),
            fixed("He no longer answers himself", "Over speakers his own voice coming back no longer stops him or reads as an order."),
            fixed("No claps while not listening", "Told not to listen, he hears no claps or knocks either."),
            fixed("Fewer false claps", "Typing, a ticking clock or a sound the model is unsure of no longer counts as claps."),
            fixed("Any curve in the plotter", "\"Plot me x^3\" or \"plot sine of x and x cubed\" draws those curves, not x²."),
            fixed("Plotter window", "One header; the input line and its ADD key stay in their column; its own hint."),
            fixed("Contacts window", "One card per person: the name over number, email and WhatsApp; no second heading."),
            new("The corner orb and starting muted", "\"Only show the corner orb when you're talking\", \"always start muted\".", "orb_and_start"),
            new("Which version he is", "\"Which version are you on?\"; your friends' versions show in the account list.", "version"),
            better("One account, several PCs", "Logged in on a desktop and a laptop: an order for that PC reaches both, games kept apart."),
            fixed("A random song from a playlist", "\"Play a random song from my Focus playlist\" plays one of its songs, not its first."),
            fixed("He no longer calls you Earth", "A misheard \"call me Earth\" is undone; a title he stores now always matches your settings."),
            fixed("Windows move to your main monitor", "\"Move the protocol window to my main monitor\" moves it; it no longer reads your mail."),
            fixed("Lyrics and subtitles stay as you set them", "On or off, the lyrics and live subtitles stay so after a restart; also rows in the settings."),
            better("Smoother scrolling, lighter on your PC", "The settings, console and changes now draw apart from the board, not with its every frame."),
            new("Follow a flight's every move", "A followed plane glides on between fixes, its trail and the way to its airport drawn.", "flight_follow"),
            fixed("Why a flight can't be found", "He says why: no aircraft in the receivers' reach, none on that route, or the feed down."),
            new("His core's other versions", "\"Show me the simpler version of your core\": his files as points joined by their links.", "core_versions"),
            better("Turn his core any way", "In the core view a drag turns it on over the top and round: every side, no stop."),
            new("Live cameras as the films show them", "\"Show me a random live camera\"; every feed numbered, its lamp, place and frame age.", "live_cameras"),
            better("Live cameras in more places", "Eight more networks: Georgia, Nevada, Ontario, Alberta, Atlantic Canada and Yukon."),
            fixed("3D houses seen from a low angle", "Houses behind the middle fall back into the deep, not a tangle; far roofs carry no label."),
            fixed("The J.A.I.OS stick under 2 GiB", "His heavy tools are left off the install stick, which only shows the installer."),
            fixed("J.A.I.OS's brain on the graphics card", "The installer adds Ollama's part for the card: CUDA on NVIDIA, ROCm on AMD, else Vulkan."),
            new("Wi-Fi, Bluetooth, power plan, dark or light", "\"Wi-Fi off\", \"airplane mode on\", \"high performance mode\", \"switch Windows to dark mode\".", "pc_switches"),
            fixed("\"Mach Platz\" moves him aside", "Said alone, it moves his core out of the way again; \"mach Platz frei\" still frees disk space."),
            fixed("\"Restore my last session\" is all of it", "It brought back his windows alone; now it is \"where was I\": programs and folders too."),
            fixed("Replies that stopped at \"J.\"", "\"Bring back my windows\" stopped at the \"J.\" of \"J.A.I.\"; now it says the whole sentence."),
            fixed("Short German answers", "A one-line German answer slipped past his English-only rule; it is asked again in English now."),
            fixed("Weather without WhatsApp", "\"What's the weather in Berlin?\" cited WhatsApp's pages; the search is \"weather Berlin\" now."),
            fixed("Linux: system folders are safe", "His file tools could write to /etc or /usr on Linux: the guard read paths the Windows way."),
            fixed("Linux: textures of models made on Windows", "A model that names its textures the Windows way (\"tex\\wood.png\") finds them on Linux too."),
            fixed("Linux: a cat is a cat", "\"Make me a drawing of a cat\" showed nothing on Linux: \"cat\" was taken for the program cat."),
            better("Orders understood quicker", "\"When can I see the ISS?\" took 2 ms to understand, now 0.5 ms; \"open my browser\" a third."),
            fixed("\"Close the Earth\" run together", "\"Close the Earth\" heard as \"closely earth\" went unanswered; it closes the Earth now."),
        ],
    },
    Release {
        date: "2026-11-25",
        name: "J.A.I.OS",
        entries: &[
            new("The system by voice", "On J.A.I.OS: \"install Firefox\", \"update yourself\", \"undo the last update\".", "system_by_voice"),
            new("His own desktop", "On J.A.I.OS he is the desktop: a taskbar, the [J] menu, your icons, his core.", "jaios_desktop"),
            new("Room for J.A.I.OS", "\"Make room for J.A.I.OS\": he says what C: can give, suggests a size, asks, shrinks C:.", "jaios_room"),
            new("A J.A.I.OS stick", "\"Make a J.A.I.OS stick\": the newest image from GitHub, checked, written, read back.", "jaios_stick"),
            better("Log in or register when installing", "LOG IN with your admin account: no other PC needed, and this PC becomes a Main PC."),
            better("No second background", "On J.A.I.OS the assistant leaves the desktop to his shell; its lamp shows what he does."),
            added("The [J] menu takes orders", "Type in the [J] menu (or press Meta): a program opens, anything else is an order for him."),
            added("Notification cards", "On J.A.I.OS every program's notifications are cards in his look; volume shows on screen."),
            added("Safe mode desktop", "If his shell fails three times in a minute, KDE's own desktop opens instead."),
            added("The J.A.I.OS installer", "Eight pages in his look, English or German: language, disk, account, user, summary."),
            added("Beside Windows, safely", "Into free space, an erased disk or a partition; Windows' own partitions are never taken."),
            added("btrfs, snapshots and Limine", "btrfs with CachyOS's subvolumes, LUKS2 on request, Limine remembering the last entry."),
            added("Secure Boot kept on", "In Setup Mode the installer enrolls his own keys beside Microsoft's and signs his start."),
            added("The installer as a preview", "Off the stick, jai --os-install is a preview on a sample PC that changes nothing."),
            added("Ready for J.A.I.OS?", "\"Is my PC ready for J.A.I.OS?\": UEFI, Secure Boot, BitLocker, Fast Startup, room, image."),
            added("Fast Startup off", "\"Switch off Fast Startup\": Windows shuts down fully, as a dual boot needs."),
            added("J.A.I.OS root core", "jai --system installs, updates, rolls back and runs commands as root, for the group jai."),
            added("Daily update check", "Once a day he tells what updates wait, never in a game; each update takes a snapshot first."),
            added("His own login screen", "J.A.I.OS logs in through him on greetd: he knows your voice, the password is still asked."),
            added("A system switch for accounts", "Root on J.A.I.OS is its own switch in the accounts window; \"everything\" leaves it out."),
            added("J.A.I.OS's look", "jai --os-look draws the boot animation, boot menu, KDE's colours and the logo from his theme."),
            added("J.A.I.OS packages and install stick", "The os/ folder: its settings, the packages jai, jaios-settings and jaios, the stick's profile."),
            added("J.A.I.OS workflow", "GitHub builds the [jaios] repository and the ISO, and starts the stick in QEMU to check it."),
        ],
    },
    Release {
        date: "2026-11-22",
        name: "Plots, flights and your own claps",
        entries: &[
            new("Rewrite what you selected", "\"Fix the grammar of this\", \"make this more formal\": rewritten offline, pasted over it.", "rewrite"),
            new("Where was I?", "\"Where was I?\": what you had open comes back, and he tells you what you asked last.", "where_was_i"),
            new("Wake your other PCs", "\"Wake up Max's PC\": a Wake-on-LAN call, and he tells you once it is up.", "wake_pc"),
            new("Countdowns", "\"Count down to my exam on 12 March\": a card on the board; the briefing counts too.", "countdowns"),
            new("Free up space", "\"Free up some space\": what old temp files and the Recycle Bin hold, emptied on your yes.", "free_space"),
            new("What colour is this?", "The colour under the mouse, named, with its hex code on your clipboard.", "colour_picker"),
            new("Is it down?", "\"Is YouTube down?\": whether it answers from your PC and how fast, or if it's your line.", "is_it_down"),
            new("Your last download", "\"Open what I just downloaded\" opens it; \"show my last download\" points to it.", "last_download"),
            new("Recent files", "\"Open the document I had open yesterday\", \"what did I work on this morning?\"", "recent_files"),
            new("Files by voice", "Select it in Explorer: \"rename this to Exam notes\", \"zip these\", \"print it twice\".", "file_orders"),
            new("Pictures smaller or converted", "\"Make this picture smaller\", \"convert this to JPG\": a copy beside the original.", "picture_copies"),
            new("A QR code for anything", "\"Make a QR code for this\": the selected link or text as a QR code on the board.", "qr_code"),
            new("Copy a path, make a folder", "\"Copy the path of this\", \"make a new folder called Exams\"; \"undo that\" takes it back.", "path_and_folder"),
            better("More ways to say it", "\"Show the board\", \"Jay liked this song\", \"the sound settings\", \"in a new window\": understood."),
            new("A plot you edit like GeoGebra", "\"Zoom in\", \"x from -5 to 5\", \"put a point at (2, 3)\": by voice or by hand, offline.", "plot_lab"),
            better("Walk around a 3D simulation", "Drag to turn it, right-drag to move, the wheel to zoom, a double-click to reset."),
            new("Flights tracked on the Earth", "\"Track a flight from Frankfurt to New York\": he finds one in the air and follows it.", "flight_tracking"),
            better("The Earth guesses the place", "\"Show me the capital of France\" flies to Paris: a place described is a place found."),
            better("Web search with its sources", "Two engines, two pages read; \"what are your sources?\" lists where an answer came from."),
            better("Pictures, the thing's own first", "\"Show me a picture of the Eiffel Tower\": Wikipedia's own picture of it comes first."),
            new("Go on where he was stopped", "Stopped mid-sentence, \"continue\" has him go on with what he was saying.", "continue_speech"),
            new("How he addresses you", "On first start he asks: Sir, your name, or no title. Change it in the settings or aloud.", "address"),
            new("Translate anything", "\"Translate good morning into Japanese\": shown, said and copied, in a moment.", "translate"),
            added("Updates from GitHub on other PCs", "A newer release comes to your other PCs by itself, even while the main PC is off."),
            new("Your own claps and snaps", "\"Learn my claps\": he keeps a print of five of yours and knows each one by it.", "own_sounds"),
            fixed("Taught claps and snaps, every time", "Soft snaps and claps in an echoing room come through; typing, voices and knocks never."),
            better("A sound sets a protocol off quietly", "A clap or a snap runs its protocol without a word, unless the protocol says one."),
            better("He acts on his best guess", "An order the model did nothing about: what it clearly meant is done, when a word undoes it."),
            better("Smooth on a busy PC", "His windows draw first, and his glides and his core keep real time however slow the PC is."),
            fixed("A window of his to another monitor", "\"Move the admin window to my second monitor\" moves it, and says monitor 2."),
            fixed("A playlist's card shows the song", "A started playlist shows the song playing in it, not its owner's account id."),
            fixed("Index tabs never twice", "Two windows no longer wear the same number when one before them came and went."),
            fixed("Every window draws in turn", "A menu under the turning Earth or a running simulation no longer stands still: all draw."),
        ],
    },
    Release {
        date: "2026-11-21",
        name: "Keys, ears and control",
        entries: &[
            better("A protocol in one line", "\"Activating the Gaming Protocol, Sir\", then its steps run quietly; questions are answered."),
            fixed("Claps and snaps, heard", "Soft claps, claps at any pace and finger snaps are heard: no more clapping hard."),
            better("Windows thrown from the core", "A spark leaves his core, runs out along its line, and the window unfolds where it lands."),
            better("Smooth windows", "Dragging and scrolling run at your screen's full rate, however many of his windows are open."),
            fixed("Wallpaper Engine through him", "See-through and quiet for two minutes, he leaves your wallpaper the room it needs on the card."),
            better("A lighter PC beside him", "On a full graphics card his model leaves it after two quiet minutes; say his name, he is back."),
            better("Instant Replay only when wanted", "The screen is recorded only once you switch Instant Replay on in the Integrations window."),
            better("Playlists guessed", "\"Play my rock playlist\": the list with that word, yours first, then the one you played last."),
            fixed("Downloads go on where they broke", "A cut-off download (\"error decoding response body\") goes on where it stopped."),
            new("See-through background", "\"Make your background transparent\": your wallpaper, Wallpaper Engine's too, shows behind him.", "see_through"),
            added("He guesses what you meant", "\"Open the backgrounds window\" finds no program: he opens what you most likely meant."),
            better("Every window sized by hand", "All his windows are resized at their edges and corners, like any other window."),
            better("The Features tab, complete", "It lists first what is said aloud, the news, sounds, protocols and more, each with TRY."),
            fixed("THEN I DO scrolls", "A protocol with many steps scrolls in the Protocol window, down to its last step."),
            fixed("\"Backgrounds\" and \"keybinds\"", "\"Open the backgrounds window\" and \"the keybinds window\" open his windows, no app search."),
            fixed("\"Admin pannel\" and every window", "\"Open the admin pannel\" opens his admin window, and a guess now knows every window of his."),
            fixed("The phone link, said honestly", "Tailscale's address, checked only inside your tailnet, says so; the home link stands open."),
            new("News by country", "\"The most important news from Germany\": that country's newsroom, word for word.", "news"),
            new("Sounds start things", "\"When I clap twice, open Spotify\": a sound starts a rule or a protocol.", "sounds"),
            added("He knows what he hears", "A sound model on this PC names claps, snaps, knocks, bells, phones, alarms, dogs and glass."),
            added("Someone else talking", "\"When someone else talks, tell me\": your voice print tells your voice from another."),
            better_see("Protocol window, clearer", "One list of all that starts by itself, each in two steps: STARTS WHEN, THEN I DO.", "protocols"),
            better("Claps counted", "Two and three claps are told apart; one clap, applause, typing or music are no claps."),
            new("Protocol window", "\"Open the protocol window\": your phrases, or what happens, and what he does then.", "protocols"),
            added("When a friend's PC does something", "\"Whenever Max plays Minecraft\" or \"when Max's PC comes online\" starts a protocol or a rule."),
            added("Your protocol's own words", "\"Wake up, daddy's home\", set as a protocol's phrase, runs that protocol before anything else."),
            added("A window for your background", "\"Open the background window\": a file, a folder or none for each monitor, and how it lies."),
            new("Simulations in 3D", "\"Make it 3D\": orbits sink into the wells of their gravity, the ripple tank stands up.", "simulations_3d"),
            fixed("A paused simulation", "Pause holds a simulation where it is; it used to start it over from the beginning."),
            fixed("Names among the planets", "Where planets crowd, a name moves to a free side of its planet instead of printing over another."),
            better("Windows keep apart", "He opens and moves windows into free room; on a full monitor, where they cover the least."),
            better("Windows slide", "A window he moves slides quickly to its new place instead of jumping there."),
            added("Media words without his name", "\"Pause\", \"play\", \"mute\", \"unmute\" or \"continue\" alone work at once, without \"Jay\"."),
            better("Songs are not orders", "While music plays, a sung line without his name is the song's, not an order."),
            added("Goon mode", "\"Activate goon mode\" opens a private window of your browser."),
            added("Now playing, switched off", "\"Hide the now playing\", or its row in the settings, takes the song away from his orb."),
            fixed("Songs said without the player's notes", "Starting a song he says its name, no more \"playing 0:00 of 3:51, liked\"."),
            fixed("\"Back in Black\" by AC/DC", "A copy filed under the song's own title no longer wins over the song by its band."),
            new("Hotkeys", "\"Open the hotkeys window\": every key of his, in any program or game; SET, then the new key.", "hotkeys"),
            added("A key for the microphone", "Your microphone on and off by a key of your choice, in any program or game, with a sound."),
            better("Straight answers", "Touchy questions, rough words and research get a straight, full answer: no lectures or dodging."),
            added("Corrections and stutters", "\"Open Chrome, uh, I mean Firefox\" opens Firefox; \"Open the… never mind\" is taken back."),
            new("Sonora, at once", "Your songs and playlists, private or not downloaded, start at once; the queue and more by voice.", "sonora"),
            better("He waits for the rest", "A sentence that stops on \"and\" or \"no wait\" gets a person's pause; half an order never runs."),
            added("He picks for unclear orders", "\"Show me the moon\": the likeliest way, a picture, a 3D model or a simulation, and he says which."),
            added("Asks before building a tool", "Where no tool of his can do it, he asks \"Shall I build a tool for it?\"; your yes builds it."),
            fixed("\"Zeig mir\" a thing", "\"Zeig mir das Sonnensystem\" no longer looks for a window of that name."),
            better("Hearing on the graphics card", "A larger Whisper on the graphics card: fewer wrong words, German too, and faster than before."),
            new("Ten new simulations", "Orbits, ripples, standing waves, Doppler, sound, light, springs, bouncing balls, 3D surfaces.", "simulations"),
            better("Simulations in the new look", "Collisions and interfering waves are drawn as light on black glass, like the new ones."),
            better("Better pronunciation", "Dates, years, money, units, times and German names are said the way a person says them."),
            better("Clearer windows", "The board's keys stand in groups, settings rows have hairlines, account options are in words."),
            better("Lighter beside a game", "Behind a game his music ring and simulations draw far less, and Whisper leaves the card."),
            new("Your own background", "Pictures, videos and slideshows on his black, behind the board or alone, per monitor.", "background"),
            fixed("Test runs leave your phone link alone", "A test session no longer opens the worldwide phone link, which took yours over."),
            fixed("Orders taken for programs", "\"Open bubblesort\" opens the sorting simulation; \"open three random windows\" no app search."),
            fixed("Wallpaper Engine is no game", "Wallpaper Engine's window no longer starts game mode; games named \"Crash …\" now do."),
            fixed("Orders for another PC", "\"Move JAI on Max's PC to the background\" and \"send to Max's PC: …\" now reach Max's PC."),
            fixed("The standing wave's legend in words", "Its legend names the nodes and antinodes in words, not in symbols the font may lack."),
            fixed("False alarms in the full self-test", "The full self-test no longer fails on windows over the core, closed blocks and the page keys."),
        ],
    },
    Release {
        date: "2026-11-20",
        name: "Accounts, other PCs and Linux",
        entries: &[
            new("J.A.I. on Linux", "The same program built for Linux: his ears, voice, brain, HUD, music, volume and windows.", "linux"),
            added("Window orders on KDE Plasma", "Focus, minimise, full screen, snap, tile and move windows between monitors work on KDE Plasma."),
            added("The desktop background on KDE", "Background mode and the corner orb work on KDE: below every window, on every virtual desktop."),
            added("The tray icon on KDE", "His icon sits in KDE's system tray with the same menu as on Windows."),
            added("Music and media keys over MPRIS", "Music and media keys on Linux talk to Spotify, VLC, browsers over MPRIS; searches play too."),
            added("Volume of single apps on Linux", "The volume mixer on Linux sets single apps and the microphone through PipeWire."),
            added("Reading the screen on KDE", "Screen reading, OCR and \"copy the text\" work on KDE through KWin screenshots and tesseract."),
            added("Webcam, replay and brightness on KDE", "The webcam, instant replay, monitor brightness and the clipboard work on KDE."),
            added("Typing and keys on KDE", "Typing, hands-free keys and the browser's address work on KDE through Plasma's fake input."),
            added("Disk map and radar on Linux", "The disk map, network radar and guardian read this Linux PC: disks, trash, ARP, pings."),
            added("Subtitles, widgets and more on KDE", "Live subtitles, ghost mode, desk widgets, the clipboard history and shortcuts work on KDE."),
            added("One file installs him", "One file each for Windows and Linux, on GitHub and your phone page: a new PC or an update."),
            added("Start with Windows", "Say \"start with Windows\", or tick it in the settings or the tray: he starts when you log in."),
            better("Installing on another PC", "A new PC downloads nothing from yours: J.A.I. and his engine come from GitHub."),
            better("Power and lock on Linux", "On Linux, shut down, restart, lock and sleep go through logind and KDE's own lock screen."),
            better("PC questions on Linux", "On Linux he finds frozen windows, checks the mic, lists pacman updates, opens Discover."),
            better("Games and the engine on Linux", "On Linux the language engine dies with J.A.I., and Steam games and video memory are found."),
            better("Apps, position and files on KDE", "Apps start from their desktop entries; GeoClue gives your position and Dolphin shows files."),
            better("KDE checked against a real KWin", "Every update is checked against a real KWin on Arch: windows, keys, quick tiles, his background."),
            fixed("Tiling on the monitor you name", "\"Tile on monitor 2\" tiled the third monitor or found none; it tiles the one you name now."),
            fixed("The webcam on Linux", "The webcam never opened on Linux: its picture format was asked with a request of the wrong size."),
            fixed("Your microphone at login", "When your microphone came after J.A.I., he kept another; he switches to yours once it's there."),
            fixed("Building on Arch", "Built on Arch, whisper's bindings lost their fields; the README's command builds him now."),
            fixed("itslearning works again", "Schule@BW sign-in stopped on the wrong page; he reads your tasks and announcements again."),
            new("J.A.I. on other PCs", "Install him on a friend's PC: your PC stays the main one, sends orders and they can't touch it.", "other_pcs"),
            new("Accounts for everyone else", "Only your voice and phone may do everything; anyone else needs an account that only asks.", "accounts"),
            new("The accounts list", "\"Open the accounts list\": passwords, every permission one by one, pauses, topics, PCs.", "accounts"),
            new("The admin window", "\"Open the admin window\": every window he has, yours first; other PCs ask for your sign-in.", "admin"),
            added("Friends may do everything on their PC", "EVERYTHING on their PC: all you can do there, settings too; your PC and others stay yours."),
            better("Your PC has switches of its own", "What a friend may on your PC, by phone or voice, is chosen apart; at first only talking."),
            better("The accounts list, laid out", "Each account: their PC, your PC, topics, PCs, what he did; features in the Lab's groups."),
            new("Always your desktop", "He is your desktop's background on every PC from the first start, never a window of his own.", "desktop_background"),
            better("The floating orb over your desktop", "Orb mode and mini mode float in front of your work while he stays the desktop behind it."),
            fixed("The desktop is asked again", "When the desktop would not take him, he became a window for good; he asks again until it does."),
            fixed("SCREENS as the desktop", "SCREENS moved his background like a window; now it spans your monitors or moves his emblem."),
            fixed("Hiding no longer loses him", "\"Hide\" or the close key on his background left the desktop without him; he stays now."),
            fixed("No freeze as a card shrinks away", "A card squeezed to nothing as a window closed stopped his HUD for seconds; no longer."),
            new("\"Who am I speaking with?\"", "A voice he has never heard is asked its name and learnt; it may ask questions, nothing more.", "unknown_voice"),
            added("Each phone knows its own place", "\"Where am I\" on a friend's phone answers with where that phone is, not where you are."),
            added("The phone page wears a theme", "Your PC's theme, or one picked under LOOK on the phone itself; your saved themes too."),
            better("A permanent address for the phone", "With Tailscale on this PC the phone's address is the same forever, for free."),
            fixed("The permanent address comes back", "When Tailscale Funnel failed at start, he tries it again every five minutes and switches back."),
            better("As many custom themes as you like", "A theme made without a name no longer replaces the last one: it is \"Custom 2\", and on."),
            fixed("The phone page's rough edges", "Its folds, ticks, lists and number fields looked like a browser's; now they wear his look."),
            fixed("Widget windows say CLOSE", "A widget in a window of its own showed POP OUT and REMOVE; it has one CLOSE key now."),
            fixed("No leader into empty space", "A closed or minimised window kept its line from the core; the line goes with the window now."),
            fixed("A crowded city turns smoothly", "With thousands of houses in view the Earth lagged; a frame of them costs about half what it did."),
            better("The Earth comes much closer", "The wheel and \"zoom in\" go down to 30 m, a house filling the window (was 250 m)."),
        ],
    },
    Release {
        date: "2026-11-19",
        name: "Every panel in the new look",
        entries: &[
            new("Landmarks on the Earth", "\"Show me the Statue of Liberty\" flies to it; a building stands among the houses in 3D.", "earth_landmarks"),
            better("The houses rise as holograms", "Traced on the ground, then risen in a wave from the middle, with windows and a tower's scale."),
            new("The Earth in 3D", "Near the ground the camera leans back over the town; the right button tilts and turns it.", "earth_3d"),
            added("Streets and water on the hologram map", "From a town's outline down: its streets by rank, rails, rivers, lakes and the streets' names."),
            fixed("No hidden Edge any more", "Signing in to itslearning started a hidden Edge at every briefing; he starts no browser now."),
            fixed("Windows opened together no longer stack", "Opened at once, they all came up where each last stood alone; a taken spot is skipped now."),
            fixed("No black pane behind a closing window", "As a window folds up or unfolds, what stands behind it shows through instead of a black pane."),
            new("The houses of a town in 3D", "Down at street level the Earth raises every house as a block model of light.", "earth_houses"),
            better("Flying to a town goes down to it", "\"Fly to Berlin\" ends with the town in view to its outline, not as a dot on a continent."),
            better("The hologram map is dark glass up close", "From a town down its land was one flat olive field; it sinks into the glass now."),
            new("He decides, and he has opinions", "\"Open a few random windows\" is his own pick; asked what he thinks, he says so.", "his_own_mind"),
            fixed("English unless you ask for German", "A question about Germany counted as asking for German and switched his language guard off."),
            fixed("Borders and cities on the hologram Earth", "NASA's label tiles come back empty now: names and borders are Esri's in both looks."),
            fixed("The QR window fits its window", "Its long link pushed every line out past both edges; it wraps now, and the view scrolls."),
            better("Every window is a real window", "Nothing he opens stands inside his own window any more, with the live desktop on or off."),
            better("Windows open beside the core", "A new window takes a place about the core: beside him, the next on the other side."),
            better("Leaders run to the real windows", "The board draws a line from the core's circle to each of his windows on its screen."),
            better("Windows wear the panel's header", "Index tab, title in wide capitals and state lamp, as a block on the board had."),
            better("No more dock and detach", "The keys and orders that moved a view on and off the board are gone: nothing docks."),
            better("The block shortcuts are gone", "Ctrl+W, Ctrl+G, Ctrl+P and Ctrl+E only acted on a block inside his own window."),
            fixed("The canvas is black again", "The film grain was four times too strong since 11 November: a grey fog over the black."),
            fixed("The clock stays off the core view", "The desktop clock was drawn over the sphere while the core view was open."),
            fixed("Feature Lab lines end where they should", "A description was cut inside \"e.g.\"; it ends at its first full sentence now."),
            better("Every panel in the new look", "Earth, radar, research, lab, 3D studio, pictures, mixer and the rest: light on black glass."),
            better("The disk map is panes of light", "A folder is faint glass in its file type's colour with a bright edge, not a solid block."),
            better("The Earth is dark glass", "The holographic globe is a dark ball with dots of light and lit coasts, not an olive one."),
            better("Block titles stay whole", "A narrow block lets its keys step back before its title is cut."),
            better("\"Show everything\" ends the calm mode", "The readouts at the top and bottom come back at once."),
            better("One settings panel", "Core, core size, opacity, name and window size are rows of the one panel: \"open settings\"."),
            better("Settings that did nothing are gone", "Panel hiding, zen mode, background colour, corner rounding and the old theme list."),
            better("A window in a theme of its own", "\"Make that window red\": that window alone wears the red theme, frame and content."),
            better("\"Darker\" and \"lighter\" pick a theme", "The canvas is always black: \"make it darker\" is Graphite, \"a bit lighter\" is Mono."),
            better("Old theme words still work", "\"Iron man\", \"stealth\", \"matrix\" and the like choose the nearest of the eight themes."),
            better("Light in every theme", "Windows open with their glow, and the display finish shows, in Mono and Graphite too."),
            fixed("\"Make the orb bigger\" works again", "The core grows and shrinks with a glide, by voice or in the settings panel."),
            fixed("\"The black and white theme\" is one order", "It was cut at its \"and\" into two look changes and answered twice."),
            added("\"Close the chat\", \"show the chat\"", "The conversation block above the bottom strip goes and comes by voice, never Discord."),
            fixed("Wrapped lines on this page", "A description that wraps stays under its own start, not under the tag."),
        ],
    },
    Release {
        date: "2026-11-18",
        name: "The hologram interface",
        entries: &[
            new("An interface drawn from scratch", "Light on black glass: white structure, your yellow for what is live, a real glow.", "hologram_interface"),
            new("Two cores", "Simple is an instrument of rings, complex the sphere of circuitry: \"switch to the complex core\".", "two_cores"),
            added("Black and white, and six more themes", "Mono, Arc Reactor, Hot Rod, Gamma, Vibranium, Ember, Graphite: \"the black and white theme\"."),
            better("Windows open about the core", "The first beside it at eye level, the next on the other side, later ones along its circle."),
            better("Windows are drawn, not shown", "A spark in the corner, a line of light, the frame unfolding from it, then its rows."),
            better("Numbered windows", "Every window carries an index tab in the order it was opened, as on a drawing."),
            better("The core is his clock", "Its scale ring ticks the seconds, an arc shows the minutes, a block the hour."),
            better("His voice and yours", "His own voice lights the core's inner ring in your yellow; yours shows as white ticks round it."),
            better("New lettering", "Wide capitals for labels, thin squared figures for readings, plain sentences for the rest."),
            better("A new icon", "The core in your yellow on a black disc."),
            better("A top rail of words", "The header is words on a hairline: what is open is a solid block of your yellow."),
            better("The rule answers his voice", "The filament under the rail widens and brightens while he speaks, and so does his first circle."),
            better("Windows tied to the core", "A leader runs from his circle to every open window; light runs out along it while he speaks."),
            better("Plates everywhere", "Board blocks, windows, cards and questions are one plate: cut corner, three ticks, an index tab."),
            better("New keys, switches and sliders", "Keys lean, switches slide, a slider is a hairline with a ruler; every panel uses them."),
            better("Charts of light", "Bars are faint panes under a bright cap, on a scale of hairlines; no more olive fills."),
            better("Notifications and the edge light", "Cards are plates with a chip; the screen's edge lights as a filament, not a painted frame."),
            better("The idle dial", "The time in thin figures inside a dial: the seconds as sixty marks, the minutes as an arc."),
            better("He draws himself at start-up", "A spark, the axes, then ring after ring of light, and the parts that are really up."),
            better("The phone page", "The same plates, leaning keys and lettering on your phone."),
            fixed("\"Shut off my PC\" asks first", "It closed an app named \"off my pc\"; now it asks to shut the PC down, also when misheard."),
        ],
    },
    Release {
        date: "2026-11-17",
        name: "The Stark look",
        entries: &[
            new("The Stark look", "Stark's workshop design in your yellow: hairline light, sharp frames, radial readouts.", "stark_look"),
            better("Room between the blocks", "Blocks on the board and in the window float apart instead of touching."),
            better("Finer lines", "Brackets, tabs, rings and chart lines are drawn as hairlines, as Stark draws light."),
            better("White titles, marked frames", "Every block is titled in white; a tab, a dash and a tick ruler mark its top edge."),
            better("Sharp panels everywhere", "Panels are cut glass: two corners cut off, fine scan lines, nothing rounded."),
            better("A workshop table", "Faint rings, a tick dial and a crosshair lie under the board, as on Stark's table."),
            better("Hologram chart bars", "Chart bars are light: a hairline edge, fine scan lines and a bright cap."),
            better("The core as a radial HUD", "The core sphere sits in a ring of ticks and turning arcs; its modules are rings of light."),
            better("A readout round the emblem", "The emblem's counter-rings, a turning outer readout and four bearings."),
            added("Stark Red theme", "The films' red with hologram blue and steel frames: \"change the theme to Stark\"."),
            fixed("No freeze on a click", "Opening a window of his own or a caption froze the whole HUD; both draw normally now."),
            fixed("Questions go on sooner", "Some questions were read twice on the fast path; now once, up to a millisecond sooner."),
        ],
    },
    Release {
        date: "2026-11-16",
        name: "A hundred small things",
        entries: &[
            added("Home, found and confirmed once", "He finds where you live himself and asks you once; your yes keeps it."),
            added("Sunrise and sunset", "The briefing and the desk clock tell when the sun rises or sets, worked out offline."),
            added("Rain against your day", "Rain is set against your school day: an umbrella when it falls as you leave."),
            added("Your schedule in English", "German lessons, appointments and itslearning titles are read out in English."),
            added("Briefing parts by voice", "\"Leave the news out of my briefing\", \"put the weather back in\", \"what's in my briefing?\""),
            added("A service that needs a hand", "A failing WebUntis, itslearning or email is told plainly, with a card and its fix."),
            fixed("The weather in your own town", "The briefing named a district near you; it now finds your town and asks Open-Meteo."),
            fixed("Close all windows closes the cards", "Widget cards close too, but not your lists or a running timer; \"thank you\" first works."),
            fixed("A bare yes closes nothing", "A \"yes\" when he asked nothing no longer closes or opens a program on a guess."),
            fixed("No orb while not listening", "Under \"stop listening\" the corner orb no longer flies out at every noise; it stays put."),
            better("A film look", "Hairline frames on whole pixels with corner brackets, and no halos round the blocks."),
            better("A calmer emblem", "Thinner rings, and a core whose light breathes slowly at rest."),
            better("A quieter canvas", "Less grain and dust on the glass, and no scratches."),
            better("A steady desk clock", "Its digits are even-width, so the time does not shift as the minutes turn."),
            added("Tomorrow at school", "\"What do I need tomorrow?\": the lessons in order, what to pack, and the exam's lesson."),
            added("Your homework, ticked off", "\"What homework is left?\"; \"maths homework done\" ticks it."),
            added("Points and averages", "\"I got 13 points in physics\": kept, with the average per subject and overall."),
            added("A study plan before each exam", "\"Make me a study plan\"; \"add my study plan to the calendar\"."),
            added("The week ahead", "\"What's my week like?\": exams, homework due, appointments and days off, Monday to Sunday."),
            added("School holidays", "In the holidays no school alarm and no bedtime nudge; the briefing says when school starts."),
            added("Is this equation right?", "\"Is x = 5 right for 3x + 5 = 20?\": checked, and solved step by step."),
            added("How do you spell it?", "\"How do you spell Straße?\": the word, letter by letter, in English or German letter names."),
            added("Where you put things", "\"My keys are in the drawer\"; later \"where did I put my keys?\" tells you, and when you said it."),
            added("Birthdays", "\"Max's birthday is on 3 March\": told the evening before and that morning, as are the calendar's."),
            added("What to wear", "\"Do I need a jacket?\": answered from the forecast for the hours you are out."),
            added("Named timers", "\"A 10 minute pizza timer\": each running timer gets its own ring round the orb, with its name."),
            added("Which app is frozen", "\"Is anything frozen?\" names it and ends it after your yes."),
            added("Who holds a port or a file", "\"Who is using port 8080?\", \"who has report.docx open?\"; ended on your yes."),
            added("What starts with Windows", "\"What starts with Windows?\"; \"stop Discord from starting with Windows\" after your yes."),
            added("App updates", "\"Are there updates for my apps?\" lists them; your yes installs them in the background."),
            added("My mic doesn't work", "Privacy switch, default microphone, mute, level and sound: the first thing at fault."),
            added("Your code, by voice", "\"Build my project\", \"what's the state of my project\", \"write me a commit message\"."),
            added("Games you don't play", "\"Which games haven't I played in months?\": biggest first, with the space they take."),
            added("Minecraft worlds backed up", "Once a week and on \"back up my worlds\": each instance's worlds, the last five copies kept."),
            added("Without internet", "The drop and the return are told; searches and the weather answer from their last copy."),
            added("A safe start", "A new build that fails to start twice gives way to the last one that ran well."),
            better("The part an app plays", "\"Open my editor\", \"pause the music app\": your own apps for each part."),
            better("Back at the PC", "After a while away he wakes up for you, not during a game."),
            better("Clashes in the calendar", "A new appointment that clashes with another one is told when it is set."),
            better("Lists, links and paths read aloud", "A pause after each list line; links as \"github dot com slash …\"; folders by name."),
            better("A quieter voice at night", "At night he speaks a little slower."),
            better("A drive running full", "Below a tenth free on a drive, told once per crossing."),
            better("Start-up problems first", "A missing model or a full drive is the first thing he says at the start."),
            better("Searches asked twice", "The same search within a quarter of an hour answers at once from what was found."),
            better("Blocks that open like windows", "Each block's title decodes as it opens, the same entrance his windows have."),
            added("Closed blocks wait in the tray", "A closed block stays dim in the tray for ten minutes; a click brings it back."),
            better("The block you point at", "While the pointer rests on one block, the others step back a little."),
            added("Undo after a change", "[ UNDO ] shows for six seconds after a change to the board."),
            added("Put a misheard order right", "Click the words he heard to correct them; the corrected order runs."),
            better("Figures that glide", "Gauges and meters glide, clock and timer digits roll, start-up lines type on."),
            added("A tour of the screen", "\"Show me around\": each part lights up while he names it."),
            better("Smooth at rest", "60 frames a second while you look, 10 when nobody is."),
            added("Windows like windows", "Double-click a title row for large; Esc closes a window of his."),
            added("Fling a block away", "A fast throw closes a block; pinned ones stay."),
            better("Keys that say their words", "A key's tip tells you what to say instead of clicking it."),
            better("Softer coasts and holograms", "The Earth's coasts glow faintly; holograms take a cool light."),
            better("Times read like a person", "\"Half past nine\", \"a quarter to ten\"; German times and units in German."),
            better("Game and app names", "Titles like \"Final Fantasy XIV\" are read as \"fourteen\"."),
            better("Questions sound like questions", "His voice rises a little at the end of a question."),
            better("Warnings slower, good news brighter", "A warning is said a touch slower, good news a touch quicker."),
            added("\"Go on\"", "Cut him off by mistake? \"Go on\" carries on from the start of that sentence."),
            added("Copy a window's text", "\"Copy the text of this window\": read by Windows' own OCR onto the clipboard."),
            added("Flashcards from a screenshot", "\"Make flashcards from my latest screenshot\": one card per vocabulary line."),
            better("Reading the screen without PowerShell", "Windows' own OCR is called directly: faster, and no window flashes."),
            added("Your Steam wishlist on sale", "A new discount is told once; \"anything on my wishlist on sale?\" lists them."),
            added("Money in other currencies", "\"50 dollars in euros\" at the central bank's daily rate, offline from the last copy."),
            added("Official weather warnings", "The weather service's warnings for your area, each told once; \"turn off the weather warnings\"."),
            added("Your lists on the phone", "Shopping and to-do lists on the phone page; a tick there ticks it on the PC."),
        ],
    },
    Release {
        date: "2026-11-14",
        name: "He in the background",
        entries: &[
            new("He as your desktop's background", "The board behind your icons, his views as real windows, the orb in a corner when you call.", "desktop_background"),
            better("His windows on call", "Ctrl+Alt+J or \"show your windows\": all of them in front, with a list to move or close each."),
            better("Windows open where you work", "A new window of his opens on the monitor you are using; beside a game, on another one."),
            better("Tidy on your word", "\"Tidy the windows\" lines his windows up; nothing lines up by itself any more."),
            better("Across monitors without a jump", "A block in your hand crosses from one monitor to the next; let go on the gap, it glides in."),
            better("The day on the background", "Running timers, planned orders and the song beside the emblem; what is next when you ask."),
            better("A clock on the desktop", "The time under the emblem, with the date and the weather. Drag it anywhere on any monitor."),
            better("The clock your way", "\"Clock with seconds\", \"12 hour clock\", \"hide the clock\"; a double click puts it back."),
            better("What's next, when you ask", "\"What's next?\" shows what comes beside the emblem for ten seconds, and he says it."),
            better("The emblem on any monitor", "Drag the big orb onto another monitor, or say \"move yourself to my second monitor\"."),
            better("Drag his windows by any bare part", "The whole title row and every empty part of a window of his moves it, not just its title."),
            better("His windows remember their place", "A window of his opens where it last stood, at the size it had."),
            better("Keep a window on top", "\"Keep the console on top\", or [ TOP ] in its bar: above other programs until you undo it."),
            better("His windows by voice", "\"Put the console on the left half\", \"move the text console to my second monitor\"."),
            better("The orb follows you", "Out in its corner, it glides to the monitor you go to."),
            better("The orb's own keys and size", "A right click on the corner orb: its keys. The wheel over it: larger or smaller."),
            better("The corner orb without its words", "\"Hide the words beside the orb\": the orb alone. A question for you still shows."),
            better("Words and progress on the orb", "Beside the corner orb: what was said. Round it: a ring for a running timer or a search."),
            better("The orb where you want it", "Drag the corner orb anywhere; it comes out there on that monitor. A click opens the console."),
            better("A game is left alone", "Beside a game: no mouse hook, a smaller click-through orb, windows on another monitor."),
            better("Orders with a delay", "\"Play music in one minute\", \"close the board at 18:30\"; \"what is scheduled\", \"cancel that\"."),
            better("He asks before a guess changes anything", "\"Did you mean: create a protocol called 'no think', Sir?\" Yes does it, anything else drops it."),
            better("Did you mean", "For an order he does not know, the closest ones he does: \"the first one\", or a click."),
            better("\"It\" is what you just did", "After the live background: \"throw it on all monitors\". After a switch: \"turn it off again\"."),
            better("Desk layouts and the coach by more names", "\"Save that desk layout as standard\", \"layout standard\", \"open your pronunciation coach\"."),
            better("Quicker when he is sure", "The careful second hearing only runs when the first was unsure. \"Don't listen\" acts at once."),
            better("\"Don't listen\" with an end", "\"Don't listen for ten minutes\" or \"until eight\": he listens again by himself and says so."),
            better("Reports and cards as real windows", "Each card of a briefing or a report is its own Windows window: taskbar, Alt+Tab, any monitor."),
            better("His windows in the taskbar", "His windows are windows of their own now: each has a key in the taskbar and a place in Alt+Tab."),
            fixed("The orb that shook", "The corner orb took a late report of its own flight for your hand and hopped between two spots."),
            fixed("The orb out for nothing", "An overlay nobody sees lay on the emblem and counted as a window: the orb came out for it."),
            fixed("No disc behind the corner orb", "The corner orb floats with nothing behind it; the words beside it keep their dark plate."),
            fixed("Corner orb only while the big one is hidden", "It flies back the moment the big orb is seen again, wherever on the desktop you put that."),
            fixed("The board froze beside a running simulation", "A window of his that draws without a pause took every turn to paint. The board draws on now."),
            fixed("\"Close the feature lab\" in its own window", "Views in windows of their own closed by their key only. They close by word now, all of them."),
            fixed("A closed window that turned black", "A simulation closed by hand stayed open and stood as a dark pane. It closes now."),
            fixed("\"Close all windows\" left the console", "His text console, the history and the camera are windows too, and close with the rest."),
            fixed("Rings that went round in steps", "As your background he drew 12 frames a second at rest and the corner orb 20. Smooth now."),
            fixed("The corner orb's corner", "It comes out bottom right, the words on the side of it that has the room."),
            fixed("Windows that closed as black panes", "The PC's window animations played a flat snapshot of each closing window of his. Not any more."),
            fixed("His own windows hide the emblem too", "A window of his over the big orb counts: called then, the orb comes out to its corner."),
            fixed("Under the taskbar", "His strips and the docked emblem keep to the work area: the taskbar cuts nothing off."),
            fixed("\"On my second monitor\" read the first", "\"What can you see on my second monitor?\" looks at that monitor now."),
            fixed("[ DOCK ] that closed and reopened", "As your background every view of his is a window: the key is gone there."),
            fixed("Windows that never showed", "\"How it works\" and detached windows stayed hidden. They are shown a surer way now."),
            fixed("Shown while not listening", "Under \"don't listen\" nothing he hears is put on screen, unless you ask for the subtitles."),
            fixed("A lyric taken for an order", "A song line stitched to a noise went to the model without your name. Not any more."),
            fixed("\"Subtitles off\" by voice", "The recogniser's filter threw away every sentence with \"subtitles\" in it."),
            fixed("Alignment help", "Gone, as you asked: no snapping and no guide lines when you move a block."),
        ],
    },
    Release {
        date: "2026-11-13",
        name: "His ear, the kit, and this list",
        entries: &[
            new("Dictation", "He types what you say into the app in front, in German or English.", "dictation"),
            new("Pronunciation coach", "Read a sentence aloud and see word by word what reached him.", "coach"),
            new("Hearing log", "What he heard lately; click a line to tell him what you meant.", "hearing_log"),
            new("Hands-free keys", "\"Next tab\", \"scroll down\", \"reload the page\" for the app in front.", "keys"),
            new("Monitor brightness", "The real brightness of your monitors, by voice.", "brightness"),
            new("Desk layouts", "Save where every window stands and bring it back by name.", "layouts"),
            new("Whenever-rules", "\"Whenever Minecraft starts, set the music to 20 percent.\"", "rules"),
            new("Sleep timer", "\"Stop the music in 30 minutes\", with the volume sinking first.", "sleep_timer"),
            new("Notebook", "Notes by voice, searchable, on the board.", "notebook"),
            new("Read aloud", "He reads the text you selected in any app.", "read_aloud"),
            new("Explain selection", "Select text anywhere and say \"explain this\".", "explain_selection"),
            new("Evening recap", "\"What did I do today?\": the day in a few lines.", "recap"),
            new("Internet doctor", "\"Why is my internet slow?\": where the fault lies, in plain words.", "doctor"),
            new("Privacy board", "Everything he keeps about you, each with a key to delete it.", "privacy"),
            new("Known guests", "Guests he knows by voice and name, and what each may do.", "guests"),
            new("Portrait dashboard", "A dashboard for your upright monitor, behind your windows.", "dashboard"),
            new("Snippets", "Stored pieces of text that he types for you.", "snippets"),
            new("The changes list", "This list, with an explanation window for every feature.", "changes"),
            better_see("The voice lock learns your voice", "It grows with every sentence that is yours and no longer turns you away.", "voice_lock"),
            better_see("His ear for your words", "He learns how your words arrive and puts them right before acting.", "ear"),
            better("Orders in your own words", "One order, many wordings: \"I need the mixer\", \"mach das Diktat an\", \"it's too bright\"."),
            better("A second, careful hearing", "An order that leads nowhere is listened to again, slower and wider."),
            better("Your name for him as it arrives", "\"They open the mixer\" in your own voice is an order for him."),
            better("Guest mode", "\"Let my friend speak for half an hour\": he answers to anyone for a while."),
            better("Talk to others is left alone", "With his window in front he no longer answers what you say to someone else."),
            better("The microphone gate follows your voice", "It opens for a quiet voice and narrows for a strong one, sentence by sentence."),
            better("No false start", "A quoted German title or a German timetable no longer makes him begin again."),
            better("Whose voice he answers to", "The header says VOICE: YOURS, LEARNING, GUESTS or ANYONE; a click switches the lock."),
            better("What did you just hear?", "He says the last thing he heard from you and what he took it for."),
            better("Shorter confirmations", "\"Done, Sir.\" instead of repeating what you just said."),
            better("Errors in plain words", "\"The service is having trouble on its side (503)\" instead of the raw error text."),
            better("Console history", "Arrow up and down bring back what you typed, after a restart too; Escape clears the line."),
            better("Blocks remember their place", "A block opens where you left it, after a restart too."),
            better("Grouped notifications", "Five messages from one chat are one card and one entry in the missed list."),
            better("What did I miss survives a restart", "The notification history is kept; \"clear my notifications\" empties it."),
            better("Subtitles where you want them", "\"Subtitles to the top\", \"subtitles on monitor 2\", \"subtitles follow my window\"."),
            better("Tray switches", "The voice lock, guests, night mode and the standby from the tray icon's menu."),
            better("Phone quick buttons", "Pause, next, louder, quieter, sleep timer, night mode and a note from the phone page."),
            better("German for more phrases", "The switches that only knew English know their German words too."),
            better("Undo for more", "Reminders, the listening mode, the subtitle bar, brightness, notes, rules and snippets."),
            better_see("Nightly backups", "A whole copy of his memory and the settings once a day, seven days kept.", "backups"),
            better("Dated logs", "Every log line carries its day; three old logs are kept instead of one."),
            better("Lighter when you are away", "With no key or pointer for two minutes the board draws a third of the frames."),
            better("Sooner at the window", "The icon and the ear's summary no longer hold the window back; the log times the start."),
            better("The changes box glows", "The CHANGES box is lit until you have opened the list for a new release."),
            better("The privacy board knows more", "Backups, typed lines, window places and notifications, each with its key."),
            better("Voice clips on your word", "\"Stop keeping my voice clips\" and \"keep my voice clips again\"."),
            better("Settings search in German", "\"Nachtmodus\", \"Hintergrund\", \"Stimme\" and \"Lautstärke\" find their rows."),
            better("Settings kept before an update", "The settings file is copied before a new version changes it."),
            better("The tray says who runs", "The menu's first line shows the version and since when he has been running."),
            better("Guest mode says when it ends", "A note on the board when the guests' time is up."),
            better("German everyday orders by sound", "\"Wie spät ist es\", \"nächstes Lied\" and others are in his phrase book from the start."),
            fixed("Live desktop background", "It was in the right place but never drawn on Windows 11's newer desktop."),
            fixed("Detaching a block", "Voice set-up, notifications, settings and text blocks closed instead of detaching."),
            fixed("A window detached a second time", "It could stay hidden for good; it shows itself again now."),
        ],
    },
    Release {
        date: "2026-11-12",
        name: "Look and feel",
        entries: &[
            added("Start-up sequence and idle screen", "He powers up in steps and dims to the clock when you are away."),
            added("Night mode", "Dim and quiet from ten to six, or on your word."),
            added("Mini mode", "The slim strip at the top of the screen instead of the full board."),
            new("Live desktop background", "The emblem, the clock and what he is doing behind your desktop icons.", "desktop_background"),
            added("Music visuals and lyrics", "The emblem moves with your music; the lyrics run along with the song."),
            added("Live subtitles", "What a video or a call says, as a bar over your screen, also in English."),
            new("Voice set-up and voice lock", "Six lines to learn your voice; then he answers to you alone.", "voice_lock"),
            added("Settings in one place", "One searchable panel for everything he can be set to."),
            added("Notifications and edge light", "What he showed while you were not looking, and a light at the screen's edge."),
            better("Blocks", "A plain frame, a lettered title, quiet keys; they snap into place."),
            fixed("Briefing after a long absence", "It was shown and never read out."),
            fixed("\"Close the windows\"", "It ignored the board's own blocks."),
            fixed("Music visuals", "They listened to the wrong output and stopped in quiet passages."),
        ],
    },
    Release {
        date: "2026-11-11",
        name: "J.A.I.",
        entries: &[
            better("A new name", "He is J.A.I. (\"Jay\") everywhere: files, settings, voice."),
            better("His name in the recogniser", "The short name is taken apart from the order it gets glued to."),
        ],
    },
    Release {
        date: "2026-11-09",
        name: "Earth, 3D and pictures",
        entries: &[
            added("The Earth on the graphics card", "Live layers, cameras, street view and satellites on a real globe."),
            added("3D studio and real models", "Thousands of real 3D models, and a model made from a photo."),
            added("Picture blocks", "Up to six pictures side by side, each detachable."),
            added("Arrange his windows by voice", "\"Move it to my second monitor\", \"make it bigger\"."),
            better("His voice", "The speech model gets the sounds it was trained on: clearer words."),
            better("Hearing in noise", "A wider listening window when people talk around you."),
            fixed("Detached windows", "They are owned by the board and no longer hide behind it."),
        ],
    },
    Release {
        date: "2026-11-08",
        name: "Reference panels and Away Mode",
        entries: &[
            added("Radar, disk map and Earth panels", "The reference panels with their entrance and exit."),
            added("Away Mode", "He watches while you are gone and tells you what you missed."),
            added("Tell me when", "\"Tell me when the download is done\", \"when Discord closes\"."),
            added("His own Discord account", "He can sit in a voice channel of your server and answer there."),
            better("Tests beside your work", "Test windows stay on the second monitor and never take the focus."),
        ],
    },
    Release {
        date: "2026-11-07",
        name: "Questions only read",
        entries: &[
            better("A plain question never acts", "\"Are you in orb mode?\" answers; it no longer switches it on."),
            better("Misheard commands", "More of what the recogniser writes for your orders is put right."),
        ],
    },
    Release {
        date: "2026-11-06",
        name: "Reflexes, mixer and the verifier",
        entries: &[
            added("Reflex router", "Everyday orders are carried out in a blink, without the language model."),
            added("Butler cards and the suggestion bar", "He offers what fits the moment; one click carries it out."),
            added("The exhaustive verifier", "Thousands of probes of himself before a build is packaged."),
            better("The mixer", "Rewritten: every app's own volume, on the device it really plays on."),
            better("Home screen across monitors", "The board spans your screens cleanly."),
        ],
    },
    Release {
        date: "2026-11-04",
        name: "Fixes from your screenshots",
        entries: &[
            fixed("\"... to Jarvis\" eaten", "The name stripper took words that belonged to the order."),
            fixed("The board", "Dragging, scrolling and paging of blocks."),
            better("Empty replies", "He asks the model again instead of saying nothing."),
        ],
    },
    Release {
        date: "2026-11-03",
        name: "Themes, Discord and the model's window",
        entries: &[
            added("Theme Studio", "Make your own theme; ready-made ones in neon and OLED."),
            added("Discord bridge", "He hears a call and can speak into it."),
            added("Feature Lab", "Every feature with a button to try it."),
            added("Gears", "Reflex for the quick, deep for the hard: the model thinks only when it must."),
            fixed("Cut-off prompts", "The prompt was longer than the model's window; replies came from half of it."),
        ],
    },
    Release {
        date: "2026-11-02",
        name: "The board",
        entries: &[
            added("The fullscreen board and the ring emblem", "The chat window became a canvas of blocks around the emblem."),
            added("Zero-VRAM standby", "He lets the graphics card go when you play, and is back on Alt+J."),
            added("Deep research", "Missions that read for hours and report on the board."),
            added("Tool Forge", "He builds himself small tools for orders he could not carry out."),
            added("The core view", "Every module he runs on, wired as it runs."),
            better("Grounded answers", "He acts on what you said, not on examples from his own instructions."),
            fixed("Silent hang after standby", "A cold model made him say nothing; he answers within 25 seconds now."),
        ],
    },
    Release {
        date: "2026-10-25",
        name: "Reflexes and volume",
        entries: &[
            added("Typo and mishearing repairs", "Slips of the keyboard and the recogniser are read as you meant them."),
            better("Volume in layers", "His voice, the music and the system, each on its own."),
            better("PC power", "Shutting down asks twice."),
            fixed("Calendar entries at 15h", "An hour written as \"15h\" landed at the wrong time."),
        ],
    },
    Release {
        date: "2026-10-24",
        name: "Voice input",
        entries: &[
            fixed("Voice input", "The name prompt, the beam for sentences and stitching across breath pauses."),
            better("German", "German is only taken for German when the recogniser is sure."),
        ],
    },
    Release {
        date: "2026-10-23",
        name: "A new voice and a quieter machine",
        entries: &[
            added("The film voice", "A new speech model and a voice shaped after the film's."),
            added("Silent commands", "Routine orders are carried out without a word."),
            added("Native replay", "\"Clip that\" saves the last seconds of your screen."),
            added("Pure orb mode", "Only the orb, anywhere on your screens."),
            better("Clean speech", "Nothing that is not meant to be spoken reaches his voice."),
        ],
    },
    Release {
        date: "2026-10-22",
        name: "Field systems",
        entries: &[
            added("Phone link", "Your phone as his satellite: chat, hold to talk, your position."),
            added("Network radar and simulation lab", "Who is on your network; physics and maths you can watch."),
            added("Fifteen field systems", "Price sniper, folder cleanup, oral exam, Minecraft doctor and more."),
        ],
    },
    Release {
        date: "2026-10-21",
        name: "School and mail",
        entries: &[added("Timetable, homework, mail and calendar", "WebUntis, itslearning, your mail and your calendar in one place.")],
    },
];

/// The explanations, by id.
pub const EXPLANATIONS: &[Explanation] = &[
    Explanation {
        id: "meaning",
        title: "Orders by their meaning",
        what: "An order need not be worded the way he knows it. A small model of sentences inside him compares what you said with the thousands of ways he knows of saying his orders, in English and in German, and does the one you mean: \"freeze the song for a sec\" pauses the music. What no word takes back he asks about first.",
        say: &["Jay, freeze the song for a sec.", "Jay, grab a picture of what's on my display right now.", "Jay, let me wave the pointer around with my fingers."],
        know: "It takes a few thousandths of a second, and nothing leaves the PC. After the update he spends about a minute in the background on it, once. \"That's not what I meant\" takes such an order back, and that sentence is never read so again.",
    },
    Explanation {
        id: "facts",
        title: "Facts from Wikipedia",
        what: "A question of common knowledge (how high, how old, when, who, which is the largest) is looked up at Wikipedia while you still speak. Where an article tells it he goes by that, and a date, a height or a number of people he reads out word for word; else he answers from what he knows himself. Ask on with \"when was he born?\" or \"and the Zugspitze?\": he puts the name back in and looks that up as well.",
        say: &["Jay, how high is the Zugspitze?", "Jay, who painted the Mona Lisa?", "Jay, when did the Titanic sink?"],
        know: "Only the words of such a question go to Wikipedia, and it takes about half a second. A question about yourself, your files or your day stays on the PC.",
    },
    Explanation {
        id: "his_day",
        title: "Your day, told",
        what: "Your calendar and your timetable, one question at a time: what is on, whether you are free at an hour, what comes next, when and where one appointment is and how long it lasts. He changes them too: moved to another day or hour, pushed back by a while, deleted once he has named the entry and you have said yes. Where he can't tell which one you mean, he names them and asks.",
        say: &["Jay, what's on my schedule tomorrow?", "Jay, am I free tomorrow at 4 pm?", "Jay, when is my dentist appointment?", "Jay, push my dentist appointment back by an hour.", "Jay, remind me an hour before my dentist appointment."],
        know: "\"I'm meeting Max tomorrow at three\" he offers to enter. A reminder the day before comes at seven in the evening, a week before a birthday or a feast at nine in the morning. He never empties the calendar in one go.",
    },
    Explanation {
        id: "right_after",
        title: "Changing what you have just set",
        what: "Right after an order that set something, \"it\" is that: \"make it eight\", \"no, at ten\", \"an hour later\", \"make it Friday\", \"cancel it\". It goes for alarms, reminders, timers, appointments and orders you put off, for two minutes and until you speak of something else.",
        say: &["Jay, move my reminder to ten.", "Jay, change the timer to fifteen minutes.", "Jay, what do I have to do today?"],
        know: "An hour without its half is the one nearer to the old one: a dinner at seven made eight is at eight in the evening. An appointment goes only after your yes, and \"undo that\" brings back what he changed last.",
    },
    Explanation {
        id: "corrections",
        title: "An order put right in a word",
        what: "Say only what was wrong: \"no, Firefox\", \"I meant Hamburg\", \"make it 40\", \"the right one\". He takes your last order, puts that in its place and carries it out. \"And Discord too\" does the same with something else, \"a bit darker\" goes on from there, \"do that again\" does it once more, and after \"wrong one\" he asks which you meant.",
        say: &["Jay, turn on the kitchen light.", "Jay, play some jazz.", "Jay, what's the weather in Stuttgart?", "Jay, translate good morning to French."],
        know: "It goes for your last order, for two minutes, and only where he is sure what the new one is. A lamp he switched on by mistake goes off again, a window of his that was not meant closes. With \"answer only to his name\" on, his name belongs before it: \"Jay, no, Firefox\".",
    },
    Explanation {
        id: "orders_by_day",
        title: "An order for another day",
        what: "Any order he can carry out may wait for a day and an hour, or come again on days of the week. Without its hour he asks for it instead of doing it at once.",
        say: &["Jay, turn on night light on Friday at eight.", "Jay, open Spotify tomorrow at nine.", "Jay, play music every Monday at 8 pm.", "Jay, close Discord tonight.", "list my rules"],
        know: "They wait for you also over a restart; what fell due while he was closed he tells you of instead of doing it late. Those that come again are kept with your rules. The PC's power is asked about once, when you give the order, and announced a minute before.",
    },
    Explanation {
        id: "lists",
        title: "Lists of any name",
        what: "Beside your shopping list and your to-do list you can have a list for anything: packing, films to see, birthday wishes. Put things on it, tick them off, take them off, have it read out or ask whether something is on it.",
        say: &["Jay, make a packing list.", "Jay, add socks and a toothbrush to my packing list.", "Jay, is milk on my shopping list?", "Jay, take milk off my shopping list.", "Jay, clear my shopping list."],
        know: "\"It\" is the list you spoke of last. A list goes only by its own name, and \"bring back my windows\" returns one that was cleared by mistake.",
    },
    Explanation {
        id: "sums",
        title: "Sums and days, worked out",
        what: "The sums of every day are worked out instead of guessed by the language model: halves, thirds and doubles, percentages up and down, the average of a few numbers, a bill split between friends, feet and inches, spoons and cups. So are the calendar's own days: Easter, Mother's Day, the first day of summer, when the clocks change, which years are leap years.",
        say: &["Jay, what's a third of 90?", "Jay, what percentage is 30 of 120?", "Jay, how much is 5 feet 11 in centimetres?", "Jay, when is Easter?", "Jay, when do the clocks change?"],
        know: "It needs no internet and takes no time. Moving feasts are told as they are kept in Germany, so Father's Day is Ascension Day.",
    },
    Explanation {
        id: "school_hours",
        title: "When school starts, and what comes next",
        what: "Your timetable from WebUntis, one question at a time: whether there is school on a day, from when to when, which lesson is on and in which room, what comes next and when the next exam is. Lessons that are cancelled do not count, so \"when does school start tomorrow?\" is the first one that takes place.",
        say: &["Jay, do I have school tomorrow?", "Jay, when does school start on Monday?", "Jay, when is school over?", "Jay, what do I have next?", "Jay, when is my next exam?"],
        know: "It needs your WebUntis sign-in. In the evening \"when does school start?\" means the next day. After the last lesson \"what do I have next?\" tells the next entry of your calendar.",
    },
    Explanation {
        id: "music_moods",
        title: "Music for a mood",
        what: "Name a mood or a genre instead of a song. He looks through your own playlists for one that is called so (\"Quiet evening\" for something calm) and starts it; where there is none, Sonora or Spotify looks for a playlist of that kind.",
        say: &["Jay, play something calm.", "Jay, put on some jazz.", "Jay, play Christmas songs.", "Jay, play something heavier."],
        know: "Moods: calm, sad, happy, energetic, heavy, party, romantic, epic and Christmas. Genres and decades go by their own names: rock, metal, jazz, classical, lofi, 80s and so on. \"Play Happy\" is still the song.",
    },
    Explanation {
        id: "asks_for_detail",
        title: "He asks for what is missing",
        what: "An order that lacks one thing is no longer guessed at. \"Set a timer\": \"For how long, Sir?\" \"Ten minutes.\" The same goes for an alarm without a time, a reminder without a day, a message without words, a program or a playlist without a name. And an appointment you tell him of he offers to enter in your calendar.",
        say: &["Jay, set a timer.", "Jay, remind me to call Max.", "Jay, send Max a message.", "Jay, I have a dentist appointment on Friday at three."],
        know: "Your next words complete the order, with his name or without. After twenty seconds he no longer waits for them.",
    },
    Explanation {
        id: "light_talk",
        title: "Jokes, riddles and facts",
        what: "Told at once from a hand-picked list, none of them twice before all were told. A riddle waits two minutes for your guess, and he says whether it is right. Greetings, thanks and small questions about himself he answers at once as well.",
        say: &["Jay, tell me a joke.", "Jay, give me a riddle.", "Jay, tell me a fun fact.", "Jay, another joke."],
        know: "\"I give up\" gets you the answer of a riddle. A joke about something you name (\"a joke about cats\") the language model still makes up. Stories, poems and speeches it writes in one go, as long as you want them.",
    },
    Explanation {
        id: "game_frames",
        title: "Your game's frames",
        what: "Ask how your frames are and he counts them for two seconds: the frame rate and its slowest moments. Ask why the game lags and he names what holds it back (the graphics card, its memory, heat, the processor or another program) and what helps. When you close a game he keeps how it ran.",
        say: &["Jay, how are my frames?", "Jay, why is my game lagging?", "Jay, how did my game run?"],
        know: "Nothing is put into the game or drawn over it. While a game is in front he looks for three seconds a minute and keeps the last ten sessions of each game on this PC. Beside a game he draws less himself. Talk that isn't for him, and a plain order he heard clearly (\"pause\", \"cancel the timer\"), stay off the graphics card. On Windows he only names what holds a game back.",
    },
    Explanation {
        id: "chess",
        title: "Chess with J.A.I.",
        what: "The board opens in a window of its own. Say a move (knight to f3, pawn takes d5, castle short), click it or drag the piece. Beside the board you choose one of eleven opponents by their Elo, or two players at this PC, and how the board and the pieces look and move. The right mouse button draws arrows and marks squares; a click clears them.",
        say: &["Jay, let's play chess.", "Jay, play chess against a 1200.", "Jay, start a new chess game as black.", "Jay, make the chess board blue.", "Jay, use wooden chess pieces.", "Jay, make the chess pieces move faster."],
        know: "While it is your turn a legal move needs no name in front of it. The Elo is an estimate on chess.com's scale, from hundreds of games the opponents played among themselves and against Turing's Turochamp, a program with a known rating. J.A.I. thinks on the processor, for less time beside a game, so he plays a little weaker then. The game is kept when you close the window or J.A.I. The pieces are drawn for J.A.I., in chess.com's style; its own pictures are not in here, but the key SETS OF MY OWN takes any set you have.",
    },
    Explanation {
        id: "chess_puzzles",
        title: "Chess puzzles",
        what: "The key PUZZLES puts a position from a real game on the chess board. The other side has just moved, and one line of moves is right: find the first, he answers, find the next. A sign says whether it was right, and a wrong move goes back. Your own game waits meanwhile and comes back with MY GAME.",
        say: &["Jay, give me a chess puzzle.", "Jay, a harder chess puzzle.", "Jay, what's my chess puzzle rating?"],
        know: "Your puzzle rating starts at 800 and moves with every puzzle, far at first, so it soon stands where you do. A hint leaves it as it is; a wrong move or the solution costs some. The 2,991 puzzles are a choice from Lichess's free collection, from 400 to 2800, and none comes twice until you have had them all.",
    },
    Explanation {
        id: "chess_review",
        title: "What a chess game was worth",
        what: "When a game is over, the key REVIEW has J.A.I. judge every move. Each one wears a sign as on chess.com, and beside the board stand how accurately both sides played, a graph of the chances and what a slip cost. A green arrow shows the better move, and you can play on from any position.",
        say: &["Jay, review the chess game.", "Jay, how did I play?", "Jay, who is winning?", "Jay, what opening is this?", "Jay, review the chess game I copied."],
        know: "He judges with his own engine on the processor, about ten seconds for a long game and nothing beside it. That is the view of a player of about 2200, so a deep idea of a grandmaster may look like a mistake to him. A game from elsewhere comes in as text (PGN), which chess.com and Lichess offer under Share. The names of the openings are Lichess's free collection.",
    },
    Explanation {
        id: "call_mute",
        title: "Mute and deafen yourself in a call",
        what: "In Discord he presses its own mute and deafen, so your friends see it there. In any other program he mutes what it records from your microphone. He still hears you either way.",
        say: &["Jay, mute me in Discord.", "Jay, unmute me in Discord.", "Jay, deafen me in Discord.", "Jay, mute me in the game."],
        know: "Discord's own keys need a Discord application of yours, once: the one your Stream Deck uses, if you say yes to it, or one entered under Quick Connections. Without it he mutes what Discord records, until the call ends. If he quits, Discord may take his mute back. “Mute my mic” without a place is his own ear: he stops listening.",
    },
    Explanation {
        id: "linux_games",
        title: "Does a game run on Linux",
        what: "He looks the game up in three public lists: Steam for a Linux version, ProtonDB for how it runs through Proton, and Are We Anti-Cheat Yet for whether its anti-cheat lets Linux in. His written answer has the details.",
        say: &["Jay, does Elden Ring run on Linux?", "Jay, can I play Valorant on Linux?"],
        know: "It needs the internet. Only the game's name goes out, to Steam's search, and its Steam number, to ProtonDB. The answer is what players report, so yours can differ.",
    },
    Explanation {
        id: "screenshots",
        title: "Screenshots by voice",
        what: "He takes a picture of the monitor you are working on and puts it with your screenshots. Name the window, a monitor or everything for something else.",
        say: &["Jay, take a screenshot.", "Jay, take a screenshot of this window.", "Jay, take a screenshot of everything."],
        know: "The files go to Screenshots in your Pictures folder, named by the date and time. “Show my latest screenshot” opens it, and “send mom the last screenshot” sends it once you say yes.",
    },
    Explanation {
        id: "private_voice",
        title: "A private voice",
        what: "J.A.I. can use a voice you import for his spoken replies. The same English voice reads numbers, short answers and longer replies. The natural mix uses gentler filtering on soft syllables. The bright mix brings out consonants and reduces room sound more strongly. Both keep the speaker's pitch.",
        say: &["Jay, what time is it?", "Jay, what's on my calendar today?"],
        know: "Use --voice-import with four to ten seconds of clear speech you have permission to use. The first import downloads the models. The voice stays on this PC. Synthesis is an approximation. The original voice remains available if a model cannot load.",
    },
    Explanation {
        id: "room_objects",
        title: "Find an object on camera",
        what: "Show me opens the clearest live view and outlines the object. Track keeps looking as it moves. Ask where he last saw it to check the saved location without starting a camera. What he has no name for, a blanket or a jacket, he looks for in the picture and tells you where it lies.",
        say: &["Jay, show me where my mouse is.", "Jay, where is my blanket?", "Jay, track my mouse.", "Jay, where did you last see my phone?", "Jay, stop watching.", "Jay, forget object locations."],
        know: "He knows 365 kinds of everyday things. Only the last confirmed camera, place and time of each kind are saved, on this PC. He cannot tell which of two similar mice is yours. Stop watching keeps the last locations.",
    },
    Explanation {
        id: "camera_questions",
        title: "Ask what he sees",
        what: "Hold up your fingers and he counts them. Hold something up and he names it or reads what it says; while he watches, “What's this?” is enough. He tells you what you are doing, how you look, who is with you and whether your headset is on. When he isn't watching, he turns the camera on for the answer and off again.",
        say: &["Jay, how many fingers am I holding up?", "Jay, what do I have in my hand?", "Jay, what am I doing?", "Jay, how do I look?", "Jay, am I alone?", "Jay, what can you see?"],
        know: "Counting takes a second. Naming and describing takes a few seconds more and 3 GB of free memory, and needs his picture model: 668 MB, fetched once. Everything is worked out on this PC. Small or blurred things he can only guess.",
    },
    Explanation {
        id: "hand_control",
        title: "Your hands as mouse and remote",
        what: "Raise your open hand to the camera for a third of a second. Then one finger moves the pointer and a pinch clicks, or carries the window you point at when you move. Open thumb and finger slowly while your hand stands still: the window gets bigger, and smaller as they close. Two pinching hands do the same. A pinch with the middle finger right-clicks, two fingers scroll, three set the volume. A small card shows what he reads.",
        say: &["Jay, what gestures do you know?", "Jay, do you see my hand?", "Jay, why don't my gestures work?", "Jay, turn off gestures.", "Jay, turn on gestures."],
        know: "Close your hand to pause or play, swipe to the side to skip, take your hands down to let go. Your hand may be as close to the camera as twenty centimetres; in the middle of its picture he reads it best. It works while he watches and never beside a game. The open hand also silences him while he speaks, and a thumb up or down answers his question. With others in the room only your own hands count.",
    },
    Explanation {
        id: "friends_call",
        title: "Your friends in a Discord call",
        what: "Once you tell him to listen to your call, he hears the others through what Discord plays, never your microphone. A friend who says his name gets an answer that you and the call hear: the time, the weather of a town, a sum, a joke, a question about the world. What would do something on your PC he puts to you first, and only your own yes does it. Your messages, your day and where you are he tells nobody.",
        say: &["Jay, listen to my Discord call.", "Jay, talk to my friends.", "Jay, what did they just say?", "Jay, stop listening to the call."],
        know: "“Talk to my friends” lets the call hear everything he says; “be quiet in the call” lets him only listen. On Linux his voice goes straight into what Discord records, beside your microphone, and your sound routing stays as it is. What he heard he keeps in memory for half an hour, never in a file. He listens only when you ask, and forgets it all when you stop him.",
    },
    Explanation {
        id: "hand_windows",
        title: "Windows that go where you mean",
        what: "While your hand steers, brackets show for a moment which window your finger means. Pinch and carry it, and a frame shows where it will stand: at the side of a screen a half, near a corner a quarter, at the top the whole screen. Open your fingers in a quick movement and it flies to the next screen. A window that filled its screen fills the other one too, and one of a program whose windows usually stand somewhere goes there.",
        say: &["Jay, turn on gestures.", "Jay, what gestures do you know?", "Jay, do you see my hand?"],
        know: "Anywhere else it stays where you left it, wholly on one screen, and sides that nearly touch meet. If he guessed wrong, take it again right away: this time it stays exactly where you put it. What he learns of your places stays on this PC. The page of the gestures has a switch for all of it.",
    },
    Explanation {
        id: "hand_hologram",
        title: "Holograms in your hand",
        what: "While your hand steers, point at something he draws and pinch: you hold it, and it turns as your hand moves. Let go in the movement and it spins on. Pull two pinching hands apart, or thumb and two fingers, and it grows. That goes for 3D models, the Earth, his mind, the simulations, the map of a research and pictures you have zoomed into.",
        say: &["Jay, show me a gear in 3D.", "Jay, show me the earth.", "Jay, show me your brain."],
        know: "When you let go, the pointer is back where you took hold: pinch again and turn it further. The same pinch moves a slider, a chess piece or the core on his board. To move the window itself, pinch it by the bar at its top.",
    },
    Explanation {
        id: "target_practice",
        title: "Target practice",
        what: "Twenty-four targets float up in a window, first one at a time, in the end three at once and drifting. Shoot them with a pinch of your hand, or with the mouse. A quick hit near the middle counts more, a row of hits more still, and he keeps your best by hand and by mouse.",
        say: &["Jay, start target practice.", "Jay, what's my best score at target practice?", "Jay, starte die Zielübung."],
        know: "It teaches him as well: who shoots at a target means its middle, so with every shot he learns where you point when your finger shows him that place. When the round is over he tells how far off he read your finger at first and at the end. For that he has to have been shown your screens once.",
    },
    Explanation {
        id: "point_words",
        title: "The words you point at",
        what: "While your finger moves the pointer, “that” is also the words under it: the whole paragraph, on any screen, in a picture or a video too. Brackets close round it, and he translates it, reads it to you, explains it, sums it up or copies it. “What's that?” is about a picture there. Nothing has to be marked first.",
        say: &["Jay, translate that.", "Jay, read that to me.", "Jay, what does that mean?", "Jay, copy that.", "Jay, was heißt das?"],
        know: "Without your finger he takes the text you have marked, as before, and if there is none the words under the mouse. Everything is read on this PC. Letters of thirteen pixels are large enough. “What's that?” asks the picture model of the room camera, 668 megabytes once.",
    },
    Explanation {
        id: "power_later",
        title: "Shut the PC down at a time",
        what: "Shutting down, restarting, sleeping and locking wait for the time you name. He asks once before a shutdown or a restart, with the time in the question, and keeps it among what is scheduled. A minute before it is due he tells you, and a card holds the way out; saying nothing means yes.",
        say: &["Jay, shut down the PC in half an hour.", "Jay, put the PC to sleep at 23:00.", "Jay, cancel the shutdown.", "Jay, fahr den PC in zehn Minuten herunter."],
        know: "Until it is due, “what's scheduled?” tells you of it. In the last minute only a clear no stops it, so “stop the music” is just about the music. If the PC slept through the time, nothing is done late.",
    },
    Explanation {
        id: "when_done",
        title: "When this is done, do that",
        what: "Give him an order and what it waits for, in either order: “When the download is done, shut down the PC”, “stop the music after this song”, “when I'm done playing, open my homework”, “when GitHub is back up, open it”. He watches for it and carries the order out the moment it happens.",
        say: &["Jay, stop the music after this song.", "Jay, when the download is done, shut down the PC.", "Jay, when the film is over, put the PC to sleep.", "Jay, when I'm done playing, open the mixer.", "Jay, wenn der Download fertig ist, fahr den PC herunter."],
        know: "He can wait for downloads in your browser and in Steam, a timer, the song or film that plays, the game you are in, a program, build or installation that runs, and a website that is down. The PC's end is announced a minute before, and a “no” calls it off. “What is scheduled?” lists the order, “cancel that” drops it. If the download is cancelled, nothing is carried out, and if he is restarted meanwhile he tells you that he no longer waits.",
    },
    Explanation {
        id: "screens_off",
        title: "Screens off by word",
        what: "All your monitors go dark at once, as they do after a while without you. The PC goes on with everything: music, downloads, a build. Move the mouse or press a key and they are back. Name one, and that one goes dark alone.",
        say: &["Jay, turn off the screens.", "Jay, turn off the left monitor.", "Jay, black out the side monitors.", "Jay, turn the left monitor back on.", "Jay, turn off the screens in ten minutes.", "Jay, when I play, turn off the side monitors.", "Jay, schalte den linken Monitor aus."],
        know: "The desktop has one switch for all of them. So one alone is covered in black and its brightness goes down as far as it can: it still glows a little. What stands on it goes on beneath. A click on it lights it again, as bright as it was, and so does the end of J.A.I.",
    },
    Explanation {
        id: "light_pen",
        title: "The light pen",
        what: "A sheet of nothing lies over your screen, and you draw on it with light: hold the mouse button, or pinch in front of the camera while your hand steers. Whatever the screen shows goes on beneath it. Rest a moment at the end of a stroke and it is put right: a level line, an arrow, a circle, a box, a triangle.",
        say: &["Jay, let me draw on my screen.", "Jay, draw in red.", "Jay, keep the drawing.", "Jay, stop drawing.", "Jay, lass mich auf dem Bildschirm zeichnen."],
        know: "The right button rubs out the stroke under it, the wheel makes the pen thicker or thinner, Ctrl+Z takes back and Esc puts the pen away. “Keep the drawing” leaves it over your windows while you work on, and clicks go through it. “Save the drawing” puts a picture of the whole screen with your screenshots. On Windows you draw on a photograph of the screen.",
    },
    Explanation {
        id: "hand_that",
        title: "That, and there",
        what: "While your finger moves the pointer, “that” is the window it points at and “there” is the place. Say “put that over there”: he takes the window you pointed at first and stands it where you point in the end, on any screen. “Close that”, “minimise this” and “make that full screen” mean the window under your finger too.",
        say: &["Jay, put that over there.", "Jay, close that.", "Jay, bring Discord over here.", "Jay, stell das da hin."],
        know: "He goes by where your finger rested while you spoke. With a name, as in “put Discord over there”, he needs only the place, and without your finger “over here” is the screen you are working on. A window that fills its screen fills the other one as well.",
    },
    Explanation {
        id: "meant_for_him",
        title: "Whether you mean him",
        what: "When somebody speaks while he does, he falls silent and listens. Your name for him, an order or a question stops him. Talk among friends does not: he goes on from his last pause. In a call or a game he needs a clear order or his name.",
        say: &["Jay, show me where my keyboard is.", "Show me where my keyboard is, Jay."],
        know: "He weighs the words, what was said before and how it sounds, and learns how you speak to him: loudness, pace and the language you keep for him. Of several sentences only the one with his name is his. With speakers instead of headphones he may hear himself, so there he speaks on until he knows.",
    },
    Explanation {
        id: "hold_on",
        title: "Hold on, go on",
        what: "Say “hold on” or “wait” while he speaks. He is quiet and listens. “Go on” takes his answer up again from the sentence you stopped him in.",
        say: &["Jay, hold on.", "Jay, go on.", "Jay, warte mal."],
        know: "He keeps the rest for two minutes. Right after “hold on” no name is needed.",
    },
    Explanation {
        id: "step_out",
        title: "Up for a moment",
        what: "Tell him that you are going to the toilet, to the kitchen or to eat. A video that plays is paused until you are back. Your music plays on.",
        say: &["Jay, I'm going to the toilet.", "Jay, I'm gonna eat something.", "Jay, I'm back."],
        know: "If he watches the room, the video plays on by itself when he sees you again.",
    },
    Explanation {
        id: "hand_aim",
        title: "Where your finger points",
        what: "Show him your screens once. A ring stands on one after the other: hold your fingertip over it, as you see it, until it closes. From then on a quick move puts the pointer where you point, on every screen, near the camera or far from it, and with a slow one you aim. A pinch takes the window your finger is over.",
        say: &["Jay, calibrate my hand.", "Jay, learn where my screens are.", "Jay, forget where my screens are."],
        know: "Three screens take about half a minute, and your arm may tremble a little. After the middle come the lower corners: hold your hand so high that the camera sees it there. Beside the ring you see it as the camera does; a ring it can't see your hand at is left out. To get to a screen out there, hold your hand at the edge of the picture: the pointer runs on by itself. Right before the lens a small move goes a long way, so that you still get everywhere. A click after a quick move teaches him what you meant by it. If the camera is turned, he sees it by the room behind you. If it stands elsewhere, two clicks put him right. He keeps numbers, never a picture. Without the rings the pointer goes as far as your finger does: 36 centimetres are the width of the main screen, and a quick move goes farther.",
    },
    Explanation {
        id: "own_signs",
        title: "Hand signs of your own",
        what: "He knows sixteen signs, and you can teach him eight more: any shape of your hand you like. Hold it up and still for two seconds. He learns it on the spot, for either hand, draws it on the page of your gestures and asks what it shall do: any order you could say, or a click.",
        say: &["Jay, let me make my own gesture.", "Jay, let me show you my right click.", "Jay, make a gesture that opens Discord."],
        know: "Your signs work at any time, like a thumb up, also while your hand steers the PC. If he takes yours for one of his, press “It's a sign of my own” while you show it. One that looks just like a sign he knows he can't tell apart, and he says so. He keeps numbers and the drawing of the hand on this PC, never a picture. Put the originals back forgets them all.",
    },
    Explanation {
        id: "own_gestures",
        title: "Gestures of your own",
        what: "The page shows every gesture as the hands that make it, beside what it does. Click one to change the fingers, the movement or the deed. Or show it to the camera: one sign after the other, both hands, a shape in the air. It can click, scroll, carry a window or give any order you could say.",
        say: &["Jay, edit my gestures.", "Jay, let me show you a new gesture.", "Jay, when I make a fist, open Spotify.", "Jay, when I swipe up, take a screenshot.", "Jay, when I do this, lock the PC."],
        know: "If you haven't said what a new one is for, he asks once he has seen it. A gesture has up to six steps, and he waits two and a half seconds for the next one. Changes count at once; Undo and Put the originals back bring the old ones back. A sign that no resting hand makes, like a thumb up, works any time. Every other needs your raised open hand first.",
    },
    Explanation {
        id: "camera_share",
        title: "One camera for him and Discord",
        what: "Linux gives a webcam to one program at a time. Ask him once and enter your password: from then on there is a second webcam, J.A.I. Camera. Choose it in Discord, Zoom or your browser, and both of you see the same picture.",
        say: &["Jay, share my camera with Discord."],
        know: "On Windows nothing needs setting up. On Linux it uses the kernel module v4l2loopback, which CachyOS brings along; on Arch install v4l2loopback-dkms first. To undo it, delete jai-camera.conf in /etc/modprobe.d and in /etc/modules-load.d.",
    },
    Explanation {
        id: "room_photo",
        title: "A photo of you",
        what: "Ask for one and you see yourself as in a mirror, with the seconds counting down. Then he takes six pictures in a blink, keeps the clearest and shows it to you. “Another one” takes the next.",
        say: &["Jay, take a photo of me.", "Jay, take a photo in ten seconds.", "Jay, mach ein Foto von mir."],
        know: "It is the only picture of you he ever keeps, and only when you ask for it. It lies in Pictures/JAI on this PC. If he isn't watching, the webcam comes on for the photo and goes off again.",
    },
    Explanation {
        id: "camera_memory",
        title: "What he saw",
        what: "While he watches, he notes when you leave and come back, when someone else comes in and what you held up. Ask him whenever you like. In Away Mode he also writes to you on Discord when someone enters your room.",
        say: &["Jay, when did I leave my room?", "Jay, how long was I away?", "Jay, was anyone in my room?", "Jay, how long have I been sitting?", "Jay, what did I show you?", "Jay, forget what you saw."],
        know: "He keeps words and times for 30 days, on this PC and without a picture. Say “remember my face” so that he can tell you from your visitors, and “remember this person as Max” for a friend who agrees to it.",
    },
    Explanation {
        id: "party_export",
        title: "Export a song's party lyrics",
        what: "While a song plays, ask for a video. He uses the full song, its timed lyrics and your look. The MP4 goes to Downloads under the artist and title.",
        say: &["Jay, export me this song.", "Jay, export me this song's party lyrics.", "Jay, how far is the export?", "Jay, cancel the export."],
        know: "He needs FFmpeg. Local files can keep playing. For a supported stream he restarts the track once and records just that player. Leave it playing until captured. He stops if the player cannot be isolated.",
    },
    Explanation {
        id: "fairy_film",
        title: "Fairy in Block World",
        what: "Play Fairy by John Michael Howell. Follow the feather from the pier, fly over a village, dive into a book and run a moonlit road. The words are part of the landscape.",
        say: &["Jay, start party lyrics.", "Jay, party lyrics in changing styles.", "Jay, party lyrics in the Block World style."],
        know: "Set Block World hero and Block World fairy under LOOK. First use needs the game assets and the two skins. With the automatic style the story runs from the opening to the last page. Pause and seek move the entire scene with the song.",
    },
    Explanation {
        id: "room_camera",
        title: "Room camera",
        what: "He watches through your webcam, a Tapo camera or both, with no window open and also after a restart, until you tell him to stop. The window shows what he sees: your outline and hands in lines of light, the things around you, his readings and what happened.",
        say: &["Jay, start watching.", "Jay, show me what you see.", "Jay, hide the camera preview.", "Jay, open room camera.", "Jay, show both cameras.", "Jay, look left.", "Jay, follow me.", "Jay, stop watching me."],
        know: "One webcam he finds himself. A Tapo needs a camera account made in its app and a trusted network. First use downloads about 98 MB of models. Pictures stay in the memory of this PC: none is kept or sent. Beside a game he looks about once a second.",
    },
    Explanation {
        id: "camera_triggers",
        title: "Camera triggers for protocols",
        what: "Choose Camera under Starts when in a protocol: you stand up, sit down, leave, return, take your headset off or put it on, someone else comes in, or you hold up a sign with your hand. Combine it with other conditions and several steps.",
        say: &["Jay, start watching.", "Jay, lock the PC when I leave the room.", "Jay, whenever I take my headset off, pause the music.", "Jay, when I stand up, turn on the desk lamp.", "Jay, whenever I leave the room with my headset off, turn off the desk lamp."],
        know: "He must be watching. One webcam at your desk is enough and nothing has to be taught. He is sure that you left after two to seven seconds. A bad angle, poor light or something in the way can fool him, so use these triggers for low-risk tasks only.",
    },
    Explanation {
        id: "smart_home",
        title: "Smart home",
        what: "Find a Shelly on Wi-Fi or enter its address. Connect WLED directly, or use a local Home Assistant hub for sensors, lights, switches, fans, blinds, thermostats and scenes. Read devices, select what to control, give each a spoken name and save.",
        say: &["Jay, open smart home.", "Jay, list my smart home devices.", "Jay, turn on the desk lamp.", "Jay, turn off all the lights.", "Jay, mach das Licht an."],
        know: "Connections are local. Enter passwords and access tokens in the setup window. Select only devices safe for voice control. Include a relay in all lights only if it controls a lamp. A Shelly 1 Mini Gen3 switches power on or off.",
    },
    Explanation {
        id: "everyday_context",
        title: "Everyday context",
        what: "At bedtime he closes Party Lyrics and usually pauses media. He can leave sleep sounds playing. For a call he pauses playback without closing the lyrics. When you need less noise he can lower a dedicated OpenXLR Music output.",
        say: &["Jay, it's time to go to bed.", "Jay, my phone is ringing.", "Jay, I'm back.", "Jay, let's keep the noise down.", "Jay, ich gehe jetzt schlafen.", "How much sleep would I get if I got up at seven?"],
        know: "He can ask before acting on an unusual turn of phrase. Coming back can resume only the same item he paused for a short break, while nothing else is playing. Bedtime leaves alarms and PC power alone.",
    },
    Explanation {
        id: "youtube_player",
        title: "YouTube in your browser",
        what: "He treats open YouTube videos as your watch list and chooses one using recent conversation and previous requests. He can also choose a recommendation or look for a topic you name.",
        say: &["Jay, play me some YouTube.", "Jay, I want to watch YouTube.", "Jay, play a video about space on YouTube.", "Jay, play the second YouTube tab.", "Jay, turn on captions on YouTube.", "Jay, go back ten seconds on YouTube.", "Jay, set YouTube speed to 1.5x.", "Jay, set YouTube quality to 1080p.", "Jay, stop YouTube after this video."],
        know: "He uses browser accessibility on Windows and KDE, leaves private windows out and never reads your browser history. The browser may need you to answer a prompt first.",
    },
    Explanation {
        id: "quieter_replies",
        title: "Quieter replies",
        what: "With brief confirmations on, a successful window change can get a short reply or just a line in the chat. He leaves room for a video, a call or a game.",
        say: &["Jay, open the mixer.", "Jay, open my system stats.", "Jay, open the Feature Lab."],
        know: "Errors and questions still get an answer. Always Speak keeps a spoken confirmation for these actions.",
    },
    Explanation {
        id: "print_desk",
        title: "Check a print on the Centauri 2",
        what: "J.A.I. shows the 256 mm print volume from above and in front. He checks a part at full size and with space for a 5 mm brim. A long part may fit diagonally.",
        say: &["Jay, open my 3D print desk.", "Jay, will 300 by 20 by 20 mm fit my printer?", "Jay, what about 80 percent?", "Jay, check my latest STL.", "Jay, my first layer is not sticking."],
        know: "He can also measure the open 3D model before export. An STL is read in millimetres. Confirm orientation, supports and clearances in ELEGOO Slicer.",
    },
    Explanation {
        id: "print_tray",
        title: "Make a printable parts tray",
        what: "Set outside width, depth and height on the print desk or say them together. The floor and walls are 2 mm thick. A tray 100 by 60 by 30 mm gives you 96 by 56 by 28 mm inside.",
        say: &["Jay, make a 100 by 60 by 30 mm parts tray.", "Jay, make a hundred by sixty by thirty millimetre parts tray."],
        know: "Find the new STL in Documents/JAI Models. Slice it for your own material and plate.",
    },
    Explanation {
        id: "print_stock",
        title: "How far your filament goes",
        what: "Keep one current spool per material. Give its remaining filament weight and the price per kilogram in euros. J.A.I. reads time and weight estimates from slicer comments.",
        say: &["Jay, show my filament stock.", "Jay, my PLA spool has 350 grams left at 20 euros per kilo.", "Jay, check my latest G-code.", "Jay, how much will 45 grams of PLA cost?", "Jay, I used 24 grams of PLA."],
        know: "Use the net weight. With the estimate open, try “It costs 20 euros per kilo” or “What about 30 grams?” within 75 seconds. This leaves saved stock and prices alone.",
    },
    Explanation {
        id: "esp32_design",
        title: "Design a circuit with the ESP32 workbench",
        what: "Scan for an ESP32 or choose a board. Each module adds its connections and code together. Select a wire to mark it done and check each supply with power disconnected.",
        say: &["Jay, open my ESP32 workbench.", "Jay, detect my ESP32.", "Jay, use an ESP32-S3.", "Jay, show the ESP32 wiring for a DHT22 and an OLED.", "Jay, add a button to it."],
        know: "An unidentified USB adapter needs your selection. Match the exact board and module labels before wiring. A preview with no board selected is a DevKitC example.",
    },
    Explanation {
        id: "esp32_build",
        title: "Build and flash an ESP32 sketch",
        what: "J.A.I. saves the program with Wiring.txt in Documents/JAI ESP32. He can also load the main .ino of an existing sketch. Arduino CLI runs locally and shows its result in the workbench.",
        say: &["Jay, write an ESP32 program for a button and an LED.", "Jay, move the LED to GPIO 27.", "Jay, compile my ESP32 sketch.", "Jay, prepare the upload to my ESP32."],
        know: "Review the source, board and USB port. Disconnect motor power. Only the Flash key replaces firmware. Review expires after five minutes.",
    },
    Explanation {
        id: "esp32_monitor",
        title: "Read a sensor over USB",
        what: "Select the board and port, then press Connect. The serial monitor shows the last eight lines at 115200 baud. Choose a measurement to see its recent values, minimum and maximum.",
        say: &["Jay, open the ESP32 serial monitor.", "Jay, show my ESP32 sensor readings.", "Jay, close the ESP32 serial monitor."],
        know: "Connecting can restart the board. Disconnect motor power first. The monitor sends no data and keeps readings only in the open window. Preparing an upload closes the monitor.",
    },
    Explanation {
        id: "item_loans",
        title: "Remember what you lent and borrowed",
        what: "Keep a list of physical items on loan in either direction. A name alone can close a loan when only one item matches.",
        say: &["Jay, show my lending list.", "Jay, I lent Max my charger.", "Jay, who has my charger?", "Jay, Max gave it back.", "Jay, what do I need to return?"],
        know: "If two items match, give the item and the person. The lending history keeps the dates.",
    },
    Explanation {
        id: "unit_prices",
        title: "Compare offers of different sizes",
        what: "J.A.I. converts compatible units, includes the number of packs and ranks up to six offers by cost per unit.",
        say: &["Jay, which is cheaper, 750 g for 2.49 or 1 kg for 3.10?", "Jay, compare prices 6 x 330 ml for 3 or 2 litres for 3.20."],
        know: "Give all prices in the same currency. Grams go with kilograms, millilitres with litres and centimetres with metres.",
    },
    Explanation {
        id: "finish_together",
        title: "Time several jobs to finish together",
        what: "Say when everything should be ready and how long each job takes. J.A.I. puts the longest first, shows the start times and points out any that have passed.",
        say: &["Jay, finish together at 19:00, rice 20 minutes and vegetables 10 minutes.", "Jay, set those start reminders."],
        know: "Start times are local. He uses the next occurrence of the finish time. Only a separate request within ten minutes sets reminders.",
    },
    Explanation {
        id: "context_orders",
        title: "Short follow-ups while something is on",
        what: "With party lyrics showing, the party can be over while the music keeps playing. Tell him if the words are early or late. After starting a focus sound, tell him if it is too loud.",
        say: &["Jay, the party is over.", "Jay, bring them back.", "Jay, the words are behind.", "Jay, rotate the styles.", "Jay, make it quieter.", "Jay, I can't keep up."],
        know: "He checks what is active. If he hears 'the rain can't stop' while playing rain sounds, he asks whether you want them off. An unrelated change clears a recent reference.",
    },
    Explanation {
        id: "current_game",
        title: "Check the game you are in",
        what: "J.A.I. reads the game name and session timer directly. Ask for today or this week to include other games too.",
        say: &["Jay, what game am I playing?", "Jay, how long has this game been running?"],
        know: "The timer starts when he detects the game. It can include pauses and time in menus.",
    },
    Explanation {
        id: "minecraft_crafting",
        title: "Check an installed crafting recipe",
        what: "J.A.I. checks your newest installed Minecraft Java client. He says the ingredients and shows the rows in chat. While Minecraft is running you can leave the game name out.",
        say: &["Jay, how do I craft a ladder in Minecraft?", "Jay, what do I need to craft a stone pickaxe in Minecraft?"],
        know: "Use the English item name. Servers and mods can change the recipe. A recipe he can't verify stays unknown.",
    },
    Explanation {
        id: "close_applications",
        title: "Closing all your programs at once",
        what: "J.A.I. closes every program with a window on your taskbar in one go, each as its close button would, so a program with unsaved work can still ask. The ones you name stay open: by name, by kind (the browser, your music, the editor, the terminal, the chat), by a window's title, or \"this one\" for the one you work in. He can also keep a few at random and tells you which. Background programs close only when you ask for them too.",
        say: &["Jay, close everything except Discord.", "Jay, close all my apps except Discord and Spotify.", "Jay, close all apps but a few random ones.", "Jay, there's way too much stuff open.", "Jay, close all programs including the background tasks."],
        know: "The system, your sound, lights, decks and mice, the graphics helpers, updaters and J.A.I. himself are never closed. Nothing is ended by force unless you say \"by force\". \"Close everything\" on its own still closes his own windows, and \"clear my screen\" clears his board while one is up.",
    },
    Explanation {
        id: "stop_activity",
        title: "Stop, the way you mean it",
        what: "\"Stop\" ends what J.A.I. just started, else whatever of his runs (his voice, the party lyrics, his rain and beeps, a ringing alarm or a Workshop job), else the music. \"Stop what you're doing\" leaves the music playing; \"stop everything\" stops every player too. \"Shut up\" cuts his voice and leaves your music on. If he was silent and put the music on himself, it ends that.",
        say: &["Jay, stop.", "Jay, that's enough.", "Alright Jay, it's time to stop.", "Jay, stop what you're doing.", "Jay, stop everything."],
        know: "\"Pause\" and \"stop the music\" are the players' alone, as before. He tells you what stopped and what plays on.",
    },
    Explanation {
        id: "party_lyrics_rock",
        title: "Thirteen rock shows",
        what: "Play one of these songs and choose changing styles. Master of Puppets shows the cover from your player. Smoke on the Water lights up a lake, Money for Nothing plays on a CRT, and lightning strikes the electric chair in Ride the Lightning. Watch the coils in High Voltage, the paper plane in Rock ’n’ Roll High School and the wheels in Crazy Train. Girls, Girls, Girls has a neon club stage. Electric Eye scans the words. Sharp Dressed Man follows the red Eliminator coupé. A spark traces the pentagram in Shout at the Devil. An astronaut floats above Earth in Space Oddity. Rainbow in the Dark colours the sky and the lyrics.",
        say: &["Jay, party lyrics in changing styles.", "Jay, party lyrics in the Music TV style.", "Jay, party lyrics in the Spectrum style."],
        know: "Choose the lettering by name to use it on any song. Changing styles brings the scenery back. If the player has no cover for Master of Puppets, strings hang over a field of crosses. The same scenes appear in exported videos.",
    },
    Explanation {
        id: "party_lyrics_twelve",
        title: "Twelve more songs with their own show",
        what: "Play one of these songs and choose changing styles. In Painkiller a rider of steel flies on a dragon with saw blades for wheels. Madhouse is a padded cell. Nightrider follows a motorcycle down a road at night, and three riders pass the fires in Hell Bent for Leather. The dog in Black Dog watches the words from the mist. Dr. Stein wakes his creature in the laboratory. A samurai stands before a red sun in Samouraï de l'univers. Every word of Tarot Woman is a card that turns over. In the solo of Stonehenge the stones come down on ropes, rather small. Emerald Sword tells the whole quest, from the castle past the dragon to the way home. Drink is a tavern on a rolling ship. In Dead Skin Mask a man lifts his chainsaw in front of the sunset.",
        say: &["Jay, party lyrics in changing styles.", "Jay, party lyrics in the Tarot style.", "Jay, party lyrics in the Quest style."],
        know: "In a long solo the title moves up and the figure comes closer. You can have the lettering on any song by its name: Sawblade, Padded Cell, Headlight, Leather, Hound, Stitches, Katana, Tarot, Megalith, Quest, Tavern and Chainsaw. The steel rider and the man with the saw are drawn by J.A.I. himself. They are not pictures from the album cover or the film.",
    },
    Explanation {
        id: "party_lyrics_deal",
        title: "A card for every word",
        what: "Play Ace of Spades by Motörhead with Party Lyrics in changing styles. The first card slides in from the left. New words join it from the right, with a gold edge around the word being sung. The title brings out the four aces. During the solo the hand clears away.",
        say: &["Jay, party lyrics in changing styles.", "Jay, party lyrics in the Deal style."],
        know: "On a tall screen the cards form two rows. Choose Deal by name to use the sliding cards for any song. Choose changing styles to bring each song's own show back.",
    },
    Explanation {
        id: "party_lyrics_rotation",
        title: "Changing party lyrics",
        what: "The mix changes on each new line. In long lines it can switch again at a phrase break after 1.7 seconds. Fast words stay together so you can read them. Highlighter still takes its turn. A song's signature effect stays with the whole line and returns for at least three lines out of four.",
        say: &["Jay, party lyrics in changing styles.", "Jay, party lyrics in the Highlighter style."],
        know: "Choose a style by name to keep it for every line. Say \"party lyrics in changing styles\" to bring the mix back.",
    },
    Explanation {
        id: "party_lyrics",
        title: "Party lyrics",
        what: "Say \"party lyrics\" to fill a monitor with the words of the song as they are sung. A song can have its own scene or use its genre’s look. Otherwise the glow takes its colours from the cover. The mix changes at line and phrase breaks. Fast passages favour styles that keep the words together. Choose a style by name to keep it. Try \"party lyrics in the Highlighter style\" to follow a marker across a printed page, or \"party lyrics in changing styles\" to go back to the mix. You can also choose all 87 styles or just the six glow styles. During breaks the song title appears. If no music is playing, the party lyrics protocol starts the playlist you chose in the protocol window.",
        say: &["Jay, party lyrics.", "Jay, party lyrics in the Torque style.", "Jay, next lyrics style.", "Jay, party lyrics in all styles.", "Jay, party lyrics in changing styles.", "Jay, party lyrics in neon colours.", "Jay, party lyrics colours from the cover.", "Jay, the lyrics are too late.", "Jay, party lyrics 200 ms earlier for every song.", "Jay, reset the lyrics timing.", "Jay, show the lyrics timing.", "Jay, move the party lyrics to my third monitor.", "Jay, stop the party lyrics.", "Jay, starte den Party-Songtext."],
        know: "The words come from the lyrics Sonora keeps on this PC, else from the Better Lyrics service (it is sent the song's title, artist and length), lrclib.net and NetEase's music.163.com (title and artist), must fit the song's title, artist and length within two seconds, and are kept on this PC. As a song plays he hears where its words begin, moves the lyrics to fit, mostly within the first lines, and keeps that for the next time. Where they are timed by the line alone, Whisper listens along as well, on this PC and never while a game runs, and finds when each word is sung. They follow the player's own clock, Sonora or Spotify and the like, not a browser. The colours are read from the cover the player hands out; without one a song takes one of four sets: ember, haze, clear or neon (a fifth, paper, is red and gold on white). While they show, S goes to the next style, C to the next colours, E switches the words' effects, the left and right arrows move them by 50 ms (with Shift for every song), Backspace puts them back, D shows their timing and Escape ends them. A song with no timed words shows its title. On Linux the light hears the speakers through PipeWire's pw-record (the pipewire-audio package).",
    },
    Explanation {
        id: "party_lyrics_effects",
        title: "Words that act out what they say",
        what: "While the party lyrics show, a word does what it says as it is sung: fire burns, cold freezes over, rain falls through its own letters, love beats like a heart, money lets coins fall, and broken cracks until its pieces drift apart. Names bring who they name: the Green Goblin on its glider, a fairy, a dragon, a king's crown, Spider-Man's web. The sun rises behind its word, the moon fills, the world turns. Batman stands in his searchlight, a billionaire on gold bars with banknotes sailing down, each of the seven sins has its own picture, and a word that names a colour glows in it. A grave rises behind \"grave\", and \"dead\" beats on a heart monitor until it flatlines. There are 73 such effects, for English and German words, and they work in nearly every style: under Tide's water and in Stardust the pictures stay away. A word that is held long stretches and echoes, and one that is said again leans the other way.",
        say: &["Jay, party lyrics with effects.", "Jay, party lyrics effects off.", "Jay, turn the lyrics effects on.", "Jay, Party-Songtext ohne Effekte."],
        know: "E switches them while the party lyrics show, and so does \"Party lyrics effects\" under LOOK in the settings. He goes by the word alone: he does not know what the line means by it.",
    },
    Explanation {
        id: "party_lyrics_verity",
        title: "A story for It's me, It's Verity",
        what: "Play It's me, It's Verity by Horror Skunx and open Party Lyrics in changing styles. The paper bird opens its beak for one voice and the radio dial lights up for the other. Paris unfolds over the river, a calf calls back and the house goes dark one window at a time. Watch those windows when the counting starts again.",
        say: &["Jay, party lyrics in changing styles."],
        know: "Pausing holds the picture. Skipping through the song turns to the matching page. The story also plays in the exported video.",
    },
    Explanation {
        id: "party_lyrics_focus",
        title: "Party Lyrics for the Focus playlist",
        what: "Play a song from Focus and open Party Lyrics in changing styles. A piano stretches across the foot of the stage in My Alcoholic Friends. A train crosses a bridge at sunset in Guns for Hire. The record spins through Another One Bites the Dust, and light catches the glasses on the bar in Have a Drink on Me.\nThe other new shows are N.I.B., Devil in Disguise, Rock 'N' Roll Damnation, If You Want Blood, Evil Walks, Hell Ain't a Bad Place to Be, Let There Be Rock and War Machine.",
        say: &["Jay, party lyrics in changing styles."],
        know: "J.A.I. recognises the title and artist anywhere you play the song. You can pick a single style by name and return to the show with changing styles.",
    },
    Explanation {
        id: "party_lyrics_shows",
        title: "Songs with a show of their own",
        what: "A signature effect such as the lightning in Thunderstruck carries at least three lines out of four. It opens the song, returns for the title refrains and closes the last line. Other scenes use their own verse and chorus lettering with an occasional change from the mix.\nIn Fairy the two skins you choose under LOOK step into a storybook, with light through stained glass, words in relief, a moonlit race and a dive beneath the water. In Back in Black the view sweeps from the copper coils around the luminous glass to the full assembly inside red and gold armour. A holographic breastplate and gauntlet rotate over the two projectors beside the reactor. Both settle below the words as the singing begins. A glint follows each sung word on the curved visor.\nIn Bohemian Rhapsody, a piano path winds over moonlit water. A storm pulls the keys and columns apart, the sky turns red and a crown forms in the stars. A point of light crosses the word being sung. You see the same journey in the exported video.\nThe light moves with the song clock and holds still when you pause. In Hells Bells the words leave room for the swinging bell. Highway to Hell looks down a road between banks of fire. In Ace of Spades a card slides in for each word. Juke Box Hero steps from a jukebox into stadium beams and What I've Done rolls the chorus as end credits.\nThe other scenes have their own lettering and scenery too. In Crab Rave, currents pass over a coral reef. The Chain looks out over a suspension bridge at dusk. The city lights in Dirty Deeds Done Dirt Cheap shimmer on the water.",
        say: &["Jay, party lyrics.", "Jay, party lyrics in the Block World style.", "Jay, party lyrics in the Forge style.", "Jay, party lyrics in changing styles."],
        know: "A show is found by the song's title and artist. A style you keep comes first (\"party lyrics in changing styles\" brings the show back), and colours you keep colour the show. Their styles also come with \"party lyrics in all styles\" and by name, in any song. No word of a song is kept in him: its chorus is found as what comes again in its own lyrics. Block World takes the game's pictures from a Minecraft installed with any launcher, or from a client .jar or an assets folder dropped into the folder minecraft beside him; a skin fetched once is kept there, and a skin of your own goes in as minecraft/skins/<name>.png.",
    },
    Explanation {
        id: "party_lyrics_genres",
        title: "Party lyrics by genre",
        what: "A song with no show of its own wears the look of its kind of music, each with its own place for the words, its own type, light and pace. Rock stands its words low under stage beams over a crowd, in condensed capitals on amber and steel with analog grain; metal sets sharp, heavy capitals high in crimson and ash under a dark vignette; hip-hop stands the whole line flush left in bold capitals like a magazine page and lights each word as it comes, without a shake; pop sweeps them in clean, wide type through a luminous gradient; electronic sets them beside a sun on a horizon grid, with cyan, violet and magenta hairlines and scan lines; indie, acoustic, folk and lo-fi set them in an editorial serif on warm earth tones and let them fade slowly; and a soundtrack plays in a widescreen letterbox in slate and black under tall lit arches, with theatrical fades. He tells the genre by the song's artist, from nearly four hundred he knows, else by its title (a remix, an acoustic take, a main title) or by how fast its words come, and keeps it for that artist.",
        say: &["Jay, party lyrics.", "Jay, party lyrics in changing styles."],
        know: "A song whose genre he cannot tell keeps the styles in turn, in its cover's colours. A style or colours you keep come first, as they do for a song with a show of its own, and \"party lyrics in changing styles\" brings the genre's look back.",
    },
    Explanation {
        id: "update_yourself",
        title: "Update yourself",
        what: "Say \"update yourself\" and he looks on GitHub for his newest version. If it is newer than the one running, he fetches it, puts it in place of his own program and restarts with it; if not, he tells you which version he is.",
        say: &["Jay, update yourself.", "Jay, aktualisiere dich."],
        know: "Your other PCs fetch a new version by themselves, every half hour; your own PC only when you say so. Only the program is replaced: settings, memory and models stay as they are.",
    },
    Explanation {
        id: "github_programs",
        title: "Programs from GitHub",
        what: "Say \"install that on my screen\" while a GitHub page is open, give him a project's link, or say only its name (\"install LocalSend\"). He finds the project and works out how it gets onto this PC: its ready file for this system, Flathub or the system's own package, else he builds it from its source. A window shows every step, how much of the download is there and how fast it comes, and what the tools print; its STOP key ends it and leaves nothing behind. Before he says it is installed he checks that the PC has all it needs, and he puts a program with windows into the applications menu.",
        say: &["Jay, install that on my screen.", "Jay, install LocalSend.", "Jay, install github.com/localsend/localsend.", "Jay, how far is the installation?", "Jay, stop the installation.", "Jay, what have you installed?", "Jay, installiere das auf meinem Bildschirm."],
        know: "What cannot be installed he says, with the reason: it is made for another system, it is a library and no program, or the PC lacks something it needs. Where a name could mean several projects, or a project is little known, he tells you whose it is and asks first. \"Uninstall LocalSend\" takes away what he installed, \"update LocalSend\" fetches its newest version. Only a package of the system asks for your password; a project from GitHub is its makers' own work, and he cannot vouch for it.",
    },
    Explanation {
        id: "plasma_colours",
        title: "A desktop in his colours",
        what: "On KDE Plasma the desktop's whole colour scheme follows his theme: panels, menus, window frames, buttons and the selection take his colours, and change with them when you give him another theme. He writes a colour scheme called JAI and puts it on through Plasma's own tool; the scheme and the accent you had are kept, and come back when you switch this off (in his settings under LOOK, or by voice).",
        say: &["Jay, make Plasma follow your theme.", "Jay, give Plasma its own colours back.", "Jay, färbe meinen Desktop in deinen Farben."],
        know: "KDE Plasma only: on Windows the accent colour is not his to set, and he says so. Programs that paint themselves (a web page, a game) keep their own colours. A scheme you choose by hand in System Settings stays until his theme changes.",
    },
    Explanation {
        id: "metronome",
        title: "A metronome that keeps time",
        what: "A metronome he ticks himself, exact to the sample: \"a metronome at 120\", or \"start the metronome\" for the tempo it had last. The one of each bar is higher, and \"in three four\" or \"in six eight\" sets the bar. \"Faster\" and \"slower\" move it by ten beats a minute (\"a bit faster\" by five); \"stop the metronome\" or plain \"stop\" ends it.",
        say: &["Jay, give me a metronome at 120.", "Jay, metronome at 90 in three four.", "Jay, make the metronome faster.", "Jay, stop the metronome.", "Jay, Metronom auf 100."],
        know: "30 to 240 beats a minute, one to twelve beats in a bar. It ticks on the speaker his voice uses, never into a call, and he keeps listening while it does.",
    },
    Explanation {
        id: "morse_code",
        title: "Morse code, both ways",
        what: "\"Say SOS in Morse\" and he beeps it in dots and dashes at fifteen words a minute, and shows it written. The other way round he reads Morse back: say the signs (\"what does dot dot dot, dash dash dash, dot dot dot mean?\", with a pause or a comma between the letters) or type them (\"decode ... --- ...\", a slash between words).",
        say: &["Jay, say SOS in Morse.", "Jay, what is hello world in Morse code?", "Jay, what does dot dot dot, dash dash dash, dot dot dot mean?", "Jay, sag Hallo im Morsecode."],
        know: "Letters, digits and the German umlauts, eighty letters at most. While it beeps he takes the beeps for his own sound, so they are no order to him. \"Stop\" ends a message.",
    },
    Explanation {
        id: "interval_timer",
        title: "Rounds for a workout",
        what: "An interval timer in beeps: \"eight rounds of 20 seconds on and 10 seconds off\", or \"start a Tabata\" for exactly that. After his line come three beeps in; then a high beep starts each round's work and a low one its rest, and three quick beeps and a long one end the last round. \"How many rounds are left?\" tells you where you stand.",
        say: &["Jay, eight rounds of 20 seconds on and 10 seconds off.", "Jay, start a Tabata.", "Jay, start an interval timer with 5 rounds of 1 minute work and 30 seconds rest.", "Jay, stop the interval timer."],
        know: "1 to 50 rounds, each part from 3 seconds to 30 minutes. \"Stop the intervals\" or plain \"stop\" ends them. The beeps sound on the speaker his voice uses.",
    },
    Explanation {
        id: "maths_drill",
        title: "Mental maths, drilled aloud",
        what: "A drill said aloud: \"quiz me on the 7 times table\" (any table up to 99, or all of them with \"the times tables\"), or \"ten mental maths questions\" for sums, differences, products and quotients. He asks, you say the number, he says whether it was right and asks the next. At the end come the score, the time and what to practise.",
        say: &["Jay, quiz me on the 7 times table.", "Jay, ten mental maths questions.", "Jay, drill me on my times tables.", "Jay, frag mich das 7er-Einmaleins ab."],
        know: "While it runs, a number is your answer; \"skip\" passes a question, \"again\" repeats it and \"stop\" ends the drill. Any other sentence is an order as always. Ten questions unless you name a number, fifty at most; two quiet minutes end it.",
    },
    Explanation {
        id: "song_quiz",
        title: "Guess the song",
        what: "He plays twelve seconds of one of your own songs, from a place where its title isn't sung, and you say what it is: a point for the song and one for the band. He takes songs whose words you have had on screen, so ones you know, or those of a playlist or a band you name. Ten songs unless you say how many, and the score at the end.",
        say: &["Jay, song quiz.", "Jay, song quiz with Iron Maiden.", "Jay, guess the song with my playlist Rock.", "Jay, start a song quiz with 5 songs."],
        know: "While it runs you need no name: \"again\" plays the song once more, \"a hint\" tells the band, \"skip\" passes and \"stop\" ends it. It needs Sonora. None of his windows shows the title meanwhile, but Sonora's own does.",
    },
    Explanation {
        id: "sleep_cycles",
        title: "Sleep in cycles",
        what: "Sleep runs in cycles of about ninety minutes, and waking between two of them is easier than waking inside one. Tell him when you have to get up, and he says when to turn the light out for six, five or four cycles; or tell him when you go to bed (\"now\" will do), and he says for when to set the alarm. A quarter of an hour to fall asleep is counted in.",
        say: &["Jay, when should I go to bed if I have to get up at 6:30?", "Jay, if I go to bed now, when should I get up?", "Jay, when should I get up if I go to bed at 11?"],
        know: "A bedtime with no am or pm is taken for the evening: \"at 11\" is 23:00. A cycle's length differs a little from person to person, so take the times as a guide. He sets no alarm by himself: say \"wake me at 6:45\" for that.",
    },
    Explanation {
        id: "accents",
        title: "Accents",
        what: "His English can wear another accent: American or Scottish, besides his own British one. Ask for it and he answers in it at once; \"drop the accent\" brings his own back. It is the same voice with the same colour and the same feelings, only the sounds of the words change: an American keeps the r after a vowel and softens the t in \"water\", a Scot rolls the r.",
        say: &["speak with an American accent", "speak with a Scottish accent", "drop the accent"],
        know: "The accent is kept until you change it, across restarts too. Only his English changes: German and other languages are said as before. The short replies he keeps ready are rendered anew in the accent the first time each is needed, so the very first one may come a moment later.",
    },
    Explanation {
        id: "other_languages",
        title: "Other languages",
        what: "A whole sentence in French, Spanish, Italian, Portuguese or Dutch is now said the way it is spoken there, in his own voice, with \"Sir\" still the English word. When you name the language in your request, single words of his answer and what he puts in quotation marks are said in it too, so \"gracias\" sounds Spanish and not like an English word. He still answers in English unless you ask for something else.",
        say: &["say good evening in French", "what is thank you in Spanish?", "translate that into Italian"],
        know: "Those five are in because they were measured: a speech recogniser understood every Spanish, Italian and Portuguese word he said, and nearly every French and Dutch one. Polish, Swedish and Turkish came out too unclear and are left out. A further language is one row in a table, not new code. A time or a sum inside such a sentence is still said in English.",
    },
    Explanation {
        id: "living_voice",
        title: "A voice that rises and falls",
        what: "His feeling is now in the melody itself. Until now a feeling only made him quicker or slower and louder or softer, and moved his whole voice up or down a little. Now the voice model is taken apart at the point where it decides how a sentence is said, and the feeling is set there: how high he speaks, how far his melody rises and falls (wide and playing when he is cheerful or excited, level and weighty for a warning, low and soft for bad news), how long he waits at a comma, and a share of a livelier or a calmer speaker's manner. In a longer sentence he also leans on the word that carries it (\"absolutely\", \"never\", \"only\", \"sofort\"): it takes a little longer, rises and comes out louder, as a person stresses it. The colour of his voice stays the same in every feeling, in English and in German.",
        say: &["Jay, I passed my exam!", "Jay, I lost my keys again.", "Jay, are you absolutely sure about that?"],
        know: "It is the same Kokoro voice on this PC: nothing new to download, and his first word comes no later, since the model is only cut into three parts when it loads. He leans on words from a fixed list of strong ones, so he cannot yet stress a word for what the sentence means. Short fixed replies stay level. With the old v0.19 voice model he speaks in one piece, as before.",
    },
    Explanation {
        id: "protocol_conditions",
        title: "Protocols that depend on more",
        what: "One start can do different things. Under ONLY IF in the Protocol window a protocol asks for more than its start: words you say right after it, music playing or not, a game running or not, a program open or closed, a time of day, weekdays or the weekend. So two claps play music, two claps and \"party time\" open your party, and two claps during a game do a third thing. Of the protocols one start sets off, the one that asks for most runs in place of the others.",
        say: &["open the protocol window", "when I clap twice and say party time, open Spotify", "when Discord starts and no music is playing, play my rock playlist", "when I snap my fingers and a game is running, mute Discord"],
        know: "After a clap he waits two seconds for your words; when none come, the protocol that asks for none runs. \"I say something\" takes any words. Nothing is asked when you name the protocol, say its phrase or press RUN NOW.",
    },
    Explanation {
        id: "protocol_toggles",
        title: "Toggles",
        what: "\"Play or pause the music\" is one order: it pauses what plays and plays what is paused, so a finger snap becomes a music switch. Any protocol can be a toggle: switch on \"the next time I do something else\" in the Protocol window and give it a second list of steps. It runs the first list, the next time the second, then the first again.",
        say: &["play or pause the music", "when I snap my fingers, play or pause the music", "when I snap my fingers, open Spotify, the next time close Spotify"],
        know: "Where one list starts music and the other stops it, he goes by what plays now, not by whose turn it is. Whose turn it is he forgets when he restarts.",
    },
    Explanation {
        id: "sign_in",
        title: "Signing in",
        what: "Name a connection and its own sign-in page opens in a window. Log in there as you always do; he sees to the rest: he fills in the settings, tests the connection, closes the window and tells you. From Google and Apple he has a password made for him alone, for your mail and your calendar. At WebUntis he keeps the login you typed, at itslearning its session, and at any other site the login it leaves behind, once you close the window. Everything is sealed on this PC.",
        say: &["Jay, log into Google.", "Jay, connect my calendar.", "Jay, sign in to WebUntis.", "Jay, log into example.com.", "Jay, fix my connections."],
        know: "\"Fix my connections\" shows them all with their state: the Sign in tab of the Integrations hub. He never reads your Google or Apple password. Google makes a password for him only with 2-Step Verification on; if it won't have his window, its page opens in your browser and he takes the app password you copy there. On Linux the window needs webkit2gtk-4.1, on Windows Edge or Chrome.",
    },
    Explanation { id: "quick_helpers", title: "Everyday helpers", what: "Seven small helpers with no model and no network. A coin, dice and random picks (\"choose between pizza and pasta\"). Date sums (\"what day is 100 days from now\", \"add six weeks to 2 February\"). A programmer's calculator: hex, binary and octal, and subnets (network, broadcast, host range, host count; a /31 holds two hosts, a /32 one). Text tools on the clipboard: Base64 encode and decode, SHA-256, a new UUID, tidy JSON, upper, lower and title case, sorted lines, a word count. The result goes back to the clipboard and he says only what he did, never the text. A strong password from the operating system's randomness, to the clipboard only: never said, shown or logged. A bill split to the cent with a tip, keeping your currency word. The golden hour and the moon's phase at your home. Days until a date, the weekday of a date and unit conversions stay with the calculator, sunrise and sunset with the sun order.", say: &["Jay, flip a coin.", "Roll a d20.", "Pick a number between 1 and 50.", "Choose between pizza and pasta.", "What day is 100 days from now?", "255 in hex.", "Subnet for 192.168.1.0/24.", "Base64 encode my clipboard.", "Make me a strong password with 24 characters.", "Split 84 euros between 3 with 10 percent tip.", "When is golden hour?", "Moon phase tonight."], know: "Golden hour and the moon need your home to be known (\"set my home to …\"); otherwise he says so. The clipboard tools use Klipper on KDE and the Windows clipboard." },
    Explanation { id: "recurring_reminders", title: "Recurring reminders", what: "A reminder that repeats on chosen days (every day, weekdays, weekends, or named weekdays). It stays on the list after it has gone off and moves on to the next day. The time is kept as a local clock time, so it does not drift when the clocks change. English and German.", say: &["Jay, every weekday at 7 remind me to take my vitamins.", "Remind me every Monday at 18:00 to put the bins out.", "What are my recurring reminders?", "Cancel the Monday reminder.", "Erinnere mich jeden Montag um 18 Uhr an die Mülltonne."], know: "\"Cancel the Monday reminder\" takes the reminder that repeats on exactly Monday; otherwise one that includes Monday. Cancel by words of its text works too (\"cancel the vitamins reminder\")." },
    Explanation { id: "habit_streaks", title: "Habit streaks", what: "Log what you did and he counts the days in a row. A streak runs up to today, or up to yesterday while today is still open. After three logs a habit has a usual time; if it is still missing then, he says one gentle line, once a day. He stays quiet in a game, in a call, in Away Mode and when notices are off.", say: &["Jay, log that I worked out.", "I drank water.", "Did I work out today?", "Show my streaks.", "How long is my reading streak?", "Ich habe trainiert."], know: "Known habits: workout, water, reading, meditation, stretching, vitamins, walk, running. Any other short phrase after \"log that I …\" becomes a habit of its own." },
    Explanation { id: "plan_my_day", title: "Plan my day", what: "Gathers today's calendar events, lessons, reminders and due flashcards, finds the free gaps until nine in the evening and proposes time blocks (flashcards, a homework or focus block, a short walk). The plan stands on the board and he says one sentence. No model is involved.", say: &["Jay, plan my day.", "Accept the plan.", "Plane meinen Tag."], know: "\"Accept the plan\" sets a reminder at the start of each block that is still ahead." },
    Explanation { id: "reading_list", title: "Reading list", what: "Keeps the title and address of the page you are on. The title comes from the browser window in front, the address from the last link you copied (else the last site he opened for you). Private windows are left out. Saving the same address twice keeps one entry.", say: &["Jay, save this page for later.", "What did I save?", "Open the first one.", "Remove that one.", "Clear my reading list."], know: "No browser tells him its address: press Ctrl+L, Ctrl+C first if he says he cannot read it. \"The first one\" is the oldest saved, the next to read." },
    Explanation { id: "developer_orders", title: "Developer orders by voice", what: "A standup of Sir's commits across his repositories, git on the project open in VS Code (pull, stash, switch branch, what changed since, push), docker or podman containers and who holds a port, and a watcher that says when a GitHub project ships a release or an RSS or Atom feed has something new.", say: &["Jay, my standup.", "Jay, what did I commit yesterday?", "Jay, stash my changes.", "Jay, switch to branch fix-login.", "Jay, what changed since yesterday?", "Jay, which containers are running?", "Jay, is port 5432 open?", "Jay, tell me when ripgrep ships a new release."], know: "A push and a container restart wait for his yes, and a push is never forced. A pull only fast-forwards. Nothing is fetched while he is offline, and the feeds are read once an hour." },
    Explanation { id: "quiet_hours", title: "Quiet hours", what: "Between the hours you set (22:00 to 07:00 by default, in Settings under Presence) night mode runs: his voice is lower, his answers shorter, and he holds what is not urgent. Say it by hand too.", say: &["Jay, quiet mode on.", "Jay, quiet mode off."], know: "It is night mode with hours of your own: the same words switch it for tonight, and the clock decides again in the morning." },
    Explanation { id: "iphone_app", title: "The iPhone app", what: "Pairing takes seconds: on the PC say \"pair my phone\", then tap SCAN CODE in the app and point it at any code in the pairing window. The PC does the hearing, thinking and speaking: the app sends your voice or text and plays his reply in his own voice. Orders act on the phone (call, FaceTime, text, alarm, timer, reminder, flashlight, brightness, open app, Maps, music, clipboard, find my phone), and what iOS keeps from apps (Wi-Fi, Bluetooth, Focus, low power, dark mode, airplane mode, mobile data, volume) runs through your Shortcuts named JAI Wi-Fi Off and so on. Its PC key is a remote for this PC: music, volume, lock, sleep, opening apps and your protocols. The PC waits up to six seconds for the phone's answer and tells you the truth.", say: &["Jay, turn on my phone's flashlight.", "Jay, find my phone.", "Jay, turn off Wi-Fi on my phone.", "Call Max on my phone.", "Set an alarm for 7 on my phone.", "How much battery does my phone have?", "Jay, pair my phone."], know: "The app's SETUP lists every Shortcut name and the action to put in it. A phone not heard from for three minutes counts as not connected. iOS asks you to confirm calls and texts, and lets nothing ring or start from the background. An app signed with a free Apple ID stops after seven days: SideStore re-signs it on the phone by itself (the README says how), and J.A.I. warns you a day before." },
    Explanation { id: "human_voice", title: "A more human voice", what: "His voice is rendered more gently: a clean top without the metallic edge, a softer compressor that keeps the life in his speech, whole sentences spoken at once so their melody runs through, smooth joins and pauses that follow the punctuation. He speaks with feeling too: before he answers in his own words he picks the feeling he says it with (calm, warm, cheerful, excited, amused, concerned, serious or sorry), and it sets his pace, pitch, strength and pauses: graver and slower for bad news, gentler for comfort, brighter and quicker for good news. You never hear the word itself. A sentence with clear words of its own, a warning or bad news, keeps its own colour. He talks like a person, not a chatbot: he is glad or sorry for you when you tell him about your day, with no praise for your question, no eager yes and no offer of further help.", say: &["Jay, how are you?", "Jay, tell me something good.", "Jay, I failed my exam."], know: "It is the same Kokoro voice, on this PC, and the feeling rides on the first word of his answer, so answers come no later. Short fixed replies (opening an app, the time) keep his plain voice. The film-clip colouring of his voice is lighter now, so it carries less of the clip's recording." },
    Explanation {
        id: "workshop",
        title: "His workshop",
        what: "Orders no tool of his carries out, and coding orders (\"code me a pomodoro timer in Rust\", \"fix the failing test in my project\"), go to his workshop: a coding model on this PC that works step by step with tools of its own. It reads and searches your files and the web freely, keeps a plan, and asks before each change (\"May I edit two files and run cargo test, Sir?\"). Answer \"yes\", \"yes to all\", or \"no\" with what to do instead. An order he has no tool for is offered first (\"Shall my workshop try it?\") and starts only on your yes. Its window shows every step, the change it wants to make, its report and the files it wrote; \"give me the file\" (or TO MY DESKTOP in its window) puts them on your desktop and opens the folder. A new app it codes goes in a folder of its own in JAI-Projects in your home folder.",
        say: &["Jay, open the workshop.", "Jay, code me a pomodoro timer app in Rust.", "Jay, fix the failing test in my project.", "Jay, plan only: a todo app in Rust.", "Jay, programmier mir ein Spiel."],
        know: "Everything runs on this PC. The model (13.5 GB; 10 GB on a device with 16 GB of memory) is fetched once, after you say yes. It uses the graphics card while no game runs and frees it the moment one starts: the job waits for the game to end, or goes on with the processor when you say \"keep working\". \"Undo that\" takes back every file the job changed; what cannot be undone (deleting, pushing, installing, root) is asked about every time. \"How far are you?\", \"pause the job\" and \"stop the job\" work while it runs.",
    },
    Explanation {
        id: "pc_settings",
        title: "Desktop settings by word",
        what: "The settings you change most are changed at once, without the language model. On KDE: the taskbar (where it stands, hiding itself, height, floating, width, see-through), the clock's seconds, night light, animations, opening files with one click, when the screen locks itself, and your terminal's font and see-through. On Windows: the taskbar, the clock's seconds, file extensions, hidden files and Windows Terminal's font. He reads each setting back to be sure, and \"undo that\" puts the old value back.",
        say: &["Jay, is my taskbar hiding itself?", "Jay, move my taskbar to the top.", "Jay, make my terminal font 14.", "Jay, turn on night light.", "Jay, Nachtlicht an."],
        know: "Anything else about the desktop goes to his workshop, which finds the setting's file and asks before it changes it. The terminal is the one your desktop starts (kitty or Konsole on KDE); Konsole's new font shows in new windows.",
    },
    Explanation {
        id: "screen_sense",
        title: "He sees your screen",
        what: "He reads the window you work in whenever what it shows changes, quietly in the background. Ask about it (\"what do you think of this hook?\", \"what does this error mean?\") and he answers at once from what he read, without looking first. The lines his answer is about are underlined on your screen for a few seconds, each with its number; when you ask him to read it, brackets close round the window.",
        say: &["Jay, what do you think of this hook?", "Jay, what does this error mean?", "Jay, stop watching my screen.", "Jay, was steht hier?"],
        know: "Everything stays on this PC: the text is read with OCR (Tesseract on Linux, Windows' own on Windows) and only the newest window's is kept, in memory. He never reads a password manager or a private browser window, nor while a game runs, the screen is locked, he speaks or you have been away for two minutes. \"Stop watching my screen\" switches it off; it is also in Settings, under Presence.",
    },
    Explanation {
        id: "catcher",
        title: "Promises and dates, caught",
        what: "When a WhatsApp message or an e-mail names a day and a time (\"dinner at mom's Saturday at 7\"), he offers to put it in your calendar, with the place and who wrote it. When you promise something (\"I'll send it tomorrow\") or someone asks you for something (\"can you send me the photos by Friday?\"), he offers a reminder for that day. A \"yes\" within a minute does it.",
        say: &["Jay, check my e-mails.", "Yes."],
        know: "He only offers: nothing goes into your calendar or your reminders without your yes. A bare \"at 7\" in a message is read as the evening, a promise without a time reminds you at nine that morning, and \"later\" means in two hours. E-mails are looked at when you check them.",
    },
    Explanation {
        id: "whatsapp_media",
        title: "WhatsApp pictures",
        what: "Photos and documents people send you on WhatsApp are kept on this PC as they arrive. \"Show me the picture mom sent\" opens the newest in a window, \"read me the document Max sent\" reads it out, \"what does the document Max sent say about the price?\" answers from it, and \"send mom the last screenshot\" sends your newest screenshot.",
        say: &["Jay, show me the picture mom sent.", "Jay, read me the document Max sent.", "Jay, send mom the last screenshot.", "Jay, zeig mir das Bild von Mama."],
        know: "This needs the linked WhatsApp (\"link my WhatsApp\"). Sending a screenshot asks first, like every message. The files are kept next to the WhatsApp link's session, on this PC only.",
    },
    Explanation {
        id: "find_in_my_files",
        title: "Find in my files",
        what: "He reads the documents in your Documents, Desktop and Downloads (PDF, Word, text and Markdown) into a private index and keeps it up to date in the background, one file at a time. Ask by what a document says, not by its name: he says where the best match is and shows the five best on a card, each with the words around what you asked.",
        say: &["Jay, where did I write about the tax return?", "Jay, find the files about my exam.", "Jay, how many documents have you read?", "Jay, wo habe ich etwas über die Steuererklärung geschrieben?"],
        know: "The index lives in his database on this PC and nothing of it leaves it. The first reading starts two minutes after he starts and can take a while; it pauses while a game is in front. A scanned page has no words until it is read: pages kept with \"scan this\" have theirs.",
    },
    Explanation {
        id: "ask_a_document",
        title: "Ask a document",
        what: "Select a PDF, Word or text file in the file manager (or have it open in front), or name it, and ask what it says: he reads it page by page, gives the parts that hold your question's words to his language model and answers from them, naming the page.",
        say: &["Jay, what does this PDF say about the deadline?", "Jay, what does my tax return PDF say about the refund?", "Jay, according to this contract, can I cancel early?", "Jay, was steht in diesem Dokument über die Kündigung?"],
        know: "Everything stays on this PC. He answers only from the parts he read; when they don't hold the answer he says so. A document named by voice must be one he has read into his index (\"where did I write about …\" uses the same index). Large files over 30 MB are passed over.",
    },
    Explanation {
        id: "journal",
        title: "A voice journal",
        what: "Say \"let's do my journal\" in the evening: he asks how your day was, what went well and what is on your mind for tomorrow, and keeps your answers under today's date, on this PC only. A card shows the questions and your answers as you go. Later he reads it back: one day (\"what did I do last Tuesday?\") or the last seven (\"how was my week?\").",
        say: &["Jay, let's do my journal.", "Jay, what did I do last Tuesday?", "Jay, how was my week?", "Jay, lass uns Tagebuch schreiben."],
        know: "While the questions run, what you say is your answer, not an order: \"skip\" passes a question, \"that's all\" ends it early, and after three quiet minutes he keeps what was said. A second round the same day adds to the first. \"What did I do today?\" stays the evening recap of your screen time.",
    },
    Explanation {
        id: "desktop_notes",
        title: "Notes on the desktop",
        what: "\"Put a note on my screen: call mom at 5\" puts the note on your desktop in light, a card of its own. It stays, across restarts, until you say it is done (\"done with the mom note\": a word or two of it is enough) or close its window.",
        say: &["Jay, put a note on my screen: call mom at 5.", "Jay, done with the mom note.", "Jay, take all notes off my screen.", "Jay, leg mir eine Notiz auf den Bildschirm: Zahnarzt anrufen."],
        know: "The notes are kept on this PC only. Your notebook (\"make a note …\") is something else: a list on one card that you open when you want it.",
    },
    Explanation {
        id: "whatsapp_link",
        title: "WhatsApp, linked",
        what: "Say \"log into WhatsApp\" (or open the WhatsApp settings and press LOG IN): a code appears, and you scan it with your phone under WhatsApp, Linked devices. From then on J.A.I. is a linked device of your account, as WhatsApp Web is one: he sees what comes in, knows how each contact is saved on your phone, and writes himself. \"Write mom that I'll be late\" shows the message and sends it on your yes; \"read mom's message\" reads it out word for word; \"what should I answer Tim?\" has him read it and give his own view and a reply you could send; \"reply that I'm on my way\" answers the last one; \"react to Tim's message with a thumbs up\" puts an emoji on it. He finds people by how they are saved (\"mom\" finds \"Mama\"); where the saved name has nothing of what you say, tell him once: \"Tim is saved as Mustermann Mobile\".",
        say: &["Jay, open the WhatsApp settings.", "Jay, log into WhatsApp.", "Jay, is WhatsApp linked?", "Jay, read my WhatsApp messages out.", "Jay, write mom that I'll be home late.", "Jay, what should I answer mom?", "Jay, send WhatsApp messages without asking."],
        know: "This is an unofficial way in: WhatsApp's terms allow only its own apps, and an account that uses another client can be suspended. \"Log out of WhatsApp\" ends the link and removes its key from this PC. Group chats are left out until you switch them on.",
    },
    Explanation {
        id: "whatsapp_rules",
        title: "When someone writes",
        what: "A message can set things off. \"Whenever mom messages me, tell me\" has him say that she wrote, \"… read it out\" what she wrote, and any other order works too (\"… pause the music\"); \"someone\" means anyone. More than one thing on a message is a protocol: in the protocol window, ADD, A MESSAGE gives it that start, and READ IT OUT is one of its steps. While he is not listening such a line goes to the board instead, unless you said always: \"always tell me when mom messages me, even when you're not listening\", or, once the rule is made, \"always tell me that, even when you're not listening\".",
        say: &["Jay, list my rules.", "Jay, whenever mom messages me, read it out.", "Jay, always tell me when mom texts me, even when you're not listening.", "Jay, open the protocol window."],
        know: "A rule about a person also hears what they write in your groups, and he says which group. The WhatsApp window lists these rules, each with its switch for always, and its PROTOCOLS key opens the protocol window. It needs the link to WhatsApp.",
    },
    Explanation {
        id: "pc_warnings",
        title: "A switch for every warning",
        what: "He speaks up on his own when memory, graphics memory, heat, the processor or a drive runs to its limit. Each of these warnings has its own switch now: \"stop warning me about memory\" ends that one alone and \"warn me about memory again\" brings it back; \"turn off your notifications\" ends everything he brings up by himself. The same switches stand in the settings under NOTICES, with the rain heads-up, the weather warnings and the knock alert beside them.",
        say: &["Jay, which warnings are on?", "Jay, stop warning me about memory.", "Jay, warn me about memory again.", "Jay, turn off your notifications."],
        know: "What you asked for yourself is still said: a timer, a reminder, a rule of yours.",
    },
    Explanation {
        id: "protocols_at_once",
        title: "Protocols at once",
        what: "Engage a protocol and every step starts at the same moment: apps open, the music plays and his windows come up together, your own words among its steps too when he knows them by heart. Only what the protocol says waits: a step \"wait 10 seconds\" (\"warte 2 Minuten\") holds back the steps after it, and those run even if you speak meanwhile. A question in a protocol, or words only his language model understands, follow the rest as if you had said them.",
        say: &["Jay, engage the gaming protocol.", "Jay, open the protocol window."],
        know: "Steps on the same thing keep their order (two steps for Spotify), and a step that may hang on all before it (a key press, a command) waits for them. An order that waits for your yes, like shutting the PC down, is still asked first.",
    },
    Explanation {
        id: "protocol_quiet",
        title: "A protocol without a word",
        what: "Under a protocol's steps in the protocol window stands a switch: \"I say 'Activating the … Protocol, Sir.' as it starts\". Switch it off and save, and the protocol starts without that line, whether you say it, press RUN NOW, or a time or a sound sets it off.",
        say: &["Jay, open the protocol window."],
        know: "A step that fails is still reported, and a question among its steps is still answered.",
    },
    Explanation {
        id: "voice_memos",
        title: "Voice memos",
        what: "Say \"record a memo\" and, after his \"Recording, Sir\", what you say is the memo, never an order: it ends when you pause for two and a half seconds (ten minutes at most). He keeps it as a sound file named by its date and time and writes its words beside it. \"Play my last memo\" or \"the memo from yesterday\" plays it, \"what did I say in my last memo?\" reads its words and \"how many memos do I have?\" counts them.",
        say: &["Jay, record a memo.", "Jay, play my last memo.", "Jay, how many memos do I have?", "Jay, what did I say in my last memo?", "Jay, nimm ein Memo auf."],
        know: "The memos stay on this PC, in the folder voice_memos beside his memory, and go nowhere else. \"Stop\" ends one that plays. Its words come a moment after it is kept, as Whisper hears them.",
    },
    Explanation {
        id: "focus_sounds",
        title: "Rain, sea and noise",
        what: "Rain, the sea, or white, pink or brown noise, made by him as it plays (no recording, no internet), fading in on his own speaker for an hour or as long as you say. It steps back while he speaks. \"The sounds quieter\" or \"louder\" sets them, and \"stop the sounds\" or plain \"stop\" fades them out.",
        say: &["Jay, play rain sounds.", "Jay, brown noise for an hour.", "Jay, play ocean waves.", "Jay, spiel Regengeräusche."],
        know: "They play on the speaker his voice uses, never into a call. \"Play Rain\" alone is still a song; ask for rain sounds.",
    },
    Explanation {
        id: "kept_volumes",
        title: "Volumes he keeps",
        what: "Tell him at which volume an app belongs (\"keep Discord at 30 percent\", \"always set Spotify to 20 %\", \"Discord immer auf 30 Prozent\") and he sets it now and again every time the app starts to play. \"Which volumes do you keep?\" lists them and \"forget Discord's volume\" lets one go.",
        say: &["Jay, keep Discord at 30 percent.", "Jay, which volumes do you keep?", "Jay, forget Discord's volume."],
        know: "He looks every few seconds, so an app may be heard at its own volume for a moment. Your voice chat's mix (Wave Link) and his own voice are never kept.",
    },
    Explanation {
        id: "earth_wind",
        title: "The wind on the Earth",
        what: "\"Show the wind\" draws the wind over the part of the Earth in view as streaks of light that drift with it and fade, longer and brighter the stronger it blows, on the globe and on the flat map. Move or zoom the map and the wind is read again for the new view once it rests.",
        say: &["Jay, show the wind.", "Jay, zeig mir den Wind.", "Jay, hide the wind."],
        know: "The wind is Open-Meteo's, read now at a grid of points across the view in one request and drawn between them, so it needs the internet; the readings of a view are kept for half an hour.",
    },
    Explanation {
        id: "earth_temps",
        title: "Temperatures across the map",
        what: "\"Show the temperatures\" sets the temperature now at points across the Earth in view, warm in the yellow and cold in the deep tone, never two figures touching. It shares its readings with the wind.",
        say: &["Jay, show the temperatures.", "Jay, zeig mir die Temperaturen."],
        know: "The figures are Open-Meteo's, read for the view once it rests. \"Show me the temperatures\" with the Earth closed is still your PC's, and \"what's the temperature?\" too.",
    },
    Explanation {
        id: "earth_clocks",
        title: "World clocks",
        what: "\"Show the world clocks\" puts the local time of sixteen big cities, from Honolulu to Auckland, beside small dials on the Earth, ticking, with the day where it is not yours.",
        say: &["Jay, show the world clocks.", "Jay, zeig die Weltuhren."],
        know: "Their time zones are Open-Meteo's, summer time included, read once a day; without the internet a city shows its name and no time rather than a guess.",
    },
    Explanation {
        id: "earth_forecast",
        title: "The forecast there",
        what: "With the Earth up, ask for a place's weather ahead (\"what's the weather there tomorrow?\", \"what's the weather like this weekend in Rome?\") and he says the days asked, the high, the low, the sky and the chance of rain, while a card beside the place shows its next three days.",
        say: &["Jay, what's the weather there tomorrow?", "Jay, what's the weather like this weekend in Rome?", "Jay, wie wird das Wetter morgen in Tokio?"],
        know: "\"There\" is the place on the map. The forecast is Open-Meteo's, up to two weeks ahead. \"What's the weather tomorrow?\" names no place and stays the weather at your home; with the Earth closed a place's day ahead is answered as before, without the card.",
    },
    Explanation {
        id: "photo_where",
        title: "Where a photo was taken",
        what: "With a photo up, ask where it was taken and the Earth flies to the spot its camera wrote into it (the EXIF position), pinned with the photo's name and the day it was taken.",
        say: &["Jay, where was this photo taken?", "Jay, wo wurde dieses Foto aufgenommen?"],
        know: "Phones write the position into a photo when their location is on; pictures from the web and most screenshots hold none, and then he says so.",
    },
    Explanation {
        id: "for_a_while",
        title: "Any change for a while",
        what: "Add how long to an order (\"make the HUD red for an hour\", \"set Discord to 20 percent for half an hour\", \"show the radar for ten minutes\") and it is done now and put back by itself when the time is up: only what that order changed. \"What is scheduled?\" lists when, \"cancel that\" keeps the change, and \"undo that\" puts it back at once.",
        say: &["Jay, make the HUD red for an hour.", "Jay, set Discord to 20 percent for half an hour.", "Jay, show the radar for ten minutes."],
        know: "It works for the orders he can take back: the look, the mixer and the volume, his views, the brightness. What you changed in the meantime stays as you left it. Orders with a time of their own keep it (\"mute for ten minutes\", the sleep timer, \"keep the PC awake for two hours\"). A restart drops the putting back, and he says so once.",
    },
    Explanation {
        id: "duplicates",
        title: "Find duplicate files",
        what: "Ask for the duplicates in a folder (\"find duplicate files in my Downloads\", \"find duplicate photos in my Pictures\") and he compares the files by their content, not their names, and lists the groups in a window, the most space wasted first. Switch on the copies that are to go and one key moves them to the Recycle Bin; nothing is chosen for you, and the last copy of each always stays.",
        say: &["Jay, find duplicate files in my Downloads.", "Jay, find duplicate photos in my Pictures.", "Jay, finde doppelte Dateien in Downloads."],
        know: "Files count as the same when every byte is (SHA-256); empty files are left out. Nothing is deleted for good: what goes can be put back from the Recycle Bin (on KDE, the Trash). Without a folder he looks in Downloads, or in Pictures for photos.",
    },
    Explanation {
        id: "keep_awake",
        title: "Keep the PC awake",
        what: "Say how long the PC is to stay awake (\"for two hours\", \"until 6 pm\") or \"keep it awake\" with no end, and it does not go to sleep until then: a download or a render runs on. \"Keep the screen on\" holds the screen on as well. \"Let the PC sleep again\" ends it early, and \"what is scheduled?\" tells until when.",
        say: &["Jay, keep the PC awake for two hours.", "Jay, don't let the PC sleep until 6 pm.", "Jay, keep the screen on for an hour.", "Jay, lass den PC zwei Stunden wach."],
        know: "He asks Windows (on KDE, its power management) not to sleep while it lasts, and lets go by himself at the end; the screen may still go dark unless you said \"screen\". It lasts while he runs: quit him and the PC may sleep again.",
    },
    Explanation {
        id: "app_limits",
        title: "Time limits for apps",
        what: "Give a program or a site a daily limit (\"warn me after two hours of Fortnite\", \"limit YouTube to an hour a day\") and he counts the time it is in front of you; once today's passes the limit he tells you, once a day, in a game too. \"What limits do I have?\" lists them with today's time, and \"remove the Fortnite limit\" takes one away.",
        say: &["Jay, warn me after two hours of Fortnite.", "Jay, limit YouTube to an hour a day.", "Jay, what limits do I have?", "Jay, remove the Fortnite limit.", "Jay, sag mir nach zwei Stunden Fortnite Bescheid."],
        know: "He counts by the program's name and the window's title, so a site counts in any browser while its tab is in front. Only time at the PC counts (or in a game or a full-screen video). He warns; he never closes anything.",
    },
    Explanation {
        id: "when_back",
        title: "Remind me when I'm back",
        what: "Ask to be reminded of something when you are back (\"remind me to call Max when I'm back\") and he keeps it until you have been away, then says it once as soon as you are at the PC again. Away is five minutes without touching the PC, the screen locked, or Away Mode.",
        say: &["Jay, remind me to call Max when I'm back.", "Jay, erinnere mich, wenn ich zurück bin, Max anzurufen."],
        know: "It is kept across a restart. \"What are my reminders?\" lists it with the others, and \"cancel the reminder to call Max\" takes it back.",
    },
    Explanation {
        id: "break_reminders",
        title: "Break reminders",
        what: "Say \"remind me to take breaks\" and after about 50 minutes at the PC without a break he suggests standing up for a moment, and again after the next 50. Never in a game, a call, or a full-screen video or presentation; \"stop the break reminders\" ends them.",
        say: &["Jay, remind me to take breaks.", "Jay, stop the break reminders.", "Jay, erinnere mich an Pausen."],
        know: "A break is five minutes away from the PC: the count starts again. On or off is kept across a restart, and \"how long have I been at the screen?\" tells the time since your last break.",
    },
    Explanation {
        id: "earth_distance",
        title: "How far is it?",
        what: "Ask how far a place is and the Earth opens on the great circle between it and your home: a line in his yellow with both ends named and its length halfway, and he says it with the way it lies. Name two places (\"how far is London from Paris?\": \"London is about 345 kilometres north-west of Paris, Sir, as the crow flies\") and it is the distance between them; with a place on the map, \"how far is that?\" measures to it.",
        say: &["Jay, how far is Paris?", "Jay, how far is it from Berlin to Tokyo?", "Jay, how far is that?", "Jay, wie weit ist Rom entfernt?"],
        know: "It is the distance as the crow flies, over the curve of the Earth. \"How far is it to Freiburg?\" stays a question for the road: the distance and the driving time from where you are. Your home and your school are the ones in the settings (\"set my home to …\").",
    },
    Explanation {
        id: "earth_measure",
        title: "The right-click menu",
        what: "Right-click any spot on the Earth for its menu: FLY HERE, HOW FAR FROM HOME (a line from your home to it, with its length halfway, as \"how far is …?\" draws it), LOCAL TIME, WEATHER and SAVE THIS PLACE. Dragging with the right button still tilts and turns the map.",
        say: &["Jay, open the Earth."],
        know: "It measures from the home in your settings, as the crow flies. Esc or a click anywhere else closes the menu; showing another place takes a line down.",
    },
    Explanation {
        id: "earth_path",
        title: "Measure a path",
        what: "Hold Shift and right-click spots on the Earth one after another: a path runs through them along the great circles, with its whole length beside the last point. Esc clears it, as does CLEAR THE PATH in the right-click menu.",
        say: &["Jay, open the Earth."],
        know: "The length is as the crow flies, over the curve of the Earth, point to point. The path stays while you move, turn and zoom the map.",
    },
    Explanation {
        id: "earth_search",
        title: "Search on the Earth",
        what: "At the top of the Earth's window is a field, FIND A PLACE: type a town, a country or a landmark, press Enter, and the Earth flies there and marks it. A place you saved is found by its name too.",
        say: &["Jay, open the Earth."],
        know: "It looks places up as \"show me …\" does, so beyond the demo's places it needs the internet; when nothing is found, a line under the field says so. The field shows once the window is wide enough.",
    },
    Explanation {
        id: "earth_needle",
        title: "The north needle",
        what: "Once the map is turned, a needle stands beside the Earth's keys and points north, its north half in his yellow. Click it and the map turns north up again, as N does.",
        say: &["Jay, open the Earth."],
        know: "The right mouse button turns the map; the needle is there only while it is turned.",
    },
    Explanation {
        id: "earth_journey",
        title: "Fly from A to B",
        what: "\"Fly me from Berlin to Tokyo\": the Earth draws the great circle between them, flies over the start and then along the route with a plane in the middle of the view, while he says how far it is and about how long a plane takes. \"How long is the flight to New York?\" tells the time in the air without the flight.",
        say: &["Jay, fly me from Berlin to Tokyo.", "Jay, how long is the flight to New York?", "Jay, flieg von Berlin nach Rom."],
        know: "The flight time is a rule of thumb for an airliner (about 830 kilometres an hour, plus the climb and the landing), not a timetable. Dragging the map stops the flight.",
    },
    Explanation {
        id: "earth_places",
        title: "Your saved places",
        what: "With a place on the Earth, say \"remember this place as the cabin\" (or right-click it and SAVE THIS PLACE): he keeps it under that name and pins it on the map. Name it afterwards like any town (\"show me the cabin\", \"how far is the cabin?\", \"fly me from the cabin to Rome\"); \"show my places\" shows them all and \"forget the cabin\" takes one away.",
        say: &["Jay, show my places.", "Jay, remember this place as the cabin.", "Jay, forget the place cabin.", "Jay, merk dir diesen Ort als Hütte."],
        know: "They are kept in his memory database on this PC, never in a file you share. Your home and school stay the ones in the settings.",
    },
    Explanation {
        id: "earth_time",
        title: "The time anywhere",
        what: "Ask what time it is somewhere and the Earth flies there while he reads the place's clock by its own time zone, with the day when it is not yours and how far ahead or behind you it is (\"It's 3:12 on Friday in Tokyo, Sir: 8 hours ahead of you\"). With a place on the map, \"what time is it there?\" tells its time and \"what's the weather there?\" its weather.",
        say: &["Jay, what time is it in Tokyo?", "Jay, wie spät ist es in New York?"],
        know: "The time zone and the weather are Open-Meteo's, as the place's card on the Earth reads them, so they need the internet; without it he says so rather than guess. \"What time is it?\" alone is still your own clock, and \"what's the weather?\" your home's.",
    },
    Explanation {
        id: "sun_when",
        title: "When the sun sets",
        what: "Ask when the sun rises or sets and he works it out for your home on the spot, with how long until then; once today's has passed he tells today's and tomorrow's (\"The sun sets at 15:56, Sir: in 2 hours and 10 minutes\").",
        say: &["Jay, when does the sun set?", "Jay, wann geht morgen die Sonne auf?"],
        know: "It is worked out offline from the home in your settings, as the desk clock does, never guessed. Without a home set he says so.",
    },
    Explanation {
        id: "earth_home",
        title: "Your home and school on the map",
        what: "\"Show me my house\" (or \"my home\", \"mein Zuhause\") flies the Earth to the home in your settings and stands the houses up around it in 3D; \"show me my school\" does the same for your school. Whenever the map is close enough, a small house marks your home, and \"how far is …?\" measures from it.",
        say: &["Jay, show me my house.", "Jay, show me my school.", "Jay, zeig mir mein Zuhause."],
        know: "They are the ones in the settings: \"set my home to …\" and \"set my school to …\" put them there (\"set my home here\" takes the phone's position). Without them he says so, rather than looking for a place called \"My House\".",
    },
    Explanation {
        id: "earth_keys",
        title: "The Earth by keyboard",
        what: "With the Earth's window in front, the arrow keys move the map, plus and minus (or Page Up and Page Down) zoom, T tilts it into 3D and back, N turns north up again and Home flies back out to the whole globe. The mouse wheel zooms in on the spot under the pointer, as a map does.",
        say: &["Jay, open the Earth."],
        know: "The keys rest while you type in a field. Dragging still moves the map, and the right mouse button still tilts and turns it.",
    },
    Explanation {
        id: "thinking_in_depth",
        title: "He thinks in depth",
        what: "While he works on an answer, his core of rings turns side on, the way ROSE's does: all its rings turn together about one hinge, so they stand as ellipses on a single axis. The orbits come forward in white and the clock ring falls back, both out past his circle; a white gimbal swings on the hinge across the band with a bead running it, the hinge shows as a white line and the axis lights up as a streak through the middle. What is nearer looks larger and whiter, what is behind smaller and deeper.",
        say: &["Jay, why is the sky blue?"],
        know: "It is the simple core's way of thinking (the complex core is a sphere in space already), and the corner orb shows it too. When the answer is ready he turns back to face you: the rings slide together, the streak shrinks to nothing and his name comes back. Asleep he stands side on too, but still.",
    },
    Explanation {
        id: "thinking_ways",
        title: "Four ways of thinking",
        what: "Each time he starts to think, his core of rings takes one of four ways, picked at random. Side on, as before: the rings turn about an upright hinge and one sweep of light runs his voice ring. Bowed: they tip over a level hinge, stacked top to bottom, with two sweeps running the other way round. Turning: the hinge itself goes round him, like a gyroscope's. Slanted: they lean on a diagonal hinge, three sweeps run, and the white gimbal turns right over.",
        say: &["Jay, why is the sky blue?"],
        know: "It is the simple core's (the complex sphere thinks as it always did), and the corner orb shows it too. He keeps one way for the whole of an answer, and if his rings already stand (asleep) he keeps the way he had, so nothing jumps.",
    },
    Explanation {
        id: "voice_waves",
        title: "You can see him speak",
        what: "While he speaks, his core opens into one bright line with six more around it. Each follows a different pitch in his voice. The full view weaves fine strands between them. The lines settle in a pause and the core returns after his last word.",
        say: &["Jay, what time is it?"],
        know: "The lines take their colours from the selected theme. Both cores and the corner orb follow the sound leaving his speaker.",
    },
    Explanation {
        id: "his_brain",
        title: "Show me your brain",
        what: "His source files stand in a human brain, each in the lobe that does the same work in yours. The frontal lobe thinks, decides and speaks; the temporal lobe hears, understands and remembers; the occipital lobe sees and shows; the parietal lobe knows where things are; the cerebellum keeps time and practises; the limbic system looks after people, trust and mood; the brain stem keeps him running. Every light is a file, as large as the file is long, with a grain round it for every hundred lines, and fine threads join the files that use each other most. The parts at work right now light up their lobe, and its tag names them, so you can watch him think.",
        say: &["Jay, show me your brain.", "Jay, what does your brain look like?", "Jay, zeig mir dein Gehirn.", "Jay, close your brain."],
        know: "It is his real code, read when he was built and sorted by the names of its files. Drag to turn it all the way round, use the wheel to zoom, and point at a light to read which file it is. The BRAIN key at the top left of the core view opens it too.",
    },
    Explanation {
        id: "room_to_see",
        title: "Room for what he shows",
        what: "His windows open in front of maximised apps, leaving them where they are. Only the brain view needs to uncover the desktop. Ordinary windows in the way glide to a free spot nearby or on another monitor. If there is no room, he minimises them. When you close what he showed, they go back unless you moved them yourself.",
        say: &["Jay, show me your brain.", "Jay, close your brain.", "Jay, overlap the windows."],
        know: "A game or a film that fills its screen is left alone, and nothing is put on that monitor. Other programs' windows move only for something you have just asked for: a timer's card that comes up by itself moves none of them. \"Overlap the windows\", or the switch Windows may overlap in his settings, turns it off.",
    },
    Explanation {
        id: "icon_colours",
        title: "An icon in his colours",
        what: "His icon takes the colours of his theme, in the taskbar, in the start menu, in the tray and on his windows. Give him another theme and it changes with him within a few seconds, also for a theme you made yourself.",
        say: &["Jay, switch to the arc reactor theme.", "Jay, switch to the stark gold theme."],
        know: "On KDE the start menu's button changes too when it shows his icon. The program's own file keeps his yellow, and so does the app on a phone: those pictures are built in.",
    },
    Explanation {
        id: "who_is_meant",
        title: "How he knows who you mean",
        what: "When he is to answer whatever is meant for him, he no longer looks for one sign but weighs many. What the words are: an order he knows, a question about the world or your day, against a friend's name, a story, \"he said\", \"we\", something only a person can do. What was said before: an answer to his own question or his own subject, against the subject you were on with somebody else. How things stand: how long ago he spoke, and whether another voice is talking. And how you say it: people speak to a machine louder and more evenly than to a friend, and he learns your way of doing it from the sentences that held his name. So you can go on talking to him without his name, and he stays out of the talk you have with a friend.",
        say: &["Jay, answer when you're spoken to.", "Jay, switch to free hand mode.", "Jay, only answer when I say your name."],
        know: "It decides wherever his name is not needed: in free hand mode, in a conversation with him, and with his window in front. On 153 invented sentences, English and German, 80 of them meant for somebody else, he was right nine times out of ten. With his name he always listens, and in wake word mode only his name counts. jai.log says for each sentence what tipped the scales ([ADDRESSEE]).",
    },
    Explanation {
        id: "brain",
        title: "A brain on the processor",
        what: "His language model runs on the processor alone: Qwen3.5 2B in 4 bits, one file of 1.3 GB, on llama.cpp's server, which he starts hidden and stops with himself. It takes about 2.3 GB of memory and no video memory, so a game or a wallpaper has the whole graphics card, and a PC without one runs him just the same. Most orders never reach the model at all: his own rules read them in milliseconds.",
        say: &["Jay, how are you today?", "Jay, reboot your language model."],
        know: "The model is fetched from Hugging Face at the first start and checked by its SHA-256. \"primary_model\" in jai_config.json names another GGUF file: \"owner/repo/file.gguf\" on Hugging Face, or a file in models\\llm. While the processor is busy with something else (a game, a build) he thinks more slowly.",
    },
    Explanation {
        id: "by_example",
        title: "He understands by example",
        what: "An order no rule of his reads is carried out by example. He looks up the orders he knows that are nearest to your sentence (several hundred, in English, German and as they are misheard, each with the call that carries it out) and the tools whose own words your sentence shares. The model is shown those few and writes the one call for your sentence, or says that it is none; then he answers. So a new way of saying something works for every tool he has, without a rule for it.",
        say: &["Jay, activate shuffle.", "Jay, could you put the core away?", "Jay, das Lied nervt, nächstes."],
        know: "A plain question still only reads, and what cannot be taken back with a word is still asked first: the same checks as for every order. If he takes a sentence for the wrong order, say \"that's not what I meant\".",
    },
    Explanation {
        id: "learnt_orders",
        title: "He learns your wording",
        what: "An order the model worked out and carried out is kept with its call. The next time you say it, he needs no model for it and does it at once; said a little differently, it is the nearest example the model sees. That is how he gets better at understanding you: nothing is trained, and nothing leaves the PC.",
        say: &["Jay, what have you learnt?", "Jay, that's not what I meant.", "Jay, forget what you learnt."],
        know: "Only everyday orders are replayed without the model: music, volume, programs, windows, his own views and whatever only reads. A message, a file or a command is worked out anew each time, behind its own checks. \"That's not what I meant\" takes back what he learnt or replayed in the last three minutes, and he never makes that call for that sentence again.",
    },
    Explanation {
        id: "alarms",
        title: "Alarms",
        what: "\"Set an alarm for 7 pm\", \"set an alarm in 20 minutes\" or \"wake me in an hour\": at that time his alarm tone plays again and again until you stop it. An alarm for something (\"set an alarm for 7 pm to call mum\") says what it is for once you stop it; a wake-up in the morning greets you and reads the morning briefing, with your music fading in if you named a playlist. \"Stop\", \"I'm up\" or \"turn it off\" ends the ringing, \"snooze\" brings it back in nine minutes.",
        say: &["Jay, set an alarm in 20 minutes.", "Jay, set an alarm for 7 pm to call mum.", "Jay, wake me at 6:30.", "Jay, what alarms do I have?", "Jay, cancel the 7 pm alarm.", "Jay, stell einen Wecker in einer Stunde."],
        know: "Left alone, an alarm rings for two and a half minutes. A wake-up checks your WebUntis timetable 90 minutes before and moves later when the first lessons are cancelled; an alarm in the evening or for something is kept as it is. \"Cancel my alarms\" takes all of them away, \"cancel the 7 pm alarm\" only that one.",
    },
    Explanation {
        id: "listening_modes",
        title: "How he listens",
        what: "You say how he is to listen. \"Only answer when I say your name\": a sentence is his only with his name in it, anywhere in it. \"Answer when you're spoken to\" (as he starts): his name, and also what is plainly meant for him without it, in a conversation with him or an order while his window is in front. \"Switch to free hand mode\": no name needed at all. The MODE key in the strip at the top shows which it is and switches between free hand and his wake word.",
        say: &["Jay, only answer when I say your name.", "Jay, please listen if you are talked to.", "Jay, switch to free hand mode.", "Jay, switch to wake word mode.", "Jay, antworte nur, wenn ich deinen Namen sage."],
        know: "With his name required, the answer to a question of his (\"yes\", \"the second one\") still needs no name. \"Undo that\" brings back the way he listened before. \"Wake word needed\" in the VIEW menu does the same as the key.",
    },
    Explanation {
        id: "bless_you",
        title: "Bless you",
        what: "When you sneeze, he says \"Bless you, Sir.\" He knows a sneeze by its sound (his sound model tells it from a cough or a word) and by what the speech recognition makes of it (\"achoo\", \"hatschi\"), and says it once for a fit of sneezes.",
        say: &["Achoo!", "Hatschi!"],
        know: "Not while he is busy with a turn, not while he is told not to listen, and once in twenty seconds at most. Switch it off under the acoustic radar in the integrations panel (\"Bless you\" when you sneeze).",
    },
    Explanation {
        id: "version",
        title: "Which version he is",
        what: "Ask which version he is on: he says his version number and the build it was made from. A friend's PC says the same of itself, and your account dashboard shows each of their PCs' versions beside their name, so you see at a glance who runs the newest.",
        say: &["Jay, which version are you on?", "Jay, what's your version?", "Jay, welche Version hast du?"],
        know: "A friend's PC logged in at yours runs the version yours runs: it fetches a new one by itself. One account may be logged in on several PCs (a desktop and a laptop); an order for that person's PC reaches each of them once.",
    },
    Explanation {
        id: "orb_and_start",
        title: "The corner orb and starting muted",
        what: "The corner orb is his core coming out to a corner while your windows cover it. Tell him to show it only while he speaks (not for his name heard or a short order like play or stop), to turn it off, or to bring it back. And tell him to start with the microphone off from now on.",
        say: &["Jay, only show the corner orb when you're talking.", "Jay, turn off the corner orb.", "Jay, show the corner orb for everything again.", "Jay, always start muted.", "Jay, starte immer stumm."],
        know: "All three are switches in the settings too (Corner orb, Corner orb only while he speaks, Start muted). Started muted, he hears nothing until your mute key or a click on the meter turns the microphone on; \"never start muted\" undoes it.",
    },
    Explanation {
        id: "flight_follow",
        title: "Following a flight",
        what: "\"Track a flight from Frankfurt to New York\" or \"follow LH 400\": he finds the plane in the live feed and follows it on the Earth. It no longer jumps every few seconds: between two fixes he flies it on along its heading at its speed, the camera with it, its trail behind it in your colour and the way to its airport dashed ahead. Drag the map to look round; the plane flies on.",
        say: &["Jay, track a flight from Frankfurt to New York.", "Jay, follow LH 400.", "Jay, stop tracking."],
        know: "The feed comes from receivers on the ground, so far out over an ocean a plane is beyond their reach. When he can't find one he says why (no aircraft in reach, none on that route, the feed not answering); when a followed plane is silent for a minute he says he has lost it and why, and he tells you when it has landed.",
    },
    Explanation {
        id: "core_versions",
        title: "His core's versions",
        what: "In the core view (\"show me your core\") he shows himself four ways. His mind is a globe cut open, shell in shell: the veils of his voice at its heart, the circuits of his language, the plates of his tools (one for every file that acts for him, lit while it works) and the fine grain of his memory; the ring outside is the day, with a light at the time. His brain is his files in the lobes that do their work (\"show me your brain\"). His files alone, the simpler version, are a galaxy: each arm is one part of his work, a file stands nearer the middle the more of him uses it, and a grain of light is a hundred lines. His rings are the simple core, large, with the hands of its clock and its rings named. The parts working right now are named and glow.",
        say: &["Jay, show me the simpler version of your core.", "Jay, show your core as dots.", "Jay, show me your mind.", "Jay, show me your brain.", "Jay, show your core as rings.", "Jay, zeig mir die einfache Version deines Kerns."],
        know: "The MIND, BRAIN, FILES and RINGS keys at the top left switch too. Drag to turn it any way, all the way round; the wheel zooms. Point at a file to read its name, its lines and how many links it has. A double click turns it back to where it started.",
    },
    Explanation {
        id: "live_cameras",
        title: "Live cameras",
        what: "\"Show me a live camera from London\", \"cameras in Toronto\" or \"show me a random live camera\": public traffic and weather cameras worldwide, drawn as the films draw a feed. Each has its number as a tab, its name, a lamp that beats while its frames come, where it stands to the second, how old its frame is and whose network it is. A random camera comes from a network picked at random, so it is somewhere else each time.",
        say: &["Jay, show me a random live camera.", "Jay, show me a live camera from London.", "Jay, show me a camera wall of Toronto.", "Jay, zeig mir eine zufällige Kamera."],
        know: "The cameras are the public ones of road and weather networks: London, California, Hong Kong, New Zealand and the Alps, eight US road networks, and since today Georgia, Nevada, Ontario, Alberta, Nova Scotia, New Brunswick, Newfoundland and Yukon. The German Autobahn's own cameras no longer publish their pictures, so in Germany the Alpine cameras are the nearest. The frames are stills, renewed every few seconds to minutes; a lamp that goes dark means the network has sent nothing new for a while.",
    },
    Explanation {
        id: "pc_switches",
        title: "The PC's switches",
        what: "He switches what Windows' quick settings switch: the Wi-Fi, Bluetooth and airplane mode, the power plan (high performance, balanced, power saving) and whether Windows' apps and taskbar are dark or light. On Linux the same orders go to rfkill, the power profiles and Plasma's colours.",
        say: &["Jay, turn off the Wi-Fi.", "Jay, turn Bluetooth on.", "Jay, switch to high performance mode.", "Jay, switch Windows to dark mode.", "Jay, schalte das WLAN aus."],
        know: "Turning the Wi-Fi off also cuts his own internet (the weather, the news, the phone page) until you turn it on again. Many PCs have only the Balanced plan; he says so when the one you ask for is missing. \"Dark mode\" alone is still his own look; say \"Windows\" to mean Windows.",
    },
    Explanation {
        id: "apps_by_kind",
        title: "Apps by what they are",
        what: "Say what you want rather than its name: \"open the trash bin\" opens the recycle bin, \"open my mail\" the mail app you have (Outlook, Thunderbird …), \"open my notes\" Obsidian or OneNote, whichever is installed. \"Close my current browser tab\" closes the tab of your browser even while another window is in front.",
        say: &["Jay, open the trash bin.", "Jay, open my mail.", "Jay, close my current browser tab.", "Jay, öffne den Papierkorb."],
        know: "Kinds he knows: mail, photo and video editors, notes, spreadsheets, presentations, PDFs, video players, games, passwords, screenshots, screen recording, 3D and VPN. When nothing of that kind is installed he says so and names the closest app he found, without starting it. On Linux the trash opens in Dolphin or Nautilus.",
    },
    Explanation {
        id: "system_by_voice",
        title: "The system by voice",
        what: "On J.A.I.OS he is the system's root: he installs and removes programs, updates the whole system, takes the last update back, goes back to a snapshot, finishes Secure Boot and runs single commands as root. Installing from the repositories and updating run at once; removing, going back, Secure Boot's keys, a command as root and a package from the AUR are asked aloud first.",
        say: &["Jay, are there system updates?", "Jay, install Firefox.", "Jay, update yourself.", "Jay, undo the last update.", "Jay, run systemctl restart bluetooth as root.", "Jay, installiere Firefox."],
        know: "Only on J.A.I.OS, and never during a game. Each update takes a snapshot first. After going back, restart; if the system no longer starts, pick a snapshot in the boot menu.",
    },
    Explanation {
        id: "jaios_desktop",
        title: "His own desktop",
        what: "On J.A.I.OS he is the desktop: a taskbar on every monitor with the [J] key, a key for each open program, the tray, his lamp and the clock; the icons of your Desktop folder around his core; every program's notifications as cards in his look. The [J] key or the Meta key opens his menu: type to find a program, and whatever is no program goes to him as an order when you press Enter.",
        say: &["Turn the volume down.", "Press Meta, type \"fire\", press Enter: Firefox opens.", "Right-click a program in the menu to pin it to the favourites."],
        know: "Shut down, restart and log out ask for a second press. If his desktop fails three times in a minute, KDE's own opens as safe mode; \"systemctl --user start jai-shell.service\" brings his back.",
    },
    Explanation {
        id: "jaios_room",
        title: "Room for J.A.I.OS",
        what: "J.A.I.OS goes beside Windows on the same disk, into free space after C:. He reads the PC, says how much C: can give, suggests 100 GB and asks; your yes and Windows' own permission question shrink C: with Windows' storage API, which works with BitLocker on. He never leaves C: under 30 GB free, and afterwards offers to switch Fast Startup off, as a dual boot needs.",
        say: &["Jay, is my PC ready for J.A.I.OS?", "Jay, make room for J.A.I.OS.", "Jay, make 150 GB of room for J.A.I.OS.", "Jay, switch off Fast Startup.", "Jay, mach Platz für J.A.I.OS."],
        know: "Only on Windows, on a UEFI PC with a GPT disk. J.A.I.OS needs at least 40 GB. Keep your BitLocker recovery key at hand.",
    },
    Explanation {
        id: "jaios_stick",
        title: "A J.A.I.OS stick",
        what: "He fetches the newest J.A.I.OS install image from GitHub, checks its SHA-256, names the USB stick he would write (model, size, drive letter) and waits for your yes, as the stick is erased. Then he writes the image and reads it back. Start the PC from the stick: the installer opens by itself, in his look, in English or German, and lists every change before it touches a disk.",
        say: &["Jay, make a J.A.I.OS stick.", "Jay, put J.A.I.OS on the SanDisk.", "Jay, make a J.A.I.OS stick on drive E.", "Jay, erstell einen J.A.I.OS-Stick."],
        know: "Only USB sticks up to 300 GB that hold nothing of the system are written. Rufus and Ventoy work with the same image. To start the stick, put the firmware in Setup Mode (the installer then enrolls his keys) or switch Secure Boot off for the install.",
    },
    Explanation {
        id: "rewrite",
        title: "Rewrite what you selected",
        what: "Select text in any program and tell him how: \"fix the grammar of this\", \"make this more formal\", \"shorten this\", \"put this in English\". His own brain rewrites it offline and pastes it over the selection; your clipboard is yours again a moment later.",
        say: &["Jay, fix the grammar of this.", "Jay, make this more formal.", "Jay, shorten this.", "Jay, put this in English.", "Jay, korrigiere das hier."],
        know: "\"Undo that\" brings your own text back. A selection of more than about 6,000 characters is too long for one go.",
    },
    Explanation {
        id: "where_was_i",
        title: "Where was I?",
        what: "Every five minutes he notes what you have open: programs, folders, the music, and the last thing you asked him. \"Where was I?\" tells you, and opens it all again, after a restart too.",
        say: &["Jay, where was I?", "Jay, pick up where I left off.", "Jay, wo war ich?"],
        know: "Just after he starts he goes by what you had open before; later by the last five minutes.",
    },
    Explanation {
        id: "wake_pc",
        title: "Wake your other PCs",
        what: "Each of your other PCs tells your main PC its network card whenever J.A.I. runs there. \"Wake up Max's PC\" sends that card a Wake-on-LAN call, and he tells you once the PC is up and calls in.",
        say: &["Jay, wake up Max's PC.", "Jay, turn on Max's computer.", "Jay, weck Max PC auf."],
        know: "Only on the same network, and only for a PC whose network card and firmware let Wake-on-LAN through; J.A.I. must have run on it once.",
    },
    Explanation {
        id: "countdowns",
        title: "Countdowns",
        what: "\"Count down to my exam on 12 March\" keeps a countdown and shows a card of all of them on the board. \"How many days until my exam?\" counts it, and the morning briefing names those that are near.",
        say: &["Jay, count down to my exam on 12 March.", "Jay, how many days until my exam?", "Jay, show my countdowns.", "Jay, cancel the exam countdown."],
        know: "A day that has passed drops off the card by itself.",
    },
    Explanation {
        id: "free_space",
        title: "Free up space",
        what: "\"Free up some space\" tells you what the temp files nobody touched for a week and the Recycle Bin hold, and empties them when you say yes. \"Empty the recycle bin\" or \"clear my temp files\" asks about just that.",
        say: &["Jay, free up some space.", "Jay, empty the recycle bin.", "Jay, clear my temp files.", "Jay, leere den Papierkorb."],
        know: "Nothing goes without your yes, and what is in use stays. On Linux only the Trash is emptied: the system clears its own temp files.",
    },
    Explanation {
        id: "colour_picker",
        title: "What colour is this?",
        what: "\"What colour is this?\" reads the colour under the mouse, names it (gold, navy, teal …) and puts its hex code on your clipboard to paste.",
        say: &["Jay, what colour is this?", "Jay, pick this colour.", "Jay, welche Farbe ist das?"],
        know: "On KDE Plasma, Wayland lets no program read the screen: KWin's own picker comes up and takes the colour you click.",
    },
    Explanation {
        id: "is_it_down",
        title: "Is it down?",
        what: "\"Is YouTube down?\" asks the site from your PC and tells you whether it answers and how fast. When it doesn't, he checks your own connection too, so you know whether it is them or you.",
        say: &["Jay, is YouTube down?", "Jay, is Discord down for everyone or just me?", "Jay, ist Twitch gerade down?"],
        know: "He knows the big sites by name, and any address you say (\"is example.com down?\"). It is checked from your PC, not from around the world.",
    },
    Explanation {
        id: "last_download",
        title: "Your last download",
        what: "\"Open what I just downloaded\" opens the newest file in your Downloads folder; \"show my last download\" shows it selected in Explorer (Dolphin on Linux).",
        say: &["Jay, open what I just downloaded.", "Jay, show my last download.", "Jay, öffne meinen letzten Download."],
        know: "A download still running (.crdownload, .part) is never taken for the last one.",
    },
    Explanation {
        id: "recent_files",
        title: "Recent files",
        what: "Windows keeps a list of the files you opened, and so does KDE. \"What did I work on this morning?\" shows them on the board; \"open the document I had open yesterday\" opens the newest one of that time.",
        say: &["Jay, what did I work on this morning?", "Jay, open the document I had open yesterday.", "Jay, show my recent files.", "Jay, woran habe ich gestern gearbeitet?"],
        know: "Today, this morning, this afternoon, this evening, yesterday or this week; without a time, the last seven days.",
    },
    Explanation {
        id: "file_orders",
        title: "Files by voice",
        what: "Select a file in Explorer (Dolphin on Linux) and say what to do: \"rename this to Exam notes\" keeps its extension, \"zip these files\" packs them into a .zip beside them, \"unzip this\" unpacks into a folder of its own, \"print it twice\" prints two copies.",
        say: &["Jay, rename this to Exam notes.", "Jay, zip these files.", "Jay, unzip this.", "Jay, print this.", "Jay, print it twice."],
        know: "\"Undo that\" gives a renamed file its old name back. Printing goes to the default printer (CUPS on Linux).",
    },
    Explanation {
        id: "picture_copies",
        title: "Pictures smaller or converted",
        what: "Select pictures and say \"make this picture smaller\" for a copy at half the size (at most 1920 pixels across), or \"convert this to JPG\" (or PNG, WebP) for a copy in that format. The original stays as it is.",
        say: &["Jay, make this picture smaller.", "Jay, convert this to JPG.", "Jay, save these pictures as WebP."],
        know: "A picture with see-through parts stays a PNG when it is made smaller. WebP copies are lossless.",
    },
    Explanation {
        id: "qr_code",
        title: "A QR code for anything",
        what: "\"Make a QR code for this\" turns the selected link or text into a QR code in a picture block on the board, for your phone to scan. With nothing selected it takes what you copied.",
        say: &["Jay, make a QR code for this.", "Jay, QR code for my clipboard.", "Jay, make a QR code for example.com."],
        know: "Black on white with its quiet border, as every phone camera reads it; up to a long link or a short paragraph.",
    },
    Explanation {
        id: "path_and_folder",
        title: "Copy a path, make a folder",
        what: "\"Copy the path of this\" puts the full path of what is selected in Explorer on your clipboard (the folder's, with nothing selected). \"Make a new folder called Exams\" makes it in the folder open in front.",
        say: &["Jay, copy the path of this.", "Jay, make a new folder called Exams.", "Jay, erstelle einen neuen Ordner namens Ferien."],
        know: "\"Undo that\" removes the new folder again while it is still empty. On Linux select something in the folder first: Dolphin tells its folder only through a selection.",
    },
    Explanation {
        id: "plot_lab",
        title: "A plot you edit like GeoGebra",
        what: "A function plot in the simulation lab is a plane you work on: its zeros, turning points and crossings are marked, and you zoom, set the axes, add or remove functions and points, by voice or in the INPUT field under it. Drag moves the plane, the wheel zooms where the pointer is, a double-click fits it again.",
        say: &["Jay, plot x squared minus 4.", "Jay, zoom in.", "Jay, set x from -5 to 5.", "Jay, put a point at (2, 3).", "Jay, add g(x) = sin(x).", "Jay, remove g."],
        know: "It runs offline in the lab's own window; what you type in INPUT is a function when it has an x in it (\"f(x) = x^3\") and a point when it is a pair (\"(1, 2)\"). FIT puts the view back on what is drawn.",
    },
    Explanation {
        id: "flight_tracking",
        title: "Flights tracked on the Earth",
        what: "\"Track a flight from Frankfurt to New York\": he looks along the great circle between the two for planes in the air (the open ADS-B feed of adsb.lol), checks each one's route, and flies the Earth to the one that flies it. Every few seconds its place is read anew and the Earth follows it.",
        say: &["Jay, track a flight from Frankfurt to New York.", "Jay, follow LH400.", "Jay, stop tracking."],
        know: "It needs the internet; a route with no plane in the air right now says so. Opening another place on the Earth stops the following.",
    },
    Explanation {
        id: "continue_speech",
        title: "Go on where he was stopped",
        what: "Cut him off mid-sentence (\"stop\", or speaking over him), and within two minutes \"continue\", \"go on\" or \"weiter\" has him go on from where he was stopped, not start again.",
        say: &["Jay, continue.", "Jay, go on.", "Jay, mach weiter."],
        know: "After two minutes, or once he has said something else, \"continue\" is an ordinary order again (the music, a paused task).",
    },
    Explanation {
        id: "address",
        title: "How he addresses you",
        what: "The first time he starts on a PC he asks how you would like to be addressed, or whether Sir is all right. Answer with yes, a name, or \"no title\", and every line he says or shows uses it from then on.",
        say: &["Sir is fine.", "Call me Max.", "No title, please.", "Jay, from now on call me Boss."],
        know: "It is the row \"How he addresses you\" in the settings (LOOK); left empty, he leaves the title out. An install that ran before keeps Sir.",
    },
    Explanation {
        id: "translate",
        title: "Translate anything",
        what: "\"Translate good morning into Japanese\": his brain translates it at once, the translation is shown and said, and it is on the clipboard to paste. Any of thirty-odd languages into any other, by their English or German names; with text selected, \"translate this into French\" takes the selection.",
        say: &["Jay, translate good morning into Japanese.", "Jay, what is thank you in Italian?", "Jay, übersetze guten Abend ins Englische.", "Jay, translate this into French."],
        know: "It runs on his own brain, offline; a long text takes a little longer than a sentence.",
    },
    Explanation {
        id: "own_sounds",
        title: "Your own claps and snaps",
        what: "\"Learn my claps\" or \"learn my snaps\": for the next minute he listens wide open and keeps a print of each of yours, five of them: the colour of the sound, how far it stands above the room and how long it rings. From then on his ears open for sounds as soft as your softest, and a sound is yours only when it is close to one of your prints: your quiet snap and your clap in an echoing room come through, a loud snap of yours is no clap, and typing, voices, music, a knock or a cracked finger set nothing off.",
        say: &["Jay, learn my claps.", "Jay, learn my snaps.", "Jay, learn how I crack my fingers.", "Jay, that wasn't a snap.", "Jay, lern mein Schnipsen."],
        know: "He needs three of yours at least; five are better. Teach him again any time: he keeps your last forty of each, so he keeps up with you. A finger crack is duller than a snap; if one still sets something off, \"that wasn't a snap\" keeps its print as a crack, and \"learn how I crack my fingers\" teaches him five at once. The sound model (models/sound) keeps typing and voices out.",
    },
    Explanation {
        id: "see_through",
        title: "See-through background",
        what: "\"Make your background transparent\": his black lets your wallpaper through, Wallpaper Engine's too, while his light, his windows and his cards stay as they are. On Windows the black turns fully clear; on Linux (KDE Plasma) it fades as far as the Opacity setting says. \"Make your background solid again\" brings the black back.",
        say: &["Jay, make your background transparent.", "Jay, make your background solid again.", "Jay, mach deinen Hintergrund durchsichtig.", "Jay, set the opacity to 60 percent."],
        know: "It is the Opacity row in the settings: anything under 100 makes his black see-through. On Windows it is there or gone, never half (his windows cannot be drawn half clear there), and his core is drawn sharp, without its glow, so no dark seam rims it. The display finish's grain stays off while he is see-through. Wallpaper Engine unloads its wallpaper when less than a fifth of the graphics card is free; while he is see-through and has been quiet for two minutes, his models leave the card for it, and the first answer after that takes longer while they load again.",
    },
    Explanation {
        id: "news",
        title: "News by country",
        what: "\"Give me an overview of the most important news from Germany\": he opens a card with the headlines of that country's newsroom, word for word, and reads the first three. Asked in English, Germany's come from DW, the UK's from the BBC, the US's from NPR and every other country's from the Guardian's page for it. Asked in German, Germany's come from the tagesschau's front page and Austria's from ORF. Without a country you get your own.",
        say: &["Jay, give me an overview of the most important news from Germany.", "Jay, what's happening in France?", "Jay, die wichtigsten Nachrichten aus Deutschland.", "Jay, what's the news?"],
        know: "His brain never rewords a headline, so what he reads is what the newsroom wrote; the card names the newsroom and when it was read. Nothing older than three days is told. On the tagesschau's front page Germany's own news comes first, the world after it. Your own country is the one of the country code in your WhatsApp settings (+49, Germany, unless you changed it). A country he has no newsroom for goes to his web search, as before.",
    },
    Explanation {
        id: "sounds",
        title: "Sounds start things",
        what: "Besides your words he listens for sounds: two or three claps, a finger snap, knocking, the doorbell, a phone, an alarm, a dog barking, glass breaking and whistling. A small sound model on this PC (CED-mini, offline) names what the microphone caught, so typing, music and applause are no claps. Your voice print tells your voice from someone else's. Each of them starts a rule or a protocol: say \"when …, …\", or add A SOUND in the Protocol window. TELL ME as the order makes him tell you what happened. The Protocol window's I HEAR line shows the last sounds he heard.",
        say: &["Jay, when I clap twice, open Spotify.", "Jay, when someone knocks, tell me.", "Jay, if the doorbell rings, pause the music.", "Jay, wenn es klopft, sag mir Bescheid.", "Jay, when someone else talks, tell me."],
        know: "He listens for sounds only while something waits for one: a rule, a protocol, the Protocol window, or his own reactions in the settings. A single clap, applause or more than six knocks count as nothing. Someone else talking is told at most once a minute. Without the sound model (models\\sound) only claps and knocking are heard, by their shape alone.",
    },
    Explanation {
        id: "other_pcs",
        title: "J.A.I. on other PCs",
        what: "A friend opens your phone page's address in a browser and takes \"J.A.I. for your Windows PC\" (or you give them that file): one file that installs him, or updates him where he is installed. It reads the graphics card (4 GB of memory at the least; under 8 GB he gets the smaller brain, Qwen3.5 2B), logs in at your PC with their account, fetches the program and its engines from your PC, then his voice, ears and brain, and puts him in the Start menu. Their J.A.I. calls yours every few seconds: you see it in the accounts list (online, its version, CPU, memory, graphics card), and what you order for it, it does. Theirs never sends anything to yours.",
        say: &["Jay, open the earth on Max's PC.", "Jay, turn the volume down on Max's computer.", "Jay, mach die Musik leiser auf Max PC.", "Jay, send to Max's PC: show your core.", "Jay, what did you do for Max this week?"],
        know: "Their J.A.I. always runs the version yours runs: when yours is newer, theirs fetches it at once and restarts (yours never updates itself), and a new commit on GitHub is announced to them. Your voice print reaches their J.A.I. and theirs reaches yours, held in memory only: each is stored on its owner's PC alone. Until their J.A.I. is logged in it answers nobody. An order waits ten minutes for a PC that is offline. A Linux PC installs him too (see J.A.I. on Linux).",
    },
    Explanation {
        id: "linux",
        title: "J.A.I. on Linux",
        what: "J.A.I. builds and runs on Linux as well as on Windows, made for KDE Plasma (Arch): listening, Whisper, his brain, his voice, the HUD and its windows, the tray icon, background mode and the corner orb, music and media keys (MPRIS), the volume of every app and the microphone (PipeWire), window orders, tiling and moving windows between monitors (KWin), reading the screen (KWin's screenshots and tesseract), instant replay, the webcam, typing, power and lock (logind), the questions about the PC, screen time and the break coach. Other desktops get what works without KDE (wmctrl and xdotool on X11, hyprctl on Hyprland). On Linux the installer is the program itself: started on its own or with --install, it logs in at your PC, takes your voice lock's model and his voice profile from there, fetches Ollama for Linux and his models, puts him into ~/.local/share/jai and the applications menu, and starts him.",
        say: &["Jay, what's using port 8080?", "Jay, what starts with Linux?", "Jay, do I need to restart?", "Jay, turn the volume down."],
        know: "On Arch install espeak-ng (his voice), zstd (the installer unpacks Ollama with it), libpulse (the volume), tesseract with tesseract-data-eng and tesseract-data-deu (reading the screen), pacman-contrib (updates), yt-dlp and ffmpeg (the media grabber). At his first start he writes his menu entry, which lets him see and move other windows, press keys and take screenshots under KDE: start him once more after that. Only on Windows: WhatsApp Desktop (Linux opens WhatsApp Web) and the microphone's level meter. Your PC runs Windows, so a Linux J.A.I. never takes its new versions from there: it hears of them from GitHub, where the Linux build is made.",
    },
    Explanation {
        id: "accounts",
        title: "Accounts",
        what: "You are the only one who may do everything: by your voice, on your phone, on this PC. Everyone else needs an account. On the phone page anyone can ask for one with a name and a password (3 to 20 characters): a key appears on your screen, and only with that key from you is the account made. A new account may ask questions and nothing more. In the accounts list you see every account with its password and choose what it may do in two places apart, on its own PC and on yours: talk only, what you switch on (tool by tool, down to single options: the Earth, but not its satellites), or everything. Everything on its own PC is all you can do, on that PC alone; on yours it never opens your own windows. You close topics to them (where they are, maths, your own words), pause them for an hour or a day, or remove them; you also see their phones and PCs and what J.A.I. did for them.",
        say: &["Jay, open the accounts list.", "Jay, öffne die Kontenliste.", "Jay, what did you do for Max today?"],
        know: "Logging in and asking for accounts are limited per address (a wrong password five times locks that name for ten minutes; one request a minute, three keys waiting at most), so the page cannot be flooded. Passwords are kept sealed in the vault, never in plain text on disk. Asked from an account, J.A.I. answers in a conversation of its own and never with anything of yours.",
    },
    Explanation {
        id: "admin",
        title: "The admin window",
        what: "\"Open the admin window\" shows every window J.A.I. can open, in groups, yours first, and opens each with a click. Yours are yours alone on every PC: the accounts list and the report, and the settings, the Feature Lab with the Tool Forge and Discord unless that PC's account may do everything there. Your main PC asks once for your admin account (a name and a password) and answers nobody until it is made. On another PC, J.A.I. does what that PC's account may: a new account only talks to him, and a window it may not open asks for your admin sign-in in a pop-up instead, without logging the PC out. Signed in, that window is yours until it closes. The admin window there is admin mode: everything on that PC is yours, your accounts list and your orders to other PCs too, until it closes.",
        say: &["Jay, open the admin window.", "Jay, activate admin mode.", "Jay, öffne das Admin-Fenster.", "Jay, admin mode off."],
        know: "Your admin account logs in nowhere: it only signs you in at another PC, and it is never paused, removed or shown from there. When the last window your sign-in opened closes, the sign-in ends at once, on that PC and at your main PC, which also lets one go that its PC has not asked about for two minutes. In the accounts list, \"On Max's PC\" switches each window on for that PC; an order you send to that PC from your main PC opens its window there all the same.",
    },
    Explanation {
        id: "unknown_voice",
        title: "\"Who am I speaking with?\"",
        what: "When a voice he has never heard calls him, he asks who it is. Its answer (\"I'm Erika\", \"ich bin Erika\", or just the name) starts learning that voice: after a few sentences he knows it, and from then on that voice may ask him questions. What else it may do you set in the accounts list, under its name.",
        say: &["(a new voice) Jay, what time is it?", "(after his question) I'm Erika.", "Jay, open the accounts list."],
        know: "He asks at most every two minutes, and only the voice he asked may answer. A name that already belongs to an account or a known voice is refused: you have to introduce that person. Your own voice is never asked.",
    },
    Explanation {
        id: "earth_landmarks",
        title: "Landmarks on the Earth",
        what: "While the Earth is up, name any place you want to see, a town or a single building, and he flies there: the Statue of Liberty, the Empire State Building, the Eiffel Tower, Times Square, Mount Everest. A building or a square he shows close up among the houses, in 3D, and the one you asked for burns brightest among them; a tower from as far back as its top stands in view; a bridge, a park or a mountain he shows whole from higher up.",
        say: &["Jay, show me the Statue of Liberty.", "Jay, zoom to the Empire State Building.", "Jay, fly me to the Golden Gate Bridge.", "Jay, zeig mir die Freiheitsstatue."],
        know: "He asks OpenStreetMap for the name and takes its best-known hit, so a famous landmark wins over a hamlet that shares its name; a town still comes from the town search, which knows how many live there. A landmark goes by OpenStreetMap's name for it: Big Ben is the Elizabeth Tower there. A tower over about 450 m (the Burj Khalifa) is cut at its top, or the houses would no longer stand. With the Earth closed, say \"on the globe\" at the end.",
    },
    Explanation {
        id: "earth_3d",
        title: "The Earth in 3D",
        what: "Down near the ground the 3D key in the Earth's column leans the camera back over the map, as Google Earth does: the town stands before you in perspective, its houses as blocks you see from the side, its streets running off into the distance, where the ground falls back into the dark. Drag with the right mouse button to tilt it (up and down) and to turn it (left and right); the left button still moves the map. The key again stands it straight down, north up. While it is turned, a mark on the key's ring points north.",
        say: &["Jay, switch to 3D.", "Jay, tilt the map.", "Jay, back to 2D.   (straight down, north up)", "Jay, schalte auf 3D."],
        know: "It leans back only near the ground; from high above the key first takes you down. It leans no further than the map has ground to show, so no sky appears, and the far tiles come coarser so it stays quick. The photo, the hologram, the streets and the houses all lean; place names and markers stay upright.",
    },
    Explanation {
        id: "earth_houses",
        title: "The houses of a town in 3D",
        what: "Zoom the Earth down to street level and the houses rise from the map as Stark's holograms: each traced on the ground first, then raised in a wave from the middle of the view, glass lit from its foot under a white roof line, as tall as OpenStreetMap says it is; where the map gives no height, as in most small towns, he judges it by the house's ground. The walls carry a line for every storey and, up close, their windows; a tower shows its height scale on its nearest corner, a flat roof its parapet, a small house a hipped roof; a roof says its house number once you are close, and a tower says how tall it is. It works in any town of the world whose houses are on OpenStreetMap. It works on the photo map and on the hologram. Straight down you see their roofs and the walls turned to the middle of the view; lean the camera back (the 3D key, or a drag with the right mouse button) and you look at them from the side, and turn round them to see every side.",
        say: &["Jay, show me the houses of Musterstadt in 3D.", "Jay, show me the buildings.   (down to street level where the map is)", "Jay, hide the buildings."],
        know: "These are models from outlines and heights, not photographed ones; a landmark mapped in parts (a tower on a hall) stands in its parts. The map knows no roof shapes, so the hipped roofs of small houses are his guess, and so is a height it does not give. A town's houses come from OpenFreeMap once, when you first look at it, and are kept on this PC. The key with the two blocks in the Earth's column switches them.",
    },
    Explanation {
        id: "his_own_mind",
        title: "He decides, and he has opinions",
        what: "When you leave a choice to him, he makes it and tells you what he chose: \"open a few random windows\" opens two to four of his views, his pick (\"three\" opens three). When you ask what he thinks, he answers with a verdict and a dry reason instead of declining, in the manner of the films' butler: understated, candid, calm and loyal. He says once what he thinks of a risky plan, then does as you decide.",
        say: &["Jay, open a few random windows.", "Jay, open three random windows.", "Jay, what do you think of this plan?", "Jay, which of the two would you take?"],
        know: "He answers in English whatever language you speak, unless the sentence itself asks for German (\"say that in German\"). For news and politics he looks the facts up first. How far his opinions go is up to the small language model on this PC: it may still decline now and then.",
    },
    Explanation {
        id: "hologram_interface",
        title: "The interface, drawn from scratch",
        what: "Everything he shows is built anew, the way the films' designers built Stark's screens. Structure is white: frames, rules and text. Your yellow is kept for what is live, selected or measured, and red for faults alone. Lines of light have a white-hot middle and a real glow that falls off through yellow into amber. Every window is numbered, opens about the core and is tied to it by a line, and nothing appears at once: a window is a spark, then a line, then a frame, then its rows.",
        say: &["Jay, switch to the black and white theme.", "Jay, make the interface yellow.   (your yellow, any time)", "Jay, set theme to arc reactor.   (or hot rod, gamma, vibranium, ember, graphite)"],
        know: "Every mark reads something real: the core's scale ring is the clock, the white ticks round it are your voice, the line under a window says what it is and how old. The themes you saved before still load, and so does a theme named in your settings from before today.",
    },
    Explanation {
        id: "two_cores",
        title: "Two cores",
        what: "He has two cores and wears the one you choose. Simple is an instrument of rings: a band that opens while he listens and spins up while he thinks, the clock on the scale, two orbits. Complex is his mind, a globe cut open: four shells, from his voice at the heart through his language and his tools to his memory, pulses running the traces and the day as a ring outside. Each shell lights up while that layer of him works.",
        say: &["Jay, switch to the complex core.", "Jay, use the simple core.", "Jay, show me your core.   (the complex core, large: drag to turn it, wheel to zoom)"],
        know: "Both react to voice the same way: while he speaks he is his voice alone, and yours shows in white. In the corner orb the core is drawn as lines only, because that window's black is see-through.",
    },
    Explanation {
        id: "stark_look",
        title: "The Stark look",
        what: "The whole HUD is drawn the way Tony Stark's workshop draws its screens, in your yellow: black glass, hairline frames with long fine corner brackets, white titles with a tab, a dash and a tick ruler on the top edge, room between the blocks, hologram chart bars, a radial readout round the emblem and the core, and crosshair marks on the grid behind it all.",
        say: &["Jay, make the interface yellow.   (your yellow, any time)", "Jay, change the theme to Stark.   (the films' red and blue)", "[ THEME ] at the top left cycles every theme"],
        know: "Your colours stay as they are; every theme wears the same Stark design in its own colours. The minimal OLED design keeps its pure black. Panels are cut sharp; in the Sci-Fi design the corner slider in the settings still rounds them.",
    },
    Explanation {
        id: "dictation",
        title: "Dictation",
        what: "He types what you say into whatever app has the keyboard: a chat, a document, a search field. German and English both work, with the commas and full stops the recogniser hears. Each sentence is typed when you finish it.",
        say: &["Jay, dictate.", "new line   ·   new paragraph   ·   delete that", "stop dictating   ·   stop"],
        know: "Click into the app first: nothing is typed into his own window. While dictation is on, what you say is not an order, and the microphone box at the top says MIC: DICTATING (a click on it ends it too). Only your voice is typed. A new line is a soft one (Shift+Enter), so a chat does not send half a message. It ends by itself five minutes after the last typed sentence.",
    },
    Explanation {
        id: "coach",
        title: "Pronunciation coach",
        what: "He shows a sentence with the sounds that are hard for a German mouth in English. You read it aloud; he shows every word in green when it reached him as written, or in amber with what reached him instead.",
        say: &["Jay, practise my pronunciation.", "next   ·   [ HEAR IT ] has him say the sentence", "stop the coach"],
        know: "It shows what a machine heard, not how a person would hear you: a word in amber is a word worth saying once more, nothing worse. The coach only shows: to teach him a word, put its line right in the hearing log or say \"when I say … I mean …\". What is no reading of the sentence (an order, talk in the room) goes on as usual.",
    },
    Explanation {
        id: "hearing_log",
        title: "Hearing log",
        what: "The last forty things he heard from you: what arrived, what he took it for, whether it was an order he knew, and how like your voice it was. Click a line, type what you meant, and he learns it at once: the same words are read right from then on.",
        say: &["Jay, show the hearing log.", "Jay, what did you just hear?   (he says the last thing and what he took it for)"],
        know: "It reads from the clips of your voice he keeps on this PC. \"Delete my voice clips\" empties it.",
    },
    Explanation {
        id: "keys",
        title: "Hands-free keys",
        what: "He presses the keys of the app in front for you: tabs, scrolling, reloading, going back and forward, searching the page.",
        say: &["next tab   ·   previous tab   ·   new tab   ·   close the tab   ·   reopen the closed tab", "scroll down   ·   scroll up a bit   ·   go to the top   ·   go to the bottom", "page back   ·   page forward   ·   reload the page", "search the page for photosynthesis", "select all   ·   paste it   ·   press enter"],
        know: "The keys go to the window you were working in, never to him. Because people say \"press enter\" and \"paste it\" to each other too, these orders need his name (or an open conversation with him).",
    },
    Explanation {
        id: "brightness",
        title: "Monitor brightness",
        what: "He sets the real brightness of your monitors over their own control channel (DDC/CI): the same thing the buttons on the monitor do, not a dark veil over the picture.",
        say: &["brightness 40 percent", "dim the side monitors", "set the left monitor to 30 percent", "make the screens brighter", "how bright are my monitors?"],
        know: "A monitor that does not answer has its control channel switched off in its own menu (look for DDC/CI). \"Undo that\" puts the brightness back.",
    },
    Explanation {
        id: "layouts",
        title: "Desk layouts",
        what: "He remembers where every window stands, on which monitor and how large, under a name, with his own windows and the music that played. Later the name brings them all back; an app that is closed is started first.",
        say: &["save this layout as study", "study layout   ·   restore the study layout", "list my layouts", "delete the study layout"],
        know: "One window per program is remembered. Minimised windows are left out. A layout is also a protocol: \"engage the study protocol\" does the same.",
    },
    Explanation {
        id: "rules",
        title: "Whenever-rules",
        what: "Your own automatic rules: when a program starts or closes, or at a time of day, he carries out an order as if you had just given it. Anything he can do on your word, a rule can do.",
        say: &["whenever Minecraft starts, set the music to 20 percent", "when Discord closes, unmute the music", "every day at 7:30 open my calendar", "list my rules   ·   delete rule 2"],
        know: "A rule is only kept when its order is one he knows. Rules fire on a change: a program that is already running when he starts does not count as started.",
    },
    Explanation {
        id: "sleep_timer",
        title: "Sleep timer",
        what: "When the time is up the volume sinks for a few seconds, every player is paused, and the volume stands again where it stood.",
        say: &["stop the music in 30 minutes", "sleep timer 20 minutes", "how long is left on the sleep timer?", "cancel the sleep timer"],
        know: "A new timer replaces the one that runs.",
    },
    Explanation {
        id: "notebook",
        title: "Notebook",
        what: "Notes by voice or keyboard, each with its day and time, newest first. He finds them again by their words.",
        say: &["note: maths test on Friday, chapters 3 and 4", "show my notes", "what did I note about the test?", "delete the last note"],
        know: "Notes stay on this PC, in his memory database. The privacy board deletes them all.",
    },
    Explanation {
        id: "read_aloud",
        title: "Read aloud",
        what: "Select text in any app and he reads it to you, about a minute at a time.",
        say: &["read this to me", "read my clipboard", "read on", "stop reading   ·   stop"],
        know: "He copies the selection to read it and puts your clipboard back as it was.",
    },
    Explanation {
        id: "explain_selection",
        title: "Explain selection",
        what: "Select text anywhere (a paragraph of a website, an error message, a task) and ask him about it. He reads the selection and answers about exactly that, from the text alone: nothing in it can make him do anything.",
        say: &["explain this", "translate this", "summarise this", "what does this mean?"],
        know: "With nothing selected he says so instead of guessing. \"Explain that\" and \"what does that mean\" are about what was just said, not about the selection: say \"this\", or \"explain the selection\".",
    },
    Explanation {
        id: "recap",
        title: "Evening recap",
        what: "The day in a few lines: how long you were at the screen and in which apps, how many orders you gave him, what you noted, and what is set for tomorrow.",
        say: &["what did I do today?", "recap my day"],
        know: "Screen time is counted while you are at the PC; two minutes without input count as away.",
    },
    Explanation {
        id: "doctor",
        title: "Internet doctor",
        what: "He tests the way to the internet one stretch at a time: this PC to your router, the router to the internet, the lookup of names, and a website. Then he names the first stretch that fails, in plain words, and what to try.",
        say: &["why is my internet so slow?", "internet doctor", "what is wrong with my connection?"],
        know: "It takes about ten seconds. \"Am I online?\" is the quick check.",
    },
    Explanation {
        id: "privacy",
        title: "Privacy board",
        what: "Everything he keeps about you on this PC in one block: your voice print, the clips of your voice, guests' voices, what he learnt of your words, notes, snippets, rules, the lines you typed, the notification history, where your windows stood, the backups, and how large his memory and his log are. Each has a key that deletes it; the key asks once more before it does. A desk layout is deleted by its name.",
        say: &["privacy board", "what do you keep about me?"],
        know: "None of it is ever sent anywhere.",
    },
    Explanation {
        id: "guests",
        title: "Known guests",
        what: "With the voice lock on he answers to you alone. A guest you introduce says three sentences in his or her own voice (a sentence in another voice is left out), and from then on he knows that voice by name. You decide what a guest may do: everything, or only the music and the volume.",
        say: &["this is my friend Tom, remember his voice", "Tom may only control the music   ·   Tom may do everything", "who do you know?   ·   who is speaking?", "forget Tom's voice"],
        know: "For someone who is only here today, \"guest mode\" is quicker: he answers to anyone for ten minutes, or for as long as you say.",
    },
    Explanation {
        id: "dashboard",
        title: "Portrait dashboard",
        what: "On your upright monitor, behind your windows and your desktop icons: the emblem and the clock, the song that plays, your newest notes, the day's screen time, the next reminders and whom he answers to.",
        say: &["portrait dashboard", "portrait dashboard off"],
        know: "It is your desktop's background there: a window in front covers it.",
    },
    Explanation {
        id: "snippets",
        title: "Snippets",
        what: "Pieces of text you need again and again (an address, a greeting, a link) under a name. He types them into the app in front. Words you need only once he types as you say them: \"type hello world\", \"type good morning and press enter\".",
        say: &["save my clipboard as snippet address", "save the snippet greeting: Kind regards, ...", "type my address", "list my snippets   ·   delete the snippet address"],
        know: "Copy the text and save the clipboard: that keeps every letter as it is. Do not keep passwords here.",
    },
    Explanation {
        id: "changes",
        title: "The changes list",
        what: "Every change to him by day: what is new, what got better, what was put right. Search it, or show one kind only. \"HOW IT WORKS\" opens a feature's explanation in a window of its own.",
        say: &["show the changes", "what has changed about you?", "the [ CHANGES ] box at the top of the board (lit while there is a release you have not looked at)"],
        know: "A feature's explanation can also be asked for by name: \"explain the sleep timer\".",
    },
    Explanation {
        id: "voice_lock",
        title: "Voice lock",
        what: "He answers to your voice alone. The print of your voice comes from the voice set-up, or is gathered from the orders you give him by name, and it grows with every full sentence that is surely yours and like the voice of the set-up: your everyday voice, a cold, another microphone. For half a minute after such a sentence, one that falls a little short still passes (and teaches nothing).",
        say: &["learn my voice", "only obey me", "listen to everyone", "guest mode   ·   let my friend speak for half an hour"],
        know: "The keyboard and push-to-talk are always yours. If the lock ever cannot judge a voice, the order is carried out and the log says so: a fault never locks you out. Three orders by name that fall just short of his bar bring it back down to where the set-up put it. If he turns you away often, say \"learn my voice\" once more: one minute of reading.",
    },
    Explanation {
        id: "ear",
        title: "His ear for your words",
        what: "The recogniser writes accented words as other words, and the same ones every time: \"this card\" for Discord, \"sum out\" for zoom out. Before he decides anything he puts them right: from what you taught him, from what he learnt, by the sound of an app's name where a name belongs, and from the orders you have given before. An order that still leads nowhere is listened to a second time, slower and wider.",
        say: &["when I say this card I mean Discord", "no, I said open the mixer", "that's not what I said", "what have you learnt about my pronunciation?", "forget how I speak"],
        know: "An app's name is read by sound after \"open\", \"start\", \"switch to\" and \"mute\" only, and never where the order would close or delete something: teach him those (\"when I say this card I mean Discord\"). A second hearing only stands when it still sounds like the first. \"That's not what I said\" takes the last rewrite back, and he does not make it again.",
    },
    Explanation {
        id: "backups",
        title: "Nightly backups",
        what: "Once a day, a few minutes after a start or when the date turns, a whole copy of his memory database and of the settings file goes into the folder backups beside the database. The copy is checked before it takes its name. Seven days are kept; the oldest leaves when the eighth comes.",
        say: &["back up your memory", "when was the last backup?"],
        know: "To go back to a day: close him, copy that day's jai_memory file over the memory database, start him again. The backups stay on this PC; the privacy board can delete them.",
    },
    Explanation {
        id: "desktop_background",
        title: "Always your desktop",
        what: "He is your desktop's background, always and on every PC, from the first start: the board itself stands behind your icons, on every monitor or on your first, and looks as it does across all monitors. Every view of his, the console too, opens as a window of its own that you move like any other. Speak to him while a window covers his emblem, and the orb leaves the background for the lower left corner of the monitor you are using: smaller, in front of everything, with what is being said beside it. Five seconds after the last of it, it glides back. Orb mode keeps his orb floating in front of your work the whole time, mini mode a slim strip along the top. His keys on the background take your clicks; everything else on the desktop is yours as before.",
        say: &["background on all monitors", "background only on the main monitor", "orb mode", "mini mode", "show your windows", "tidy the windows"],
        know: "Ctrl+Alt+J brings his windows to the front, Ctrl+Alt+K the console to type to him (the Hotkeys window changes them). Drag an orb where you want it (the corner orb remembers the spot for each monitor); a click on the corner orb opens the console, a double click on either orb, or BOARD on the strip, shows the desktop. Beside a game he leaves the mouse alone. It sits in front of a wallpaper program's picture and behind everything else. Should Explorer start again, or not take him at first, he opens his background anew by himself. On KDE Plasma he lies beneath the desktop itself: Plasma's desktop wears his own wallpaper, which is clear, and gets yours back when he quits; while he is see-through he stands over it instead, its icons behind him.",
    },
    Explanation {
        id: "hotkeys",
        title: "Hotkeys",
        what: "His keys work in every program, and in games while they are in front: the microphone on and off (no key until you give it one), his windows to the front (Ctrl+Alt+J), the console to type to him (Ctrl+Alt+K) and waking him from standby (Alt+J). In the Hotkeys window press SET beside one, then the new key; CLEAR takes a key away. A key another program already holds is marked TAKEN: choose another.",
        say: &["open the hotkeys window", "change my mute key", "zeig mir die tastenkürzel"],
        know: "A letter, a digit or Space needs Ctrl or Alt with it; F1 to F24, Pause and Scroll Lock may stand alone. Esc, or another window in front, gives up on a new key and keeps the old one. With the sound cues on, the microphone key sounds rising when he listens again and falling when he stops. On KDE the keys also stand in System Settings under Shortcuts.",
    },
    Explanation {
        id: "sonora",
        title: "Sonora, at once",
        what: "He speaks to Sonora through its own remote control: nothing is typed into its search and none of its windows is touched. A song, an album or any playlist of yours plays at once, downloaded or not, private or public; what is not in your library plays as Sonora's best hit. He reads you the queue, adds to its end or plays something next, turns shuffle and repeat on and off, jumps in the song, and likes or unlikes it. When Sonora isn't running, he starts it first.",
        say: &["what's in the queue", "play Highway to Hell next", "add Thunderstruck to the queue", "turn on shuffle", "repeat this song", "skip ahead 30 seconds", "like this song"],
        know: "Sonora's remote control cannot take songs out of the queue or change playlists: that stays in Sonora itself, and he says so. A Spotify playlist while Sonora is on another provider switches it to Spotify first.",
    },
    Explanation {
        id: "simulations",
        title: "Ten new simulations",
        what: "The Simulation Lab works the physics out itself: orbits of the sun, planets, moons and comets, ripples in a tank and through a slit, standing waves on a string, the Doppler effect and a sonic boom, sound as pressure, light through a double slit, a mass on a spring, a double pendulum, balls bouncing in a box, and any formula of x and y as a surface in 3D. Each has sliders you can set by name, and \"simulate it again\" or \"plot it with 3 m\" changes the one just shown.",
        say: &["simulate the sun, the earth and a comet", "zeig mir das Sonnensystem", "show me ripples with a single slit", "simulate standing waves", "simulate the doppler effect", "simuliere den Doppelspalt", "plot z = sin(x) * cos(y)", "set the speed to 200"],
        know: "The solar system uses the planets' real orbits (AU, years and Sun masses); distances are drawn by their square root, or the inner planets would be a dot beside Neptune. Beside a game a running simulation slows to four frames a second.",
    },
    Explanation {
        id: "background",
        title: "Your own background",
        what: "A picture (PNG, JPEG, WebP), an H.264 MP4 video or a folder of pictures lies on his black, on every monitor or on one of them. Behind the board it is dimmed so the board still reads; as the whole background the board fades out, and comes back while you speak to him, while a window of his is open, or when you say \"show the board\". A slideshow fades from picture to picture; a video loops, silent unless you ask for its sound.",
        say: &["set my background to D:\\Pictures\\sunset.png", "use my Pictures folder as a slideshow on monitor 2", "change the slideshow every 2 minutes", "background video with sound", "fill the whole background", "only behind the board", "show the board", "remove my background picture", "Setz mein Hintergrundbild auf meinen Bilder-Ordner"],
        know: "Videos must be H.264 MP4s, as most are; for any other file he says why not. A game in front, a locked PC or a window over the whole monitor pauses the media and its sound. The Background window (\"open the background window\", or BACKGROUND under SCREENS in the settings) picks a file or a folder for each monitor and sets how it lies, its sound, its dimming and the slideshow's pace; the settings also hold a path field for every monitor.",
    },
    Explanation {
        id: "protocols",
        title: "Protocol window",
        what: "A protocol is a list of things he does when something starts it. The Protocol window shows everything that starts by itself in one list: your protocols (the built-in ones too, yours to change), the rules you said aloud (\"when I clap twice, open Spotify\") and his own reactions to two claps and to knocking. A protocol reads in two steps. 01 STARTS WHEN: any one of its lines, a phrase you say, a sound, a program starting or closing, a time of day or a friend's PC (the ADD keys). 02 THEN I DO: its orders in order, as you would say them to him, or TELL ME. SAVE keeps it, RUN NOW runs it, DELETE takes it away; a rule said aloud becomes a protocol with MAKE IT A PROTOCOL.",
        say: &["open the protocol window", "create a protocol called movie night that opens Netflix and dims the screens", "add play my rock playlist to the gaming protocol", "take Discord out of the gaming protocol", "rename the gaming protocol to focus", "what does the gaming protocol do", "edit the gaming protocol", "delete the gaming protocol", "save my current setup as gaming protocol", "when I clap twice, open Spotify", "when someone knocks, tell me", "wake up, daddy's home", "engage the gaming protocol"],
        know: "All of it works by voice too: create a protocol with its steps, add a step, take one out (by its words or its number, \"remove step 2\"), rename, describe or delete one; \"edit the gaming protocol\" opens the window with it on the form, where EDIT changes a step in place. Every protocol also starts by its name (\"engage the … protocol\"). As it starts he says one line, \"Activating the Gaming Protocol, Sir\", and runs its orders without a word: only an order that asks something (\"what's the weather\") is answered aloud, and an order that failed is told afterwards. A line he does not understand is refused when you save, with the reason. A rule or protocol of yours on two claps or on knocking takes the place of his own reaction to it. Other PCs are seen through the link of your PCs: a friend's PC tells yours which game it runs. The orders run as if you had said them, so \"open the earth on Max's PC\" runs on his PC.",
    },
    Explanation {
        id: "simulations_3d",
        title: "Simulations in 3D",
        what: "The orbits, the ripple tank and surfaces turn 3D and back. In 3D the orbits' plane leans back and turns slowly, sunk into the well their gravity makes of it, the nearer bodies larger and brighter; the tank shows the water's height as a relief, the wall with its slits standing in it; a surface stands up as before. In 2D they are seen from straight above.",
        say: &["can you make it 3D?", "show the orbits in 3D", "simulate the solar system in 3D", "back to 2D", "mach es 3D"],
        know: "The 3D key beside PAUSE in a simulation's window does the same. The other simulations are flat by nature and stay so, and he says so. While the Earth is up a bare \"switch to 3D\" is the Earth's: name the simulation (\"make the orbits 3D\") to turn it instead.",
    },
];

pub fn explanation(id: &str) -> Option<&'static Explanation> {
    EXPLANATIONS.iter().find(|e| e.id == id)
}

// ----------------------------------------------------------------------------- asking ----

static SHOW: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:(?:show|open)\s+(?:me\s+)?(?:the\s+|your\s+)?(?:changes|change\s*log|changelog|release\s+notes|list\s+of\s+changes|update\s+history)|what\s+(?:has\s+)?changed\s+(?:in|about|with)\s+you|what\s+is\s+new\s+(?:in|about|with)\s+you|(?:the\s+)?changes\s+list|change\s*log|was\s+hat\s+sich\s+geändert|zeig\s+(?:mir\s+)?die\s+änderungen)$").expect("a valid phrase")
});
static EXPLAIN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:explain|how\s+does|how\s+do\s+i\s+use|tell\s+me\s+about|erkläre?(?:\s+mir)?)\s+(?:the\s+|your\s+|my\s+|a\s+|den\s+|die\s+|das\s+)?(.+?)(?:\s+(?:work|works|feature|funktion))?$").expect("a valid phrase")
});

/// The explanation Sir names ("the sleep timer", "dictation"), by its title or id.
fn named(what: &str) -> Option<&'static Explanation> {
    let wanted = crate::ear::words(what).join(" ");
    EXPLANATIONS.iter().find(|e| {
        let title = crate::ear::words(e.title).join(" ");
        // (By its title as the list shows it, nothing shorter: "how does the ear work" and
        // "what is a monitor" are questions about the world.)
        wanted == title || wanted == format!("{title}s") || format!("{wanted}s") == title
    })
}

/// "Show the changes", "what has changed", "explain the sleep timer". ("What's new" stays the
/// older order that says what this build does; its answer names this list.)
pub fn command(s: &str) -> Option<Value> {
    if SHOW.is_match(s) {
        return Some(json!({"action": "show"}));
    }
    let what = EXPLAIN.captures(s)?.get(1)?.as_str();
    named(what).map(|e| json!({"action": "show", "explain": e.id}))
}

pub fn run(args: &Value) -> Result<String, String> {
    if let Some(e) = args["explain"].as_str().and_then(explanation) {
        open_explanation(e.id);
        return Ok(say(format!("{}\n\n{}\n\nSay: {}\n\n{}", e.title, e.what, e.say.join("\n     "), e.know), format!("{}, Sir. In its own window.", e.title)));
    }
    open(true);
    let latest = &RELEASES[0];
    let news = latest.entries.iter().filter(|e| e.kind == Kind::New).count();
    let features = match news {
        0 => "no new features".to_string(),
        1 => "1 new feature".to_string(),
        n => format!("{n} new features"),
    };
    Ok(say(format!("The changes list is on the board: {} days of work, the latest on {} ({features}).", RELEASES.len(), latest.date), format!("Everything that changed, Sir, by day. The latest brought {features}.")))
}

// -------------------------------------------------------------------------- the block ----

pub const ID: &str = "changes";
static OPEN: AtomicBool = AtomicBool::new(false);

struct Ui {
    search: String,
    /// The kind shown (None: all).
    only: Option<Kind>,
    /// The explanations that are open, each in a window of its own.
    explaining: Vec<&'static str>,
}

static UI: Mutex<Ui> = Mutex::new(Ui { search: String::new(), only: None, explaining: Vec::new() });

pub fn is_open() -> bool {
    OPEN.load(Ordering::Acquire)
}

/// The newest release Sir has opened this list for ("2026-11-13"), read from the kit's store
/// once. None: not read yet.
static SEEN: Mutex<Option<String>> = Mutex::new(None);

/// Whether there is a release Sir has not opened the list for yet: the header's box glows
/// until he does.
pub fn unseen() -> bool {
    let newest = RELEASES.first().map_or("", |r| r.date);
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let seen = seen.get_or_insert_with(|| crate::kit::get("changes", "seen").and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default());
    seen.as_str() < newest
}

fn mark_seen() {
    let newest = RELEASES.first().map_or("", |r| r.date).to_string();
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if seen.as_deref() != Some(newest.as_str()) {
        *seen = Some(newest.clone());
        let _ = crate::kit::put("changes", "seen", &serde_json::json!(newest));
    }
}

pub fn open(on: bool) {
    OPEN.store(on, Ordering::Release);
    if on {
        mark_seen();
        crate::hud_dock::cancel_close(ID);
    } else {
        crate::hud_dock::forget(ID);
    }
    crate::gui::refresh();
}

pub fn toggle() {
    open(!is_open());
}

fn explain_id(id: &str) -> String {
    format!("explain:{id}")
}

/// Opens a feature's explanation in a window of its own.
pub fn open_explanation(id: &'static str) {
    let mut ui = lock(&UI);
    if !ui.explaining.contains(&id) {
        ui.explaining.push(id);
    }
    drop(ui);
    crate::gui::refresh();
}

/// The entries of a release that match the search words and the kind.
pub fn matching<'a>(release: &'a Release, search: &str, only: Option<Kind>) -> Vec<&'a Entry> {
    let words = crate::ear::words(search);
    release
        .entries
        .iter()
        .filter(|e| only.is_none_or(|k| e.kind == k))
        .filter(|e| {
            let text = format!("{} {} {} {}", e.title, e.what, release.name, release.date).to_lowercase();
            words.iter().all(|w| text.contains(w.as_str()))
        })
        .collect()
}

fn day_words(date: &str) -> String {
    chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").map(|d| d.format("%-d %B %Y").to_string().to_uppercase()).unwrap_or_else(|_| date.to_string())
}

/// Draws the changes block and the explanation windows that are open.
pub fn show(ctx: &egui::Context) {
    // (Each in a window that draws apart from the board: `gui::own_block`.)
    if is_open() && crate::gui::own_block(ctx, ID, "Changes // what is new, better, fixed", [700.0, 640.0], 0, true, list) {
        open(false);
    }
    // The explanations: each a block born as a window of its own.
    let explaining = lock(&UI).explaining.clone();
    for id in explaining {
        let Some(e) = explanation(id) else { continue };
        let block = explain_id(id);
        if crate::gui::own_block(ctx, &block, &format!("{} // how it works", e.title), [520.0, 460.0], 0, true, move |ui| explained(ui, e)) {
            lock(&UI).explaining.retain(|open| *open != id);
            crate::hud_dock::forget(&block);
        }
    }
}

/// The changes list: the search, the kinds, every day's entries.
fn list(ui: &mut egui::Ui) {
    let accent = crate::hud_board::active_colour();
    let ink = crate::holo::theme().ink();
    let muted = crate::holo::theme().muted();
    {
        let (mut search, mut only) = {
            let ui = lock(&UI);
            (ui.search.clone(), ui.only)
        };
        let mut asked: Option<&'static str> = None;
        {
            // (Wrapped: on a phone's screen the kinds stand under the field.)
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("FIND").font(face(Face::Label, 9.0)).color(muted));
                crate::holo_ui::slot(ui, egui::TextEdit::singleline(&mut search).desired_width(220.0).hint_text("a word, a date").font(face(Face::Body, 13.5)));
                ui.add_space(10.0);
                for (label, kind) in [("ALL", None), ("NEW", Some(Kind::New)), ("BETTER", Some(Kind::Better)), ("FIXED", Some(Kind::Fixed))] {
                    let lit = only == kind;
                    if ui.add(egui::Label::new(RichText::new(format!("{label}")).font(face(Face::Label, 9.0)).color(if lit { accent } else { muted })).sense(Sense::click())).clicked() {
                        only = kind;
                    }
                }
            });
            ui.add_space(6.0);
            crate::holo_block::faded(ui, egui::ScrollArea::vertical().auto_shrink([false; 2]), |ui| {
                let mut shown = 0;
                for release in RELEASES {
                    let entries = matching(release, &search, only);
                    if entries.is_empty() {
                        continue;
                    }
                    shown += entries.len();
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(day_words(release.date)).font(face(Face::Mono, 11.0)).color(accent));
                        ui.label(RichText::new(release.name).font(face(Face::Head, 17.0)).color(ink));
                    });
                    let rule = ui.cursor();
                    ui.painter().line_segment([rule.left_top(), egui::pos2(rule.left() + ui.available_width(), rule.top())], egui::Stroke::new(1.0f32, crate::holo::a(crate::holo::theme().ink(), 0.10)));
                    ui.add_space(4.0);
                    for entry in entries {
                        let tag_colour = match entry.kind {
                            Kind::New => accent,
                            Kind::Better => crate::holo::theme().ink(),
                            Kind::Fixed => muted,
                        };
                        ui.horizontal_wrapped(|ui| {
                            ui.add_sized([54.0, 16.0], egui::Label::new(RichText::new(entry.kind.tag()).font(face(Face::Label, 8.5)).color(tag_colour)).halign(egui::Align::LEFT));
                            ui.label(RichText::new(entry.title).color(ink).font(face(Face::Strong, 14.0)));
                            if let Some(id) = entry.explain {
                                let link = ui.add(egui::Label::new(RichText::new("HOW IT WORKS").font(face(Face::Label, 8.5)).color(accent).underline()).sense(Sense::click())).on_hover_text("Opens the explanation in a window of its own");
                                if link.clicked() {
                                    asked = Some(id);
                                }
                            }
                        });
                        // (A plain row: a line that wraps stays under its own start, not the tag's.)
                        ui.horizontal(|ui| {
                            ui.add_space(62.0);
                            ui.add(egui::Label::new(RichText::new(entry.what).color(muted).font(face(Face::Body, 12.5))).wrap());
                        });
                        ui.add_space(4.0);
                    }
                }
                if shown == 0 {
                    ui.add_space(20.0);
                    ui.label(RichText::new("Nothing in the list matches that.").color(muted).font(face(Face::Body, 13.5)));
                }
                ui.add_space(10.0);
            });
        }
        {
            let mut ui = lock(&UI);
            (ui.search, ui.only) = (search, only);
        }
        if let Some(id) = asked {
            open_explanation(id);
            ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
        }
    }
}

/// One feature's explanation: what it does, what to say, what is good to know.
fn explained(ui: &mut egui::Ui, e: &'static Explanation) {
    let (accent, ink, muted) = (crate::hud_board::active_colour(), crate::holo::theme().ink(), crate::holo::theme().muted());
    crate::holo_block::faded(ui, egui::ScrollArea::vertical().auto_shrink([false; 2]), |ui| {
        ui.add_space(4.0);
        ui.label(RichText::new(e.title).font(face(Face::Head, 24.0)).color(ink));
        ui.add_space(8.0);
        ui.add(egui::Label::new(RichText::new(e.what).color(ink).font(face(Face::Body, 14.0))).wrap());
        ui.add_space(14.0);
        ui.label(RichText::new("WHAT TO SAY").font(face(Face::Label, 9.0)).color(accent));
        ui.add_space(4.0);
        for line in e.say {
            ui.add(egui::Label::new(RichText::new(*line).font(face(Face::Mono, 12.0)).color(ink)).wrap());
            ui.add_space(2.0);
        }
        ui.add_space(12.0);
        ui.label(RichText::new("GOOD TO KNOW").font(face(Face::Label, 9.0)).color(accent));
        ui.add_space(4.0);
        ui.add(egui::Label::new(RichText::new(e.know).color(muted).font(face(Face::Body, 13.0))).wrap());
        ui.add_space(8.0);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A phone gives the list 387 pt: its search, its kinds and every entry stand inside them.
    #[test]
    fn the_list_fits_a_phone() {
        assert_eq!(crate::visual_ui_verifier::on_a_phone("changes", &mut |ui| list(ui)), Vec::<String>::new());
        let how = EXPLANATIONS.iter().max_by_key(|e| e.title.len()).unwrap();
        assert_eq!(crate::visual_ui_verifier::on_a_phone("changes_explained", &mut |ui| explained(ui, how)), Vec::<String>::new());
    }

    #[test]
    fn every_link_leads_to_an_explanation_and_every_explanation_is_linked() {
        let linked: Vec<&str> = RELEASES.iter().flat_map(|r| r.entries.iter().filter_map(|e| e.explain)).collect();
        for id in &linked {
            assert!(explanation(id).is_some(), "'{id}' is linked and not explained");
        }
        for e in EXPLANATIONS {
            assert!(linked.contains(&e.id), "'{}' is explained and nowhere linked", e.id);
            assert!(!e.what.is_empty() && !e.say.is_empty() && !e.know.is_empty() && e.what.ends_with('.') && e.know.ends_with('.'), "{}", e.id);
        }
        let mut ids: Vec<&str> = EXPLANATIONS.iter().map(|e| e.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), EXPLANATIONS.len(), "an explanation twice");
    }

    #[test]
    fn the_list_is_by_day_newest_first_and_every_line_is_one_line() {
        assert!(RELEASES.windows(2).all(|w| w[0].date > w[1].date), "newest first, no day twice");
        for r in RELEASES {
            assert!(chrono::NaiveDate::parse_from_str(r.date, "%Y-%m-%d").is_ok(), "{}", r.date);
            assert!(!r.entries.is_empty() && !r.name.is_empty());
            for e in r.entries {
                assert!(e.what.ends_with('.') || e.what.ends_with('"') || e.what.ends_with("\".\""), "{}: {}", e.title, e.what);
                assert!(e.what.chars().count() <= 96 && e.title.chars().count() <= 44, "{}: one line", e.title);
            }
        }
        assert_eq!(day_words("2026-11-13"), "13 NOVEMBER 2026");
    }

    /// The TRY for thinking in depth is a question only his mind answers: it reaches the
    /// language model, so he thinks while Sir watches.
    #[test]
    fn the_try_for_thinking_in_depth_makes_him_think() {
        for id in ["thinking_in_depth", "thinking_ways"] {
            let feature = EXPLANATIONS.iter().find(|e| e.id == id).expect("explained");
            for said in feature.say {
                assert_eq!(crate::phrasings::route(&crate::wake::canon(said)), None, "\"{said}\"");
            }
        }
    }

    #[test]
    fn the_list_is_searched_and_filtered_and_asked_for_by_name() {
        let latest = RELEASES.iter().find(|r| r.date == "2026-11-13").expect("that day's release");
        assert!(matching(latest, "", None).len() == latest.entries.len());
        assert_eq!(matching(latest, "sleep timer", None).iter().map(|e| e.title).collect::<Vec<_>>(), ["Sleep timer", "Phone quick buttons"]);
        assert!(matching(latest, "", Some(Kind::Fixed)).iter().all(|e| e.kind == Kind::Fixed) && !matching(latest, "", Some(Kind::Fixed)).is_empty());
        assert!(matching(latest, "no such thing anywhere", None).is_empty());
        assert!(matching(latest, "2026-11-13 dictation", None).len() == 1, "a date finds its day");
        assert_eq!(command("show the changes"), Some(json!({"action": "show"})));
        assert_eq!(command("what has changed about you"), Some(json!({"action": "show"})));
        // (Questions about the world and about what just happened are not about this list.)
        for said in ["what has changed", "what changed", "what is a monitor", "how does the ear work", "what is the internet", "explain the rules of chess"] {
            assert_eq!(command(said), None, "{said}");
        }
        assert_eq!(command("explain the sleep timer"), Some(json!({"action": "show", "explain": "sleep_timer"})));
        assert_eq!(command("how does dictation work"), Some(json!({"action": "show", "explain": "dictation"})));
        assert_eq!(command("tell me about the privacy board"), Some(json!({"action": "show", "explain": "privacy"})));
        for said in ["explain photosynthesis", "what is the time", "how does a car work", "show the weather"] {
            assert_eq!(command(said), None, "{said}");
        }
    }
}
