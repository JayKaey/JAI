# J.A.I. guide

[Back to quick start](README.md) · [Install](#jai-on-other-pcs) · [First start](#first-start) · [Windows build](#build) · [Linux](#linux)

| I want to… | Go to |
| --- | --- |
| Learn what to say | [Commands](#how-he-understands-you) · [Wake word](#who-he-listens-to) · [Daily tasks](#everyday-helpers) |
| Set up my desktop | [Appearance](#the-look) · [Windows and screens](#screens) · [Settings by voice](#desktop-settings-by-word) |
| Play music | [Volume](#volume) · [Music and lyrics](#music) · [Party Lyrics](#party-lyrics) |
| Make something | [The Workshop](#the-workshop) · [3D printing](#3d-printing) · [ESP32](#esp32-workbench) |
| Connect devices | [Phone page](#phone-page) · [iPhone](#iphone-app) · [Android](#android) · [Accounts](#accounts) |
| Work on the code | [Tests](#tests) · [Developer commands](#developer-orders) |

A local voice assistant for Windows (and Linux) in native Rust. Speech recognition (Whisper), voice
activity detection (Silero), speech synthesis (Kokoro), the language model (llama.cpp's server,
on the processor) and the egui HUD all run on the PC; there is no cloud speech or text-to-speech.

His name is J.A.I., said "Jay". He answers to it said or spelt a little wrong ("Jai", "Jae",
"J A I", "Hey Jay"); what the letters stand for is yours to set (`name_meaning` in
`jai_config.json`). His files carry his name too: `JAI.exe`, `jai_config.json`,
`jai_memory.db`, `jai.log` and his folders (`Documents\JAI Models`, `Documents\JAI_Research`,
...).

## Build

You need a stable Rust toolchain, the Visual Studio C++ build tools with the Windows SDK, CMake,
Ninja, libclang and the Vulkan SDK (`whisper-rs-sys` compiles whisper.cpp with its Vulkan path,
`VULKAN_SDK` set). `build.bat` sets the paths for the PC it was written on (CMake and Ninja from
Visual Studio, `LIBCLANG_PATH`); change them at its top for yours.

```
build.bat
```

That runs `cargo build --release` and then `tools\package.ps1`, which copies
`target\release\jai.exe` to `JAI.exe` together with the DLLs it needs.

## First start

The models and runtimes are too large for git and are not in this repository:

- `models\`: Whisper, Kokoro and Silero. `JAI.exe --download-models` installs what is missing;
  `--check-models` only reports. Whisper hears on the CPU from the first second and moves to the
  graphics card (any make, through Vulkan) with the larger `ggml-large-v3-turbo-q5_0.bin` once
  that has loaded, when the card has room for it. Playing a game keeps the same speech model
  while there is enough video memory. If the card runs short, he can listen on the CPU.
- `models\llm\`: the language model, one file (`Qwen3.5-2B-Q4_K_M.gguf`, 1.3 GB), fetched from
  Hugging Face at the first start and checked by its SHA-256. He answers on the processor: no
  graphics card is needed, and the model takes about 2.3 GB of RAM.
  A larger one for the graphics card (`Qwen3.5-4B-Q4_K_M.gguf`, 2.7 GB) is fetched only when you
  switch it on (see "How he understands you").
- Instant Replay ("clip that") keeps the screen only once you have switched it on (“turn on instant
  replay”, or the Integrations window). Highlights, the clips he saves by himself when somebody laughs or
  shouts in a game, are off until you ask for them, too.
- `runtime\llama` and `runtime\espeak-ng`: when they are missing, `tools\package.ps1` fetches
  llama.cpp's server (release b12774, checked by its SHA-256; only the server and its libraries
  are kept) and copies eSpeak NG from a local install.
- `bin\cloudflared.exe`: downloaded on first use for the phone page's tunnel (SHA-256 verified).

The app writes `jai_config.json` and `jai_memory.db` next to the executable. They hold
personal data (settings, the phone pairing key, conversations, sealed account tokens), so git
ignores them, as it does the logs, the phone page's TLS key and the packaged executables.

The film-voice reference recording is not included either. To calibrate the voice, put your own
clip at `assets\jai_voice_reference.mp3` and run `JAI.exe --voice-calibrate`.

JAI speaks Received Pronunciation through a dry studio chain. This is an approximation built
from stock voices, not a clone of an actor. Besides the similarity of the voice to its clip, the
exhaustive verifier measures that the speech recogniser understands it.

To have him start whenever you log in, say "start with Windows" ("starte mit Windows"), tick
"Start with Windows" in the tray menu, or switch it on in the settings (PRESENCE). That is a `JAI`
entry of your own under Windows' Run key, so Task Manager's Startup page shows it too (on KDE:
`~/.config/autostart/jai.desktop`). "Don't start with Windows any more" takes it out again.

## How he understands you

Most orders never reach the language model: his own rules read them in a few milliseconds, in
English, in German and as they are misheard. What is said of an alarm, a list, an appointment, the
time, the weather, a song, the volume or a light may have more words round it than any rule: "could
you let me know if there are any meetings on my schedule for Friday", "trag am 3. März um 15 Uhr ein
Treffen mit Max ein". It counts when he has understood every single word; with one he does not know
the sentence goes on as it is. An order no rule reads is then taken by its meaning.
A small model of sentences inside him turns what you said into a point, in five milliseconds on one
core, and looks which of the 7,000 wordings he knows of his 880 orders lie near it, and how near 800
sentences of plain talk do. The one order that is clearly nearest is carried out as if you
had said it in his own words: "freeze the song for a sec" pauses the music. The words are checked
beside it, because a point tells left from right badly: a "not", a "never", a complaint, another
number or name, two orders in one sentence or an order and its opposite keep him from guessing. What
no word takes back he asks about first ("Shall I …, Sir?"), the PC's power always. Measured on
2026-12-25 on sentences written anew: of 130 orders 54 done rightly at once and 3 wrongly, the
others went on as before; of 170 sentences that are no orders, half of them made to sound like
one, 3 were taken for one. The model is
[MiniLM](https://huggingface.co/sentence-transformers/paraphrase-multilingual-MiniLM-L12-v2)
(Apache 2.0), cut down to English and German and to 33 MB; what tells an order from talk was learnt from the
sentences of [MASSIVE](https://github.com/alexa/massive) (CC BY 4.0) and
[Tatoeba](https://tatoeba.org) (CC0). The first start after an update that brings new wordings spends about a
minute of one core on them, once.

What is near no order at all goes straight to the conversation. The rest is carried out by example.
He looks up the orders he knows that are nearest to the sentence (several hundred, each with
the call that carries it out) and the tools whose own words the sentence shares, shows the
model those few, and the model writes the one call for the sentence or says that it is none;
then he answers. So "activate shuffle", "could you put the core away" or "das Lied nervt,
nächstes" are carried out though no rule holds them, and a new way of saying something works
for every tool he has. The checks are those of every order: a plain question only reads, and
what cannot be taken back with a word is asked first.

Several orders in one sentence run side by side ("open the earth and zoom into New York": a
panel one of them opens is up for the ones after it), and orders said one right after another
all happen: the next one stops his voice, never the work of the one before. Asked to open a
window, he opens it and says that it is open, nothing more.

A question of common knowledge (how high, how old, when, who, which is the largest …) is looked up at
Wikipedia while you still speak: only the words of the question go there, and never one about
yourself, your files, your PC or your day. He reads the sentences that tell it before he answers.
Where none surely does (it has to hold every word that was asked, the kind of figure, the date or
the name, and stand in the article of the thing itself), he still reads the nearest ones when you
asked for a measure or for how things are now, and answers everything else from memory, at once:
there such lines mislead a small model as often as they help it. Measured on 2026-12-25 on 150 such
questions: from memory alone he told 126 rightly, this way 137.

What can be read out he reads out himself, in a fifth of a second and without the model, which garbles
figures now and then: when somebody was born or died, where, and how old they are; when a war began and
ended; how high, long or deep a thing is; how many people live in a place; who won a World Cup, a
championship or a song contest in the year you name, or the last one. A figure is told only as the thing's own: never
its north face's, its navigable stretch's, that of the region around a city or one of long ago. Checked
on 2026-12-25 on 750 heights, lengths, numbers of people and winners; what is not clear he leaves to
the model, together with the lines.

A question that hangs on the one before it is asked with its name. After "who painted the Mona
Lisa?" "when was he born?" asks when Leonardo da Vinci was born, after "how tall is the Eiffel
Tower?" "and the Zugspitze?" asks how tall that is. A "yes" or an "okay" when nothing waits for one
gets a short word back, at once.

He learns your wording. An order the model worked out and carried out is kept with its call;
the next time you say it he needs no model and does it at once (music, volume, programs,
windows, his own views and whatever only reads; a message, a file or a command is worked out
anew each time). "What have you learnt?" lists them, "that's not what I meant" takes back what
he learnt or replayed in the last three minutes (that call is never made for that sentence
again), and "forget what you learnt" all of it. Nothing is trained and nothing leaves the PC.

What the model writes is checked before it is carried out: an argument the tool does not have
is left out, a value outside a tool's fixed set is put right from the nearest order of that
tool or the call is dropped, and a sentence that begins with a word of talking ("tell me a
joke", "explain …") goes to the conversation unless a tool is plainly meant. Measured on
2026-12-01 over twenty sentences no rule reads (thirteen orders, seven of small talk), on an
eight-core desktop processor while a game ran beside it: the right tool, or rightly none, for
seventeen; eight of the twelve calls written were right in every argument; two to three and a
half seconds for a new order, none for a learnt one.

### Orders that look first

"Toggle" looks how a thing stands and does the other: "toggle mute", "toggle party lyrics", "toggle
the kitchen light", "turn dark mode on or off", "schalte den Ton um". It works with everything he can
switch and read back: the sound, one program's sound, your own mute in a call and in Discord, his ears,
lamps and plugs, desktop settings, shuffle and repeat, focus mode, party lyrics, hand control, full
screen and his windows. Another program is minimised and comes back, he never closes it.

"If" does the same with orders of yours: "if I'm unmuted, mute, if I'm muted, unmute", "if the music is
playing, pause it, otherwise play it", "turn on the desk lamp unless a game is running", "wenn ich im
Call bin, mach die Musik leiser, sonst lauter". What may stand behind "if": whatever can be toggled ("the
light is on", "I'm muted"), music, a game, a call, a program that is open, the time and the day, your
headset and whether you stand (these two while the camera watches), and several of them joined by "and".
It may stand behind the order, too, and "it" is then the program you named: "close Discord if it's still
open", "start Steam if it isn't running", "lock the PC if no game is running". He looks once, at that
moment, and then carries out the one that fits; if none does he says so and leaves it. If he can't tell
how the thing stands, he says that and does nothing.

"Whenever" stays a rule that waits for something to happen. Both kinds work wherever an order does: said
or typed, as what a gesture does, as a step of a protocol, and as a command of your own ("when I say
quiet please, if the music is playing, pause it, otherwise mute").

The model is Qwen3.5 2B in 4 bits (one file of 1.3 GB) on llama.cpp's server, which he starts
hidden on a port of its own and stops with himself. It runs on the processor alone: about
2.3 GB of memory, no video memory. `primary_model` in `jai_config.json` names another GGUF
file (`owner/repo/file.gguf` on Hugging Face, or a file in `models\llm`), `num_thread` how
many threads it may take (0 lets the engine choose). On an eight-core, 16-thread desktop
with a limit of 8 or automatic, the stock voice model uses eight threads to read a prompt and
seven to generate the answer. Other models and thread limits keep their own settings.
On the same desktop, Kokoro with automatic CPU threads limits how long its workers spin
between operations to 50 microseconds. The worker count and speech model stay the same.
While the processor is busy with something else he thinks more slowly.

**A larger model on the graphics card.** Off at first: Settings → TOOLS → Larger language model, or
"Use the larger language model". Qwen3.5 4B, twice the size, then answers from the card whenever
nothing else needs it. The small one stays loaded on the processor and takes over at once when a
game starts, a call begins, the Workshop works, he stands by or the card's memory runs short; the
larger one finishes its sentence, for six seconds at most, and leaves the card. It comes back by
itself, a few seconds after the card is free (4.7 GB of it), and reads his prompts before it answers
anything; the very first time the card's driver builds its programs for most of a minute, and the
small one answers meanwhile. "Which language model are you using?" tells you who answers now, "Use
the small model again" ends it.

| Measured on an RTX 3060 Ti | Small, processor | Larger, card |
|---|---|---|
| Little stories with numbers (100 new ones), right and wrong | 82 and 7 | 90 and 2 |
| The right tool for a freely worded order (of 20) | 16 | 17 |
| A whole answer | 2 s | 0.7 s |
| Memory | 2.3 GB | 3 GB of the card and 2 GB more |
| Power while it writes | the processor's | about 200 W, at rest none |
| Pictures of a light desktop in time, at 180 a second | all | all, also while it writes |

## Who he listens to

The MODE key in the strip at the top switches between two ways, and so do "switch to free hand
mode" and "switch to wake word mode". With his wake word only a sentence with his name in it is
his (the answer to a question of his needs none). In free hand mode, in a conversation with him
and with his window in front, he decides for himself whether a sentence was meant for him.

No single sign decides that; many weak ones are added up (`addressee`), as the studies of it do:

- **The words.** An order he knows, a question about the world or your own day, "please" speak for
  him; a friend's name, "bro", "he said", "we", a story, "are you hungry?", "pass me the charger"
  against.
- **What was said before.** An answer to his own question or his own subject is his; the subject
  you were on with somebody else is not.
- **How things stand.** How long ago he spoke, whether another voice is talking, a game in front.
- **How you say it.** People speak to a machine louder and more evenly than to a friend. He learns
  how you do it from your sentences that held his name, and which language you keep for him.

**While he speaks.** Talk near the microphone no longer ends his answer. He falls silent within a
twentieth of a second and listens. If it was for him (his name, an order, a question, or anything
that sounds meant for him while no call or game is on), he stops and does it. If it was not, he
goes on from his last pause. "Hold on" keeps him quiet, and "go on" has him finish.

**His name.** It may stand in front, in the middle or at the end, with or without a comma: "Jay my
headphones are empty", "Show me where my keyboard is Jay". Of several sentences only the one with
his name is his ("He gets it wrong again. Jay, close yourself.").

**A remark behind an order.** "Turn the music down, it's too loud", "stop the timer, the pizza is
ready", "halt die Klappe, du nervst": he does what stands first, with or without a pause; the rest is
no part of it. That you go to bed or have a call to take he still understands as well ("turn off the
lights, I'm going to bed"). What belongs to the order stays with it: "lock the PC when I'm gone".

**In the middle of talk or song.** While you talk with somebody or sing he listens along for his name.
"… and then we drove home, Jay, pause, because the car …": a second or two after it he has read that
one moment by itself, does what you asked and leaves out the rest, before and behind. "Jay, pause. What
did you say?" pauses and answers nothing: that was for the other person. What goes on for him still
does ("Jay, pause and tell me a joke"), and a plain "Jay, pause" or "Jay, next song" is done the moment
it is said, however soon you go on talking. Two calls in one long sentence are both his. Talk about
somebody called Jay is no call ("I told Jay to pause the game", "if Jay calls"). As the recogniser
often writes such an order as a report ("Jay paused the music"), one like that counts too, but only for
light things such as music and volume; whatever needs more care he does only for a plain order. He does
not listen along while the listening lock is on, over his own voice, or under another name than Jay.

**In a loud room.** Loud music and other people's talk no longer cover you. While the room is loud he
tells by a second, cleared sound whether you speak and whether you said his name. The words he reads from
the sound as it was; where those lead nowhere he takes the music away and reads them once more. Where
others talk he follows your voice alone: so he knows where your sentence begins and where it ends, and
reads only what you said, a question as well as an order; “Next song, Jay.” in the middle of a talk counts
as “Jay, next song.” does. What you asked is answered at once when it is somebody else who talks on, not
when the talk is over. He knows your voice from the orders you gave him (the clips he keeps on this PC;
without one he hears as before). For all this he fetches three files once, by himself, the first time he
needs them (92 MB). Beside a game he does without them: the processor is the game's then. On the phone's
page the end of your sentence is found in a loud room too, and “Hands-free” hears you there.

The voice lock listens to the moment you said it in, not to all that was said around it, and where music
or other people lay over you it takes them away and asks a little less of your voice than in a quiet room.
Tried with some ninety strangers' voices, alone, under music and among others' talk: none of a thousand
stretches passed for the owner's. Only a pause, a stop, the next song and the volume he takes there from a
voice that is no more than a little like yours.

Your guests may give him orders for a while: “My friends can talk to you tonight”, “Guest mode until
midnight”, “Listen to my friends for two hours” (ten minutes where you name no time). “Stop listening to my
friends” ends it. While a Discord call is on, “my friends” are those in the call.

What to expect: a little louder than the music, or than the people around you, you get two orders of three
through at least, and nearly all when you speak clearly. Where either is as loud as you are it is nearly
every second one; it used to be one in twenty-five. With music and guests at once you must be clearly
louder than both. What is louder than you are still drowns you: then come nearer to a microphone, or
speak up.

On 153 invented sentences in English and German, 80 of them meant for somebody else
(`tests/fixtures/addressee.json`), he is right nine times out of ten. `jai.log` says for every sentence what
tipped the scales (`[ADDRESSEE]`).

## How he behaves

Like the butler of the films, he speaks up only when it matters and steps back otherwise.

- **Warns once, then obeys.** Before a delete or an overwrite he says what it costs in one line
  and asks. "Yes", the same order again or "do it anyway" / "trotzdem" does it, with no second
  warning. A shutdown or restart first names a running build, install, download or unsaved window.
- **No lessons.** He says how things are, never which words you should say. Where a next step
  helps he asks ("Shall I start watching?"), and a plain "yes" does it. Only when you ask "how do I
  mute Discord?" does he answer with the order itself.
- **One gate for what he says on his own.** Guardian warnings, butler cards and dry lines stay
  quiet in a game, a call, a focus session, over a full-screen app, at night, while you talk and
  while the desktop says "do not disturb".
  Minor faults are a card only, major ones are said when you are idle, critical ones at once.
  What was held comes later as one line.
- **Quiet hours and the late hour.** Settings, Presence: quiet hours (22–07 by default) and the
  late-night remark (off, 1, 2 or 3 am). "Quiet mode on" / "quiet mode off" is night mode by hand.
- **Call mode** (Settings, Notices): while Discord, Zoom, Teams or a browser meeting records from
  the microphone he says nothing unasked; in any call his own load steps back (the Workshop
  pauses, speech recognition runs at normal priority on four threads, and what of his windows you
  are not using draws at most 30 frames a second). He never changes another program's volume by
  himself. Linux reads
  PipeWire's recording streams through `pactl`, Windows the capture sessions.
- **Am I muted in Discord?** He asks Discord and tells you. "Mute me in Discord for two minutes" ends
  by itself.
- **Mute or deafen me in Discord.** "Mute me in Discord" and "deafen me in Discord" ("schalte mich
  in Discord stumm", "mach mich in Discord taub") press Discord's own mute and deafen, once he is
  [linked to Discord](#discords-own-mute-and-deafen); "unmute me" and "undeafen me" take it back.
  In another program ("mute me in the game") he mutes what it records and nothing else: its own
  mute button does not change, and the mute ends with the call. He still hears you either way.
  "Mute my mic" without a place is his own ear: he stops listening.
- **Shut up.** "Shut up" and "be quiet" cut his voice, whoever says it. Your music plays on. Only music
  he put on himself ends, when you say it while he is silent. For the next five minutes he keeps his
  own remarks to himself; reminders, timers and alarms still speak.
- **Up for a moment.** "I'm going to the toilet" or "I'm gonna eat something": a video waits for
  you, your music plays on. "I'm back" starts the video again.
- **Welcome back.** After five minutes or more away he gives one line of what changed meanwhile,
  and nothing when nothing did. "Go on" / "weiter" resumes a reply you cut off.
- **Fewer Sirs.** A reply no longer ends with Sir when one of the last two did.
- **Feelings you can hear.** Before he answers in his own words he picks the feeling he says it
  with (calm, warm, cheerful, excited, amused, concerned, serious or sorry): his voice takes its
  pace, pitch, strength and pauses, and the word itself is never heard (`jai.log` names it:
  `[VOICE] He says it warm`). He talks like a person: glad or sorry for you when you tell him
  about your day, with no praise for the question, no eager yes and no offer of further help.
- **A voice that rises and falls.** The feeling is set inside the voice model, not on the
  finished sound: Kokoro's graph is cut into three stages when it loads (`onnx_cut`: how long
  each sound lasts; the pitch and the energy over those lengths; the sound), and between them
  `prosody` sets his pitch, how wide his melody swings, his pauses at commas and a share of a
  livelier or a calmer speaker's manner, so the colour of his voice stays his own. In a sentence
  of more than three words he leans on its strong word ("absolutely", "never", "only", "sofort"):
  about a fifth longer, a rise on its stressed vowel and 2.5 dB louder. English and German alike,
  nothing new to download, no later first word. `jai.log` says `in three stages` when the model
  was cut; another export of it (v0.19) speaks in one piece with its own melody.
  `cargo test --release mood_samples -- --ignored` writes every feeling beside the same line
  said calmly into `target/voice-samples/`.
- **A speaker's rhythm.** Kokoro leaves the same 50 ms after every word, which is what sounds read
  out: 12 % of all his speaking time. `prosody` times the words as people do. Between two words of
  one phrase there is no pause; a phrase ends before a light word ("and", "with", "the") once
  enough has been said, and there he lingers on the last word and leaves a short gap; light words
  go by quickly, the others keep their time; a short line is said more calmly, a long one faster,
  and the pause after a sentence grows with the sentence. The model also ends every sentence on
  half a second in which its last sound is no longer heard: that sound takes 0.2 s at most, so
  that he goes on after 0.3 to 0.5 s, not 0.8. He is a seventh quicker for it, and Whisper
  understood him as well as before in English and German. He never puts in a "hm" or a stutter:
  every sound the sentence has is said once.
- **German in his own voice.** German sentences, and German words inside English ones, are said
  by the same model in the same voice, in the sounds it says well: the r with the tip of the
  tongue, a glide after a vowel ("für"), a clear "-e" and an open "-er", so that "bitte" and
  "bitter" stay apart. Whisper, reading twelve German sentences back, got one word in nine
  wrong before and one in a hundred now. "Sir" stays the English word in a German sentence.
- **Other languages.** A whole sentence in French, Spanish, Italian, Portuguese or Dutch is read
  by that language's eSpeak voice and said in his own voice ("Bonjour, Sir. Le dîner sera prêt.").
  A sentence counts as one of them when it holds two of the language's commonest words and no
  English one. When your request names the language ("say thank you in Spanish", "was heißt
  danke auf Italienisch"), single words of the reply and what stands in quotation marks are said
  in it too. A language he is to learn is one row in `phonemizer::TONGUES` (eSpeak's voice, its
  names, its commonest words); these five are in because Whisper understood them in his voice
  (Spanish, Italian, Portuguese: every word; French one in twenty-three wrong, Dutch one in
  twelve), and Polish, Swedish and Turkish are not (one in four and worse). A time or a sum
  inside such a sentence is still said in English.
- **Accents.** "Speak with an American accent", "speak with a Scottish accent", "drop the
  accent" (German: "sprich mit amerikanischem Akzent"): his English is read by eSpeak's voice for
  that accent, in the same voice. It is kept (`voice_accent` in the settings file) until you
  change it; German and the other languages are not touched.

He stays light: the language engine runs with flash attention and an 8-bit cache
(`-fa on -ctk q8_0 -ctv q8_0 -b 512 -ub 256`), the router answers greedily under a grammar that
holds it to the tools it was shown, the speaker and sound recognisers free their memory after ten
idle minutes, and a window nobody watches draws 2 frames a second. At rest he draws 60 frames a
second at most, on a 180 Hz screen in every third refresh, and next to nothing where your windows
cover him: there only the small orb moves, while he talks. Measured with the microphone off on a
desktop of three screens (180, 75 and 60 Hz) that is 14 % of one processor core instead of 82 %
and 20 watts on the graphics card instead of 40, and 4 % of a core and an idle card behind
windows. Memory that a busy minute had taken goes back to the system after a minute's rest. After
half an hour without a word to him he gives the graphics card back. His small ear and his voice stay
in memory while there is plenty (8 GB free as he goes to rest, never less than 4, and never less than 5
beside a game), so that his first answer waits for nothing.

On GeForce RTX 30 cards Whisper uses flash attention automatically for spoken requests.
It keeps the same model, languages and audio window. If initialization fails, it retries
with standard attention. The separate lyric timing engine keeps its original alignment.
Version 33 of the settings file turns the previous default `whisper_flash_attn: false`
into automatic selection. Set that key to `false` after the update to force standard
attention, or `true` to opt in on another device. Remove the key to choose automatically.
In games the covered board also steps back while J.A.I. speaks. A visible desktop on a
second monitor keeps its normal speaking animation. "What game am I playing?" and
"How long has this game been running?" give the name and the time since J.A.I. detected
it, even if he started after the game. "How long have I played today?" and "How long
have I played this week?" still give totals across games. "Open that game I played yesterday" and "start my last game" start it again. "How long did I play Minecraft
this week?", "how long have I played GTA?" and "when did I last play GTA?" ask for one of them.
Both answer for days that are over as well ("yesterday", "on Monday", "last month"), and so does the
screen time: "how long was I on the PC yesterday?", "which program did I use most this week?", "how
long did I use Discord last week?". He keeps all of it by the day, on this PC.
"Tell me when I've played for an hour" ("sag mir Bescheid, wenn ich eine Stunde gespielt habe") counts the
game you're in, "limit me to two hours of gaming today" ("… a day") all games together. He says it once when
the time is reached and closes nothing; "remove the gaming limit" ends it.

"Play Minecraft", "let's play GTA 5", "I want to play Roblox", "lass uns Minecraft spielen":
he starts one of your games by a name that can mean nothing else (all of it, two words of it or
its initials); "play Thunder" stays a song, and a playlist called like the game is played. "Quit
the game", "close GTA 5", "beende das Spiel" asks the running game to close and gives it ten
seconds to save.

"How do I craft a hopper in Minecraft?", "wie crafte ich einen Trichter?": he reads your own installed game, the
profile you played last with the recipes of its mods (`mc_craft.rs`), says what it takes and opens a window with
the crafting table as it lies there, in the game's own pictures. "What do I need for 64 hoppers?", "for two stacks
of rails?" works out the amounts, and what they are from scratch, down to logs and ingots; "how many iron ingots do
I need for 10 pistons?" only that one. "What can I craft with copper?" lists what a thing is good for, "what
enchantments can I put on a bow?", "what's the max level of sharpness?" and "does mending go with infinity?" are
read from the game, too. What isn't crafted he says as it is: smelted, cut, pressed by a mod's machine, or only
to be found. Item names are understood in English and German, also by a part of them ("comparator").

The game's sums need no look into it (`mc_sums.rs`): "nether coordinates for 800 and minus 1200" and back, "how many
stacks is 1000?", "how many chests do I need for 5000 blocks?", "what's the best Y level for diamonds?", "how do I brew
a potion of strength?". So is what a player asks again and again: "how do I beat the Ender Dragon?", "where do I find
an ancient city?", "how do I tame a cat?", "how do I cure a zombie villager?". While Minecraft runs you can leave its name out. Nothing is downloaded, the running game is
not touched, and the book is forgotten ten minutes after the last question.

"What mods do I have?", "which Minecraft version am I playing?", "what does the mod Jade do?": he reads the `mods`
folder of the profile you played last, each mod's own words about itself out of its archive (`mc_mods.rs`). "Are my
mods up to date?" asks Modrinth with the files' checksums, as its own app does, and "update my mods" brings the newer
ones in; a finished version is only ever replaced by a finished one. "Install the mod JEI in Minecraft" finds it for
your version and loader, together with what it needs; "is there a mod for a minimap?" tells the best known ones and
offers the first you haven't got. Before anything goes in or out he names it, its maker and its size
and asks; a file goes in only when its checksum is the one Modrinth published. "Turn off the mod Jade" renames its file,
as the launchers do. What was replaced or taken out is kept for the last three times, and "undo that" or "put my old
mods back" brings it back. A running game loads the change at its next start.

The microphone wakes the listener as each block of sound arrives. He still checks every
32 ms frame for speech. He loads the three stages of his voice one at a time. What he says
more than once is kept in `models/jai_phrases.cache` as finished sound (up to 64 MB, the
sentences of up to fourteen words said last), so a common answer begins without a wait.
Updates reuse the file while the speech code, model and voice are unchanged. It holds
sound and a number for each sentence, never the words themselves.

## Private voice

For J.A.I.'s own voice, choose a clear WAV of a single speaker you have permission to use.
Use four to ten seconds of English speech without music for the first sample. Close J.A.I.,
then run `jai --voice-import "/absolute/path/voice.wav"` from his folder. On Windows use
`JAI.exe --voice-import "C:\Recordings\voice.wav"`. Repeat the flag on the same command
for up to 23 more examples of one to ten seconds each from that speaker.

Only the import fetches the extra models (about 562 MB) and verifies their checksums.
The reference stays on the PC. Keep the resulting `models/private_voice` folder private.
Start him again and try “What time is it?” with J.A.I.'s own voice selected. Moving
`profile.json` out of that folder and restarting restores the built-in voice.

English replies use [Chatterbox Nano](https://huggingface.co/ResembleAI/chatterbox-nano)
([Q4 ONNX](https://huggingface.co/Masterx/chatterbox-nano)). The same profile speaks short answers,
numbers, timer alerts and longer replies. He splits long lines at natural pauses and reads
the parts together. Your sample is read once, when he starts; a new sentence then begins about
0.7 seconds after its words are known (on an eight-core processor). A slower night reply keeps
the same speaker. If synthesis fails, a matching recording can stand in for that reply. He never
saves that fallback in his common phrase cache.

Other languages, mixed-language lines, special accents and text or speeds outside the English
model's limits use [OpenVoice V2](https://github.com/myshell-ai/OpenVoice)
([ONNX](https://huggingface.co/moonbox-dev/OpenVoiceV2-ONNX)) with the built-in speech engine.
The private voice keeps its pitch and plays without simulated room reflections. To soften
the treble and let quiet syllables fade more naturally, close J.A.I. and set the top-level
`"mix"` field in `models/private_voice/profile.json` to `"natural"`. Restart him to hear it.
`"bright"` reduces lingering room sound more strongly and brings consonants forward.
Profiles without this field keep the bright mix. The setting applies to short replies,
longer passages and other languages.
Delivery and pronunciation can vary on new sentences. If a model fails, the built-in voice
can still speak. Choosing a different named voice also bypasses this profile.

## The look

Everything he shows is light drawn on black glass: white structure, and one colour for what is
live, selected or measured. The canvas is always black; the colour is the theme.

- **Themes.** Seventeen ready-made ones: Stark Gold (his yellow, the default), Mono (black and
  white), Arc Reactor, Hot Rod, Gamma, Vibranium, Neon Rose, Ember, Dusk, Aurora, Nebula and Viper,
  and in greys Graphite, Gunmetal, Black Gold, White Gold and War Machine. "Next theme" goes through
  them, "what themes do you have?" shows them. "Wear the colours of the song" takes his light from
  the cover of whatever plays, song after song. "Switch to the arc
  reactor theme", "make the interface red" (a colour that names a theme is that theme, any other colour
  becomes a light of its own), "make the interface darker" (Graphite) and "a bit lighter" after it
  (Mono). On its own, "a bit darker" or "brighter" means your screens. "Create a
  new theme" opens the Theme Studio; "save this theme as …" and "load my … theme" keep and bring
  back his own.
- **Two cores.** The simple one is an instrument of rings whose scale is the clock; the complex
  one is his mind, a globe cut open: the veils of his voice at the heart, round them the circuits
  of his language, the plates of his tools and the grain of his memory, each shell lit while that
  part of him works, and the day as a ring outside.
  "Switch to the complex core", "use the simple core", "make the orb bigger", "set the orb size
  to 150 percent". While he thinks, the simple core turns side on as ROSE's does: its rings
  stand as ellipses on one axis, the orbits come forward in white and the clock falls back, a
  white gimbal swings on the hinge across the band and the axis lights up as a streak; done, he
  turns back to face you and the rings slide together. Each time he starts to think he takes one
  of four ways at random: side on, bowed over a level hinge, turning round like a gyroscope, or
  slanted with the gimbal turning right over. When he speaks, the rings draw in and a bright
  line unfolds across the centre. Finer lines follow different pitches in his voice. They
  use your selected theme on the board and in the corner, then settle as his voice fades.
  A fullscreen game keeps its screen clear. The corner animation moves to a second
  display if one is available. On a single display it pauses until you leave fullscreen.
  His icon is that core with "J.A.I." in its
  middle; on the taskbar and in the tray it is a white "J" in its rings. It takes the colours of
  his theme: his windows, the taskbar, the tray, the start menu's entry (on KDE its button too,
  when that shows his icon) and the phone page change with it. On Linux he writes it to
  `~/.local/share/icons/hicolor/256x256/apps/jaios.png` and tells KDE to read it again; on
  Windows his shortcuts name a picture file beside the program, whose own icon stays yellow.
- **His core, his brain.** "Show me your core" opens the core view; its keys MIND, BRAIN, FILES and
  RINGS, or a sentence, choose what it shows. "Show me your brain" ("zeig mir dein Gehirn"): his
  real source files in a human brain, each in the lobe that does the same work (the frontal lobe
  thinks, decides and speaks, the temporal lobe hears, understands and remembers, the cerebellum
  keeps time …), the lobes at work lit and their files named. "Show your core as dots" is the same
  files as a galaxy: an arm for each lobe, and what he uses most nearest the middle. Drag to turn
  it, the wheel zooms, and pointing at a light names the file.
- **Windows.** Everything he opens is a window of Windows itself, never a block on the board
  behind your icons. A new window opens in the middle of your main monitor, or of the monitor you
  clicked on in J.A.I. to open it (a game's monitor never), in front of the others and never
  larger than that monitor; a report's cards come up there together. His
  windows standing in its way glide aside to the nearest free spot, on another monitor when
  theirs is full, else to where they cover least ("overlap the windows" leaves them where they
  are); nothing lines up until you
  say "tidy the windows". A line ties each window to the core, and its header wears its number
  among the open ones, its title and a lamp for what it is doing. Every one of them is sized by
  hand at its edges and corners, and a view opens at the size you last gave it. The system
  column, the history and the camera come up where you last dragged them; a place he himself
  put or pushed a window to is never remembered.
- **Room for what he shows.** A new window opens in front of a maximised app. The app
  stays maximised where you put it. “Show me your brain” is the one exception because it
  uncovers the desktop itself. Ordinary windows in the way glide to the nearest free spot on
  their monitor or another screen. If there is no room, J.A.I. minimises them.
  When you close what he showed, by hand or by voice,
  each goes back to where it stood, also as he quits; one you moved, sized, minimised or
  closed yourself meanwhile stays as you left it. A window that fills its screen (a game, a
  film) is left alone and nothing is put on its monitor, and other programs' windows move only
  for what you asked for or clicked in the last two minutes: a card that comes up by itself
  moves none. "Overlap the windows", or Windows may overlap in his settings, turns it off.
- **His extra windows** take the HUD's theme unless told otherwise: "make that window red",
  "make that window arc reactor", "make that window transparent", "pin that window". With the
  mouse over it, its title row shows LOOK and X: LOOK opens its theme, opacity, text size and
  "on top" in a row under the title.
- **The desktop in his colours** (KDE Plasma). Plasma's whole colour scheme follows his theme:
  panels, menus, window frames, buttons and the selection. He writes a scheme called JAI from
  the theme's colours (`~/.local/share/color-schemes/JAI.colors`) and puts it on with Plasma's
  own `plasma-apply-colorscheme`, again whenever his theme changes: at once, with KWin's blend
  and no hold before it. Once the tool has written the colours he tells KDE's and GTK's
  programs himself (the tool's own notice comes before its colours do, and a program that
  read at once kept the theme before). A Plasma style that brings colours of
  its own (a `colors` file in its folder) keeps them, as does a window decoration drawn from
  fixed pictures: such a taskbar or frame follows no colour scheme, his neither. "Give Plasma
  its own colours back" (or the switch "Desktop in his colours" under LOOK in his settings)
  brings back the scheme and the accent you had; "make Plasma follow your theme" switches it on
  again. On Windows the system's colours are not his to set, and he says so.
- **What steps back.** "Calm mode" lets the readouts at the top and bottom step back until the
  mouse comes near; "show everything" brings them back. "Close the chat" and "show the chat"
  take the conversation block above the bottom strip away and bring it back: "the chat" is
  never the chat application. "Hide everything" is about the desktop (it minimises every
  window, as "minimize everything" does), or about the Earth's layers while the Earth is open.
- **Settings.** "Open settings" is one panel with a search field. Every setting has a row there
  with a line that says what it does: the theme, the core and its size, text size, zoom,
  opacity, the window's size, and every switch. "Your voice settings" or "music settings" opens
  it searched for that word; "WiFi settings", "keyboard settings", "notification settings" and
  the like open that page of Plasma's or Windows' own settings.

## Screens

He is your desktop's background, always and on every PC, from the first start: the board stands
behind your icons, across every monitor or on the first one alone ("use all monitors", "stop
spanning", "toggle span mode", the SCREENS menu). He has no window of his own to hide, minimise
or move, and says so when asked. Across several monitors the HUD proper (header, console,
emblem) stays on the primary one; the others are room for windows, each of which stands whole
on one monitor. The emblem rests in the middle of that screen; it leaves it for a report on the
board, or when told to "move out of the way" (until "come back"); "move yourself to monitor 2"
and the SCREENS menu's MOVE HERE send it to another monitor. Should the desktop not take him
(Explorer still starting), he lies under every other window and asks it again every half minute.

Spoken to while a window covers his emblem, his orb comes out to a corner of the monitor you are
using and glides back when you are done. "Orb mode" keeps his orb floating in front of your work
at its corner (drag it anywhere; the mouse wheel resizes it), "mini mode" a slim strip along the
top. A double click on an orb, or BOARD on the strip, shows the desktop.

Your own pictures and videos can lie on his black: a picture (PNG, JPEG, WebP), an H.264 MP4
(silent unless you ask for its sound) or a folder of pictures as a slideshow, for every monitor
or for one ("set my background to D:\Pictures\sunset.png", "use my Pictures folder as a
slideshow on monitor 2", "change the slideshow every 2 minutes", "background video with sound",
"remove my background picture"; the same in the Background window, "open the background window",
with FILE, FOLDER or NONE for each monitor, and in the SCREENS settings). Behind the board they are
dimmed so the board reads; as the whole background ("fill the whole background") the board
fades out and comes back when you speak to him or say "show the board". A game in front, a
locked PC or a window covering the whole monitor pauses them.

His black can also let your own wallpaper through, Wallpaper Engine's too: "make your background
transparent" ("mach deinen Hintergrund durchsichtig"), "make your background solid again", or
the Opacity row in the settings (anything under 100). On Windows the black is then gone
altogether, never half, and his core is drawn sharp without its glow, so no dark seam rims it;
on Linux (KDE Plasma) it fades as far as the Opacity says. The display finish's grain stays off
meanwhile. Wallpaper Engine unloads its wallpaper when less than a fifth of the graphics card is
free, so while his black is see-through and he has been quiet for two minutes his models leave
the card for it (the first answer after that takes longer while they load again).

"Make Discord full screen" is about Discord, "full screen" alone about the window in front, and
neither ever about him; "move Discord to another monitor" takes it to the next one. "Show the news on my second
monitor", "count down to New Year on the other screen" and "show Discord on the left monitor" open it right there. A window he
opens or moves goes where it covers none of the others (on a full monitor, where it covers the
least), and a moved one slides there quickly instead of jumping.

More of your windows by word (your programs' windows, not his own):

| Say | What happens |
|---|---|
| "Move Discord to the top", "put Firefox in the bottom half" | It takes that half of its monitor, as "to the left" and "to the right" do. |
| "Put Discord in the top right corner", "schieb Firefox nach oben links" | It takes that quarter of its monitor. Two at once work as well: "put Firefox in the top left corner and Discord in the bottom right corner". |
| "Swap my monitors", "swap monitors one and three" | Everything on the one goes to the other, and back. With three monitors he asks which two. |
| "Move this window a bit to the left", "nudge Discord up a bit" | It glides a little that way and stays on its monitor. |
| "Make this window half as big", "make Discord twice as big", "make the browser wider" (narrower, taller, flatter) | It takes that size about its middle. |
| "Keep Discord on top", "stop keeping Discord on top" | It stays above your other windows until you say so. A game in true fullscreen still covers it. |
| "Put Discord in the background" | It is minimised. |
| "Move everything to the left monitor", "bring everything over here" | Every window that is up goes there; minimised and full-screen ones stay as they are. |
| "Swap Discord and the browser" | Each takes the other's place and size. |
| "Put Discord next to the browser", "split the screen between Discord and Firefox" | The two share the monitor the browser is on (or the first one you name), half and half. One on another monitor is fetched. |
| "Minimise everything except Discord" ("except Discord and Spotify"), "hide all my other windows" | Only that program, or the window in front, stays up. |
| "Put the browser on the left monitor and Discord on the right one" | Two orders, one sentence. |
| "Back to the game", "hide the game", "make the game full screen" | The game that runs, whatever it is called. |
| "What's open?", "what's open on the left monitor?" | Your programs by name, then what he shows himself. |
| "Restart Discord", "restart it", "close it and open it again" | Closed politely and started anew; if it asks whether to save, he waits for you. |
| "Undo that" | The windows go back to where they stood, for ten minutes. |

"Take a screenshot" ("mach einen Screenshot") keeps a picture of the monitor you are using in
Pictures/Screenshots; add "of this window", "of my second monitor" or "of everything", and "and copy it" puts it into
the clipboard, ready for a chat ("copy the last screenshot" does too). His own
windows are in it on Linux; Windows leaves them out.

### Recording the screen

“Record my screen” (“nimm meinen Bildschirm auf”) makes a film of the monitor you are using, with
everything the PC plays. “Record this window” or “record Discord” films one window, “record the left
monitor” that monitor. “With my microphone” puts your voice on it, “without sound” leaves the PC's
out. He begins when he has said so, so his own “Recording, Sir” is not on it, and the board reads
RECORDING until it ends.

- **“Stop recording”** saves it, **“discard the recording”** does not. “Record my screen for two
  minutes” or “until six” ends by itself, and “record the game when I open Minecraft” is a rule like
  any other.
- **“Play the recording”** opens the last one, **“where are my recordings?”** the folder,
  `Videos/JAI_Recordings`. **“Delete the last recording”** puts it into the trash, once you have said
  yes. A recording cannot be paused.
- He ends it himself when the window is closed or the drive has less than 1.5 GB left. In a call he
  says that the others will be on it.

The film is an MP4 (H.264 and AAC) with up to 60 pictures a second. It is whole at every moment: if
the PC goes off in the middle, only its last seconds are missing. On KDE the picture is KWin's own
screen cast, and the graphics card encodes it (NVIDIA, AMD or Intel); without such a card the processor
does, at 30 pictures a second. On Windows ffmpeg films 30 pictures a second, and a game that owns the
whole screen may come out black; that part is only compiled so far, never tried on a Windows PC.

With an NVIDIA card on KDE the picture of a whole monitor stays on the card on its way from KWin to the
encoder, which takes about a third of the processor's work it took before. Where the card refuses that,
he copies the picture as he did, and the film goes on.

#### “Clip that”

“Turn on instant replay” (“schalte die Sofortwiederholung ein”) keeps the last minute of the monitor you
use in memory, with everything the PC plays. **“Clip that”**, or “clip the last thirty seconds”, writes it
to `Videos/JAI_Clips` in its own folder, as a film with sound and the transcript of what you and he said.
Nothing touches the drive before that, and “turn off instant replay” forgets what was kept. “Set instant
replay to two minutes” says how far back it goes, 10 seconds to 5 minutes; the Integrations window has it
as a setting, too. Your microphone is not on it.

**“Save my highlights automatically”** (“clip it whenever I scream”, “speicher meine Highlights
automatisch”) lets him clip by himself: while a game runs he listens for laughing, shouting and cheering,
from you and from friends in your call, and saves the last half minute, six seconds after the moment. He says
nothing about it, saves at most one a minute and fifteen a game, and stops with “turn off highlights”. It is
off until you want it. The clips have the PC's sound, so friends in your call are heard in them: tell them.
“Delete my highlights” puts them all into the bin after your yes, except those you gave a name.

**“Make a video of today's clips”** (“make a highlight reel of yesterday”, “füg die Clips von heute zusammen”)
joins them to one film, oldest first, in seconds and without a loss; “make it small enough for Discord” is for
that film then.

**“Show my clips”** (“which clips did I make today?”, “zeig mir meine Clips”) opens a window with a picture of
each, the newest first: a click chooses one, two clicks play it, and the keys play it, copy it for Discord,
make a GIF of it, shorten it, rename it or put it into the bin. While it is open, “this clip” is the chosen one.

**“Trim the last clip to 20 seconds”** keeps its last twenty, **“cut the first ten seconds off the clip”** and
“cut the last five seconds off the clip” the rest. The part is a clip of its own; the whole one stays.
**“Make a GIF of the last clip”** (“of the last ten seconds”, “mach ein GIF aus dem letzten Clip”) puts its last
eight seconds on the clipboard as a GIF of at most ten megabytes.

**“Rename the last clip to best goal”** gives its folder that name, and **“how many clips do I have?”** counts
them and tells what they take.

**“Play the last clip”**, **“where are my clips?”** and **“delete the last clip”** do for clips what they do
for recordings, and “is instant replay on?” tells you.

**“Make the clip small enough for Discord”** writes the last clip once more with less than ten megabytes
and puts it on your clipboard, to be pasted into the chat; **“clip that for Discord”** does both at once.
He keeps the picture as large as the megabytes carry: a minute at 1280×720, ten seconds at 1920×1080 with
60 pictures a second. “For WhatsApp” is 16 megabytes, and “shrink the clip to 25 megabytes” is what you
say. **“Cut the clip to the last ten seconds”** keeps only those, and “copy the last clip” copies it as it
is. All of it goes for screen recordings, too: “make the recording small enough for Discord”. The clip
itself stays, and he sends nothing to anybody. (It needs ffmpeg.)

- It is off until you want it. When you ask for a clip while it is off, he asks whether to keep your
  screen from now on.
- With an NVIDIA card on KDE it is a film of up to 60 pictures a second: the card encodes it, and it costs
  about a tenth of one processor core. Everywhere else he keeps up to five pictures a second without
  sound, so a game never pays for it.
- When the monitor goes off or KWin starts anew, he goes on by himself as soon as there is a picture.

### The light pen

“Let me draw on my screen”, “annotate my screen” or “give me the light pen” (“lass mich auf dem
Bildschirm zeichnen”) lays a sheet of nothing over the screen you are using, and you draw on it with
light. Whatever the screen shows goes on beneath it.

- **Draw** with the mouse, or with a pinch while [your hand steers the PC](#your-hand-on-the-pc).
  **Rest at the end** of a stroke for half a second and it is put right: a level or slanting line, an
  arrow (a line with a hook at its tip), a circle or an oval, a box, a triangle, a way with straight
  corners. Writing stays as you wrote it.
- **The right button** rubs out the stroke under it, **the wheel** makes the pen thicker or thinner.
  Ctrl+Z or Backspace takes a step back, Del clears, Esc puts the pen away. The strip at the top has
  six colours and the same as keys. By word: “draw in red”, “a thicker pen”, “undo the last stroke”,
  “clear the drawing”, “stop drawing”.
- **“Keep the drawing”** leaves it over your windows while you work on; clicks go through it. “Let me
  draw on my screen” takes it up again, “clear the drawing” ends it.
- **“Save the drawing”** puts a picture of the screen with your screenshots.
- A drawing that went with the pen is back when you open the pen again and take one step back.

On Windows a see-through window lets every click through, so there you draw on a photograph of the
screen, and only a kept drawing lies over the living one.

JAI starts with an empty HUD. "Open that widget again next time" keeps one for the next
start; "bring back my windows" reopens what was open last, also after a restart. After a new version has
restarted him his windows come back by themselves, where they stood, unless a game or a film fills the screen. A list of yours leaves the
panel too, but stays yours until you remove it: he reads it, ticks things off and sends it as before, and it is back on the
panel once you put something on it.

## Panels

Three panels open by voice, each in a window of its own, and close with "close the radar",
"close the disk map", "close the globe":

- **Network radar**: "check the network", "who's on my wifi?", "scan my network again" sweep
  the local network and place every device that answers; "is my network secure?" looks over
  what the sweep found and says what stands out.
- **Disk map**: "what is taking up space?" maps the system drive as a treemap, "map my D drive"
  another drive or folder; clicking a box goes into it, a right-click, BACK, the breadcrumb or
  "go up a folder" comes back out, and when the reading is done JAI says in two sentences
  what fills it.
- **Earth**: "show me the earth" opens the globe, "switch to satellite view" and "go back to
  the hologram" change its face, "fly to Tokyo" turns it and goes down until the town is in
  view to its outline (a small town from lower than a large one). On it: "were there any earthquakes
  near Tokyo recently?", "show me the flights over New York", "show me the storms", "show me
  the fires", "where is the space station?", and "hide the flights" takes a layer off. The
  globe fetches public data while it is open (NASA GIBS imagery, USGS and EONET events, the
  ISS position, OpenSky flights). Place names and borders show on both faces (Esri). From a
  town's outline down, the hologram draws its streets by rank, its rails, rivers and lakes,
  and the streets' names along them (OpenFreeMap; the names go with "hide the labels"). Down at
  street level the houses of any town in the world that is on OpenStreetMap rise on the map
  as holograms, traced on the ground and raised in a wave from the middle of the view, with
  their heights (estimated from a house's ground where the map gives none), a line for every
  storey, windows up close, a tower's height scale, hipped roofs on small houses (a guess: the
  map knows no roof shapes), their house numbers and the height of every tower (OpenFreeMap): "show me the houses of Musterstadt in 3D" flies there,
  "show me the buildings" goes down where the map is, "hide the buildings" takes them off.
  The wheel and "zoom in" come down to 30 m, a house filling the window (the satellite photo
  is sharp to about 250 m and drawn larger below; a house reaching over the camera steps
  aside). Near the ground the map leans back into 3D as Google Earth does: the 3D key, "switch to 3D"
  or "tilt the map", or a drag with the right mouse button (up and down tilts it, across turns
  it); "back to 2D" or the key again stands it straight down, north up. Zooming out keeps the
  angle, the globe included; while the map is turned a needle beside the keys points north, and
  a click on it turns north up. While the globe is up,
  "show me the Statue of Liberty", "zoom to the Empire State Building" or "fly me to the Golden
  Gate Bridge" flies to any landmark OpenStreetMap knows by name (its best-known one, before a
  town of the same name): a building or a square close up among the houses in 3D, the one asked
  for brightest, a tower from as far back as its top stands in view (up to ~450 m), a bridge or
  a mountain whole. "Show me my house" (or "my home", "mein Zuhause") flies to the home in the
  settings, "show me my school" to the school there, never to a place called that; a small house
  marks the home whenever the map is close enough. Of several towns of one name the one near the
  home is shown, else the biggest. "How far is Paris?" draws the great circle from the home with
  both ends named and its length halfway, and says it with the way it lies ("London is about 345
  kilometres north-west of Paris, Sir, as the crow flies"); "how far is it from Berlin to Tokyo?"
  measures between two places, "how far is that?" to the place on the map ("how far is it to
  Freiburg?" stays the road's: the distance and driving time from where you are); past 300 km
  he adds about how long a plane takes, as "how long is the flight to Tokyo?" asks. "Fly me from
  Berlin to Tokyo" (or "flieg von Berlin nach Rom") draws the route, flies over the start and
  then along it with a plane, saying its length and time in the air; a drag stops it. "What time is it in Tokyo?" flies there and reads the place's clock by its
  own time zone (Open-Meteo's; offline he says he can't reach it, never a guess from the
  longitude), and "what time is it there?" tells the time of the place on the map, as "what's
  the weather there?" (or "is it raining there?") tells its weather. "There" in an order of the
  Earth is never a town of that name: it is the place marked, else the far end of the line
  measured ("fly there"), and for the earthquakes, flights, buildings and mountains the area in
  view. "When does
  the sun set?" (or rise, today or tomorrow) is worked out offline for the home, with how long
  until then, and so is "when does it get dark?" (the sun six degrees below the horizon) and "is
  it still light outside?". With the Earth's window in front, the arrow keys move the map, plus and minus (or
  Page Up and Page Down) zoom, T tilts it into 3D and back, N turns north up and Home flies back
  out to the globe; the wheel zooms on the spot under the pointer. A right-click on the map opens
  its menu (FLY HERE, HOW FAR FROM HOME, LOCAL TIME, WEATHER, SAVE THIS PLACE); Shift +
  right-click marks the points of a path with its length beside the last, and Esc clears it. The
  field at the top, FIND A PLACE, flies to what is typed into it on Enter. "Remember this place as
  the cabin" (or "merk dir diesen Ort als Hütte") keeps the place on the map under that name in
  his memory database and pins it; it is then a place like any town ("show me the cabin", "how
  far is the cabin?"), "show my places" shows them all and "forget the cabin" takes one away.
  "Show the wind" ("zeig mir den Wind") draws the wind over the part of the Earth in view as
  streaks of light drifting with it, longer and brighter the stronger it blows; "show the
  temperatures" sets the temperature now across the view, warm in the accent, cold in the deep
  tone; "show the world clocks" the local time of sixteen big cities beside their dials, ticking.
  All three come from Open-Meteo (a grid for the view in one request once it rests, kept half an
  hour; the time zones for the day); "hide the wind" takes one off again. "What's the weather
  there tomorrow?", "what's the weather like this weekend in Rome?" or "wie wird das Wetter
  morgen in Tokio?" says the forecast of the days asked and sets the next three on a card beside
  the place (while the Earth is up; "what's the weather tomorrow?" names no place and stays the
  weather at home). A place found once is kept (`config/earth_cache/places.json`, the newest
  400), so the next time it flies at once and needs no network; the map loads the tiles around
  the view, and where a flight will end, ahead. With a photo up, "where was this photo taken?"
  ("wo wurde dieses Foto aufgenommen?") reads the position in its EXIF and flies the Earth there,
  a pin with the photo's name and the day it was taken; a photo without one is said as such.

"Open a few random windows" leaves the choice to him: he opens two to four of his own views
and says which ("open three random windows" opens three). Asked for his opinion he gives one,
in English unless the sentence itself asks for German.

An unclear "show me" is his to decide, and he says what he chose: "show me the moon" or "zeig
mir ein Herz" opens a 3D model, "show me waves" or "show me how a pendulum swings" a simulation,
"show me a sine wave" a plot, anything else a picture ("show me a volcano"); "draw a cat" gets a
picture too, and he says he can't draw. What is Sir's own (his calendar, a program, a window, a
place on the open globe) keeps its own order. Where no tool of his can do a thing, he says so and
asks "Shall I build a tool for it?"; a yes builds it in the Tool Forge.

An "open …" that finds no program is not the end of it: when one order of his own is close and
all it does is open or show something, he carries it out and says what he took it as ("open the
backgrounds window" opens the Background window). A program is still never started on a
guess.

The Simulation Lab works the physics out itself: a thrown ball, a pendulum and a double pendulum,
collisions, bouncing balls, a mass on a spring, orbits ("simulate the sun, the earth and a
comet", "zeig mir das Sonnensystem"), ripples ("show me ripples with a single slit"), standing
waves, the Doppler effect and a sonic boom, sound waves, light through a double slit ("simuliere
den Doppelspalt"), a formula as a curve or as a surface in 3D ("plot z = sin(x) * cos(y)"),
gradient descent and sorting. Its sliders answer by name ("set the speed to 200"), and "simulate
it again" or "plot it with 3 m" changes the one just shown. Beside a game a running simulation
slows to four frames a second. The orbits, the ripple tank and surfaces turn 3D and back ("can
you make it 3D?", "show the orbits in 3D", "back to 2D", "mach es 3D", or the 3D key in their
window): the orbits' plane leans back and sinks into the wells of their gravity, the tank stands
up as a relief of the water's height, and a surface made 2D is seen from straight above. The run
goes on through that, as through a pause; the other simulations are flat and say so.

Every window of his opens as in the films: a spark leaves his core and runs out along the
window's leader, a line draws out from where it lands, the frame unfolds from it, flickers once
as it locks and the content resolves; it leaves with an exit (it folds into a line), whether it
is opened or closed by voice, by its CLOSE key or by Esc. Asked for again while it is leaving,
it stays. On Windows all his windows wait for the screen's refresh together, once per refresh,
so dragging and scrolling run at the screen's full rate however many of them are open.

A pill at the top of the HUD says what he is doing: LISTENING, THINKING, SPEAKING, MUTED or
STANDBY. While Sir speaks, his voice shows as a ring of ticks round the emblem. Both can be
switched off in the VIEW menu. F1 (or M) mutes the microphone; the key hints at the bottom right
can be clicked.

"Open the hotkeys window" (or "change my mute key", "zeig mir die Tastenkürzel"; the settings
panel's HOTKEYS, the admin window's tile) lists his keys that work in every program and in games:
the microphone on and off (no key at first), his windows to the front (Ctrl+Alt+J), the console
(Ctrl+Alt+K) and waking him from standby (Alt+J). SET, then the new key, changes one (a letter,
digit or Space needs Ctrl or Alt; F1-F24, Pause and Scroll Lock may stand alone; a key another of
his has is refused; Esc gives up); CLEAR takes it away; a key another program holds shows TAKEN.
The microphone key sounds rising on and falling off (with the sound cues on). A scripted session
takes no key.

"Open your protocols" (or "make a new protocol"; the settings panel's PROTOCOLS, the admin
window's tile) shows everything that starts by itself in one list: your protocols (the built-in
ones too, yours to change), the rules said aloud ("when I clap twice, open Spotify") and his own
reactions to two claps and to knocking (MY OWN: switched there, and replaced by a rule or protocol
of yours on the same sound). The line on top makes one of a sentence, typed there or said aloud:
"when I clap twice and say party time, play my party playlist". One without a name finds its own.
On the form a protocol reads in steps. 01 STARTS WHEN, any one of its lines: a phrase you SAY
("wake up, daddy's home": a protocol's phrase wins over every other reading of it), a sound, a [camera event](#camera-protocols), a
WhatsApp message ("Mom messages me"), a program starting or closing, a time of day or a friend's
PC ("whenever Max plays Minecraft", "whenever Max's PC comes online") or your own ("the PC starts"), each added with its ADD
key; "engage the gaming protocol" always works. 02 ONLY IF, all of its lines: words you say right
after the start ("I say something" is any words), music playing or not, a game running or not, a
program open or closed, a call or none, a switch that is on or off ("party lyrics is on", "I'm muted"),
posture, headset state, a time of day, weekdays or the weekend. So one start does different
things: two claps play music, two claps and "party time" open your party. Of the protocols that
start sets off, the one that asks for most runs in place of the others; after a clap he waits two
seconds for the words (a message waits for none). Naming a protocol, its phrase and RUN NOW ask
for nothing. 03 THEN I DO, the orders as you would say them ("open the earth on Max's PC"
runs on that PC), or TELL ME. A toggle has 04 THE NEXT TIME as well, other orders for every
second time ("when I snap my fingers, open Spotify, the next time close Spotify"); where
one side starts music and the other stops it, what plays decides. "Play or pause the music"
is that switch in one order. They all start at once, the moment the protocol is engaged; only
a step "wait 10 seconds" ("warte 2 Minuten") holds back the steps after it, which then run even if
you speak meanwhile. A protocol set off while another one still runs comes right after it, and a phrase
two of them know belongs to the one you saved last. A line he does not understand is refused when you save, with the reason; RUN
NOW runs it; MAKE IT A PROTOCOL turns a rule said aloud into one. Every PC of the link tells the
main PC which game it runs. As a protocol starts he says one line, "Activating the Gaming Protocol,
Sir." (its switch under the steps leaves it out), and runs its orders without a word: only an order
that asks something ("what's the weather") is answered aloud, after the rest, and one that failed
is told afterwards.

Sounds start rules and protocols too: "when I clap twice, open Spotify", "when someone knocks,
tell me", "if the doorbell rings, pause the music", "wenn es klopft, sag mir Bescheid", "when
someone else talks, tell me". He hears two and three claps (soft ones too, at any pace), a finger
snap, knocking, the doorbell,
a phone, an alarm, a dog, breaking glass and whistling: the radar notices a sound and a small sound
model (CED-mini in `models\sound`, offline, optional) names it, so typing, music and applause are
no claps, breath and a pen on paper are no knock, and a key, a click of the mouse or a ticking clock
is no snap, however near it lies to the
snaps you taught him: the model must hear one, too. A cracked finger is duller than a snap and is
none either; if one slips through, "that
wasn't a snap" teaches him, and "learn how I crack my fingers" keeps five of yours. Someone else talking is your voice print saying it is not you (told at most once a
minute). "Tell me" as the order makes him say what happened. He listens for sounds only while
something waits for one; the protocol window's I HEAR line shows the last two he heard.

"Give me an overview of the most important news from Germany" (or "what's happening in France?",
"die wichtigsten Nachrichten aus Deutschland", "what's the news?" for your own country, by the
country code of the WhatsApp settings) opens a card with that country's headlines, word for word,
and reads them out ("continue reading" or "read the rest" goes on with any list he showed and did
not say to its end). In English: DW for Germany, the BBC for the UK, NPR for the US, the
Guardian's country page for the others; in German: the tagesschau's front page for Germany (its
own news first) and ORF for Austria, English headlines elsewhere. Nothing older than three days is
told; a country without a newsroom goes to the web search.

"What's going on in Berlin?", "news about VR headsets", "was gibt's Neues in Musterstadt?" ask for one
place or one thing: up to six headlines of the last days with the paper each stands in, found by Google
News (the words of what you ask about go there), on a card and read to the end. Where the English papers
have little on a town, the German ones' headlines stand on the card and he says so.

"Activate goon mode" opens a private window of your default browser (Edge InPrivate, Chrome,
Brave, Vivaldi or Chromium incognito, a Firefox private window). "Open youtube.com in a private
window" (or "… incognito", "… im privaten Fenster") opens that site in one.

"Explain what's on my screen" (and every other look at the screen) leaves his own windows out
of the capture, so he reads what is behind them; they stay on the monitor (Windows 10 2004 or
later). The HUD frosts over for a moment while he looks, and a card under the emblem names what
he saw ("VIDEO DETECTED", "ERROR DETECTED", "CODE DETECTED") with three quick actions.

He always sees the window you work in (`screen_sense`): after you type, click or scroll, he
compares a small grey thumbnail of it with the last one, and only when it changed does he read it
with OCR (Tesseract on Linux, Windows' own OCR on Windows), on a background thread at the lowest
priority. A question that points at it ("what do you think of this hook?", "what does this error
mean?", "fix this sentence", "was steht hier?") is answered at once from that read, and a look you
ask for is answered from it when the window still showed it a few seconds ago. Brackets close round
the window while he reads it, and the lines his answer is about are underlined on the screen for
eight seconds, each with its number, in a window over everything that takes no clicks. He never
reads a password manager or a private browser window, nor while a game runs, the screen is
locked, he is thinking or speaking, or you have been away for two minutes; only the newest
window's text is kept, in memory. "Stop watching my screen" ("hör auf meinen Bildschirm zu lesen")
switches it off, "watch my screen" on again; Settings has it under Presence.

A file dropped on the HUD becomes the file of the conversation: "summarize this file" or "what
is in this file?" are about it. The console shows which file is loaded.

## Volume

Every volume request is carried out on the Windows mixer without the language model: the
master volume, one app's own ("lower my browser's volume by 50 %", "Discord to 80 %"), "it" for
what was just changed, "mute everything except Discord", "make everything a bit quieter except the
music", and "make everything loud again",
which undoes his own changes. A level with a sign is always a step, never a level.

"Save this mix as gaming" keeps the master volume and every app's own level under that name
(`config/audio_mixes.json`); "load my gaming mix", or just "gaming mix", brings them back in one
go, and "undo that" takes all of it back. "Which mixes do I have?" and "delete the gaming mix"
do what they say.

Right after a change, for 30 seconds and until anything else is asked, short answers go on from
it: "more", "a bit more", "less", "too much", "the other way", "up a bit", "same for Firefox",
"and Discord too". "Make Discord loud again" puts back one app; "solo Discord" mutes the others.
"Make it quiet" and "make it loud" go to a level, never past it the wrong way; "it's very quiet"
is one step up on what was just changed.

"Mute Discord for 10 minutes" ends by itself (a mute or unmute in between takes the timer's job
away). "Turn the volume to 30 over ten minutes" and "fade Spotify to 20" go there bit by bit. "Fade out the music" takes five seconds in the background
("over ten minutes" as long as you say: at its end the player pauses and has its volume back), "fade it back in" returns to
where it was, "turn it down slowly" is a step taken the same way, and any volume change he asks
for meanwhile ends a fade. "Turn the music down by half" and "twice as loud" go by what it is now. "Make Firefox as loud as Discord" and "make Firefox quieter than
Discord" read the other app's level off the mixer. "Set all apps to 100 %" (or "every volume",
"all the volumes") sets their own levels and leaves the master alone; "my PC's volume" is the
master. Questions ("is the sound on?") only ever read. Which device plays is
not his to change: "switch to my speakers" says so, "which audio device am I using?" tells.

"Turn the music down while I talk" lets the music sink to a third of its level while your voice is
heard, and rise again a good second after the last word. "Make the music quieter when someone talks
in Discord" does it for your friends' voices, while he listens to your call; "… when anyone talks"
for both, "… to 20 percent when I talk" to that level. "Stop turning the music down when I talk"
ends it. It is off at first, and a level you set by hand meanwhile stays.

"Keep Discord at 30 percent" ("always set Spotify to 20 %", "Discord immer auf 30 Prozent") sets
it now and again whenever that app starts to play: every three seconds he looks at the mixer and
sets each kept app once per run of it, so you can still move it by hand. "Which volumes do you
keep?" lists them and "forget Discord's volume" lets one go. A router's mix (Wave Link) and his
own voice are never kept. The levels live in his memory database (`kit` store `app_volume`).

"Open the mixer" opens a window with a fader for every channel: the master first, then
each app that has a session. "I can't hear anything" (or "there's no sound", "ich höre Discord
nicht") looks for the sound: a muted master, a muted or nearly silent app, and says where it went.
"Is anything muted?" names only what is.

"Turn the game down" finds whatever game has a channel, listed or not; the background agents of
hardware makers (Logitech, Razer, Corsair and the like) are never taken for one. "Turn Firefox
off" closes a program and "turn Firefox back on" opens it again; these two sentences work for
real programs only, never for the PC or the sound.

## Music

Sonora is the player he drives, through its own pipe (`sonora.rs`). A song, an album, an artist
or one of Sir's playlists starts there at once, private and not downloaded ones too: by its link
from the library, else by Sonora's own search. "Shuffle my playlist Gym" plays it with shuffle on;
"shuffle my playlist" alone shuffles what plays, and "play my playlist" asks which one.
A playlist or an album plays as it does when you open it and press Play: he opens its page in
Sonora and presses that page's own Play, through the accessibility interface (UI Automation on
Windows, AT-SPI on KDE). Sonora's pipe can only put a list's songs into the queue by hand, where
shuffle cannot mix them again, so a list never goes there: where its page does not start it, he
says so. Sonora's window comes up for that moment, and the window you were in gets the keyboard
back.
The plain words are enough: "play music", "start the music", "put some music on", "spiele Musik" and
"mach Musik an" go on with what was paused. Where no player is open, or it holds no song, he picks one
of your playlists. "That's enough music", "hör mit der Musik auf" and "stell die Musik ab" pause it.
One word is enough for a song, also for one that is not in your library: "play Madhouse", "spiel Panic
auf Sonora". What else is called so comes first (a game, a playlist, a style: "play jazz"). Another
order may stand beside a song: "play Bohemian Rhapsody and turn it up". And how it is played may stand
behind it: "… on repeat" ("in Dauerschleife"), "… quietly", "… louder", "… at half volume", "… at 30
percent", and for a playlist "… on shuffle". One song on repeat is over when you ask for the next one.
"Play the album A Night at the Opera by Queen" plays the album, "play the live version of …" that one, "play this song
live" the one that is on. "Play the newest album of Powerwolf" ("the newest song by …"; "what's their newest album" with the band's name tells it) asks
Apple's catalogue what came out last; a live, a deluxe or a collected edition counts only where there is nothing else.
A title he hears wrongly finds the song you have heard before by its sound: "Hellband for ladder" is
"Hell Bent for Leather".
A playlist may be named loosely: "play my rock playlist" takes the one with that word in its name,
his own before others', then the one he played last. A mood or a genre will do as well: "play
something calm", "some jazz", "Christmas songs", "spiel was Ruhiges" take the playlist of yours
that is called so ("Quiet evening"), and only where there is none does the player look for one. So
does what the music is for: "something to fall asleep to", "music for studying", "music for the gym",
"Musik zum Lernen". "Play music until I fall asleep" makes him ask for how long.
"Play Highway to Hell from my rock playlist"
plays it as a click on its row in that playlist does: the playlist is what plays, from that song
on, and nothing goes into the queue (Sonora 0.52: muted, the playlist starts by its page's own
Play and Sonora skips to the song, back as well as forward where that playlist plays already;
then repeat and sound come back as they were, and shuffle shuffles the rest of the playlist as a
click with shuffle on does; where the playlist does not start as itself, the song plays alone
and he says so).
"What's in the queue?" reads what comes next; "play Highway to Hell next" puts it right after the
song playing, "add Thunderstruck to the queue" at the end. "Turn on shuffle", "repeat this song"
("repeat the playlist", "repeat off"), "skip the intro", "jump to the chorus", "play the chorus again", "skip to the
guitar solo" (he knows them by the song's words, so a song without timed words has none; the solo is
its longest stretch without singing), "go to the middle of the song", "skip ahead 30 seconds", "go back 10 seconds", "jump to
1:30" (or "to one minute thirty"), "loop the chorus" ("the solo", "from 1:20 to 1:45", "the last 20 seconds", until "stop the
loop" or the next song), "restart the song", "like this song" and "unlike it" are Sonora's own switches. Sonora
lets nobody clear its queue or change a playlist from outside: "clear the queue" and "add this
song to my playlist Gym" say so. When Sonora is not running he starts it and waits for it; a test
session never reaches it.

"Pause", "play", "mute", "unmute", "continue" or "next song" said alone are carried out at once,
without his name; while music plays, a sung line without his name is the song's, not an order.
"Mute" (or "mute all audio", "alles stumm") silences every sound output, not only the default
one (behind a mixer such as Wave Link the apps play on others; on Linux every PulseAudio or
PipeWire sink), but never a microphone's own output (so he still hears "unmute") nor the one
his own voice plays on (so he still answers); "unmute" brings back only the outputs it muted,
and so does the end of "mute for ten minutes". An alarm unmutes first, so it is always heard.
"Mute" lowers the sound in a fifth of a second first and then sets the outputs' levels back
under the mute; "unmute" starts them at zero and brings them up the same way. While every output
is muted, a speaker with a cross and SOUND OFF stand under his core (both cores) and the corner
orb, in white; they go with the unmute.
"Pause" and "stop" pause every player that plays: Sonora through its own pipe (looked at again a
moment later, and paused once more should it still play), the others through their media
sessions; he names only what took the pause. A
song he starts he names, without the player's notes. The song beside his orb goes with "hide the
now playing" (or its row under SCREENS) and comes back with "show the now playing".

### What you listened to

He keeps in mind which songs you listen to (`music_memory.rs`), on this PC alone. A song counts once
it has played for half a minute (or half its length, if that is less), on repeat each time again.
Only music players are watched, never what a browser plays.
- "What was the last song?", "what was that song an hour ago?", "what did I listen to yesterday?",
  "how long did I listen to music this week?", "was lief gestern Abend?"
- "How often have I heard this song?", "what are my most played songs this month?", "who do I listen
  to the most?" Lists open in a window. His day ends at five in the morning, as yours may.
- "What was my song of the year?", "my artists of the year", "play my songs of the year", "my top songs last
  month"; and "what was my game of the year?" for the games. All of it from what he noted on this PC.
- "Play my most played songs", "play what I listened to yesterday", "play something I haven't heard
  in a while", "play something like this": the last looks at what stands beside the song in your own
  playlists, the shorter the list the more it says, with at most five songs of one artist.
- "What should I listen to?", "suggest a song", "empfiehl mir ein Lied": one of yours that you have not heard for a month,
  and a yes plays it.
- "Play more from this artist", "play the whole album", "play this song three times".
- "Never play this song again" (or an artist: "never play anything by …"): he skips it whenever it
  begins, in any player, but not when you ask for it by name, and never more than six in a row. "You
  may play it again" takes it back, as "undo that" does right after. "Which songs do you skip?"
- "How many songs do I have?", "do I have any songs by …?", "which songs by … do I have?" read your
  library.
- "What did he just sing?", "what does this line mean?", "translate that line (into German)", "translate the
  lyrics into German", "what is this song about?" ("was singt er da?", "worum geht es in dem Lied?"): from the
  words the Party Lyrics show and the place the player tells. What they mean is told by the language model from
  these words alone.
- "When did this song come out?" ("how old is this song?", "wann kam das Lied raus?") asks MusicBrainz, a free
  music database, by title and artist, and Apple's catalogue where that is too busy to answer. "What genre is this song?"
  ("welches Genre ist das?") asks that catalogue too. "When did I first (last) hear this song?" is his own record.
- "How many BPM does this song have?", "what key is this song in?" ("welche Tonart hat das Lied?"): he
  listens to what the PC plays for eleven seconds and measures it himself (`song_sound.rs`); nothing is
  looked up, and a song without a clear beat or key gets that answer.
- "Forget what I listened to" deletes all of it, after a yes. "Remember my music" under TOOLS in the
  settings switches it off ("stop remembering what I listen to").

### Everyday context

“It's time to go to bed” or “ich gehe jetzt schlafen” ends Party Lyrics if it is up.
J.A.I. usually pauses playing media. He leaves his own sleep sounds alone and can recognise
a sleep track when there is no party. Say “I'm going to bed but leave the music on” or “good
night, don't turn anything off” to keep listening. He leaves alarms, master volume and the PC's power state alone.
“When should I go to bed if I have to get up at six?” still asks for a calculation.
“How much sleep would I get if I got up at seven?” gives the time available in bed.

“My phone is ringing”, “someone's at the door” or “be right back” pauses playback for
a short interruption. “I'm back” can resume the same track within an hour if the player
still reports it paused in the same place and nothing else is playing. “Let's keep the
noise down” can lower an active, separate OpenXLR Music output or pause media. He never
raises a fader on your return.

When a remark is less direct, his local model can suggest one concrete step based on
what is happening. For example, he can offer to minimise his unpinned panels if they
obscure your work or help plan a day that feels overloaded. Say yes or no. A short question like
“and for next week?” can refer to the last lookup. A vague follow-up stays out of
his learned orders.

With brief confirmations on, a visible result can get an “Alright”, a different short
reply or just a line in the chat. Playing media, calls, games and quiet hours favour
silence. Always Speak keeps a spoken reply. Questions and failures still get an answer.

### YouTube in your browser

“Play me some YouTube” and “I want to watch YouTube” treat open video tabs as a watch
list. J.A.I. ranks their titles locally using recent conversation and earlier YouTube
requests. His local model can break a close tie. If he needs another choice, he can
pick from the recommendations YouTube displays or open YouTube in your default browser.
On an empty home page he looks for popular videos. Private windows and browser history
are excluded. A topic you give him, like “play a video about space on YouTube”, can
become a YouTube search. Conversation and personal notes never become search queries.
“Play some YouTube but no music” filters out titles containing “music”.
“Open YouTube” still opens the site without asking him to pick a video.

| Say | What happens |
| --- | --- |
| “List YouTube tabs”, “play the second YouTube tab”, “play another one” | See the titles, switch to a tab or choose a different video. |
| “Pause YouTube”, “resume YouTube”, “what am I watching?” | Pause, play or check the current title and state. |
| “I missed that”, “go forward thirty seconds”, “jump to 2:15”, “skip to 50 percent” | Move through the video in player steps of about five seconds. |
| “Set YouTube volume to 40 percent”, “quieter”, “mute YouTube” | Change only the player volume, in steps of five percent. |
| “Captions on”, “go full screen”, “exit full screen”, “theatre mode”, “miniplayer” | Use controls the video offers. |
| “Set YouTube speed to 1.5x”, “half speed”, “back to normal speed” | Set playback speed from 0.25× to 2× in 0.05 steps. |
| “Set YouTube quality to 1080p”, “quality auto” | Select an available resolution or return to automatic quality. |
| “Stop after this video”, “turn autoplay on” | Switch the player's autoplay off or on. |
| “Faster”, “slower”, “next chapter”, “restart”, “skip the ad”, “next video”, “previous video” | Use the player's controls. Skipping an ad requires a Skip button. Previous video needs a playlist. |

Short follow-ups work with a YouTube video in front. You can also name YouTube in
the order. He checks the actual watch address before controlling the player. He uses
Windows UI Automation or KDE's accessibility service and [YouTube's player keys](https://support.google.com/youtube/answer/7631406?hl=en).
The browser must expose the tab and player controls. Firefox on KDE has been exercised
with the live player. Sign-in, consent and unavailable controls can require your attention.
During an ad, wait for the video to start before changing its position, speed or quality.

### Exporting a song

While a song is playing, say “Export me this song” or “Export me this song's party lyrics”.
The lyrics window can stay closed. J.A.I. renders the full song with the current style,
timed words and timing corrections in the background. The finished file in Downloads is
`Party Lyrics - Artist - Title.mp4` (1920 × 1080 at 60 fps, H.264 and stereo AAC). A repeat
gets a number so you keep both. Ask “How far is the export?” or say “Cancel the export”.

- For a local file the player identifies, he reads from the beginning without touching playback.
- For a stream he must be able to identify and isolate a single player, seek to the beginning
  and check its playback position. He restarts it once. Leave the song playing normally until
  he starts rendering. Anything else from that player can be audible too.
- This needs a player with MPRIS and PipeWire on Linux, or application loopback on Windows
  build 20348 or later. He skips capture if he cannot isolate the player. He never switches to
  the microphone or whole-desktop sound.
- Use media you have permission to save. You need timed lyrics and FFmpeg with libx264 and
  AAC (on Windows the Integrations window installs it: “Install yt-dlp + FFmpeg”). Allow space
  for both the temporary uncompressed audio and the finished video. Cancellation discards the
  temporary files.

### Party Lyrics

"Party lyrics" (or "start party lyrics", "activate party lyrics mode", "zeig die Party-Songtexte")
fills a whole monitor with the words of the song that plays, in time with the singing, like a lyric
video (`party_lyrics.rs`; its window is `gui_party.rs`). They stand on black, and a glow in the
colours of the song's cover flows round the edges of the screen (`party_colours.rs`: the hues that
stand out in the cover, each as light as it takes to look like itself; a song without a cover takes one of
four sets, with a fade between songs). The words come in short phrases, each word as it is sung.
The automatic mix changes with each sung line. On a long line it also changes at the
first phrase break at least 1.7 seconds into the current style. A song with a signature
effect keeps it for the whole line. Seeking returns to the same point in the show.
When a game is running with multiple monitors, opening the lyrics leaves the keyboard with the game.
Click the lyrics to use their shortcuts, or control them by voice while you play.
Fast passages favour styles that keep the words on screen together. Pick a style by name to
keep it until you choose another (`party_styles.rs`, placed by `gui_party_styles.rs`).
Of the 87 styles, six are made for the glow and take half the turns in the regular mix.

- Reel: a column runs through the middle, each word swelling as it passes.
- Fisheye Visual: the sung word large through a lens, the last ones small above it.
- Ship: the sung word in the middle, the last one above it, the next one below.
- Fisheye: the words on a globe that turns to each of them.
- Torque: the words stacked on a pole that turns them to you and away.
- Visual: the words pile up, the newest largest at the bottom.

Twenty-five more (`gui_party_stack.rs`, `_scenes`, `_props`, `_lines`, `_silver`, `_broad`,
`_camera`, `_walls`, `_marker`, `_film`) and fifteen of his own follow. Eighteen of them share the
other turns: Prism, Echo, Rush, Slant, Recoil, Glide, Flex, Stomp, Hinge, Spiral, Ticker,
Poster, Blocks, Tide, Stardust, Swing, Neon Sign and Highlighter. The rest come only with "party lyrics in all
styles" or by name: Constellation, Script, Silver Type, Follow Focus and Orbit bring a page or a picture of
their own, and the others stand their words in a box, on a label, a plate, a pill or tape, or rush
rings or bars at Sir (the owner, 2026-12-20: such a box looked pasted onto the scene).

- Warp: two words from edge to edge, a new composition each time.
- Prism, Echo, Elastic, Scatter, Portal, Rush: one word at a time, cast in two colours, trailing its
  outlines, on a springing label, sliding into a frame, in a pill, or flying at you and past.
- Mosaic, Slant, Recoil: words as large as the screen, narrow capitals that lean, heavy ones that
  knock into place.
- Constellation, Clippings, Storyboard: a wall of lamps, pages cut together, messages being written.
- Glide, Script: a light line giving way to a heavy one; the words typed as code.
- Silver Type, Iris: tall silver capitals on black and white; words about the rim of a ring.
- Flex, Broadside: letters that stretch, a wave running through them; a huge word with labels on it.
- Stomp, Follow Focus: an eye that whips from picture to picture, or follows a page from close by.
- Hinge, Typeset: words on two walls that fold; a word picked out as in a program that sets type.
- Highlighter follows the sung words across a printed page. The marker holds during pauses and
  the whole phrase stays in view. While the page covers the whole screen, J.A.I. skips the
  lighting and animation hidden behind it. Cutscene gives each phrase a small scene.

His own fifteen:

- Orbit, Tunnel, Spiral, Kaleidoscope (`_rounds`): the phrase on a ring about a small sun, rushing at
  you as a tunnel, winding into the middle, or the sung word mirrored round and round.
- Ticker, Ribbons, Poster, Stickers (`_print`): a wall of words whose rows run past one another, tape
  across the screen, a poster struck in word by word, stickers slapped on.
- Blocks, Tumble (`_solid`): letters of solid block falling onto a mirror, a box that turns its next
  side to you.
- Tide, Stardust, Swing, Neon Sign, Equaliser (`_matter`): the sea rising through the letters, words
  gathering out of dust, letters on strings, tubes of light on a brick wall, letters as high as the
  music is loud.

These were made for songs with a show of their own, and come otherwise only with "party lyrics in
all styles" or by name:

- Block World (`gui_party_world.rs`, `fairy*.rs` and `mc_render.rs`) takes Fairy from a
  feather on a pier to the last page of a storybook. The fall through a lush cave, stained
  glass wings, a village that folds into paper, a moonlit race and a dive into a reef follow
  the sung words. The second pass follows the new vocal timing at night. The winter road,
  forge and final return to the water connect the verses. The film uses the song clock for
  the camera, characters, shadows, water and words. Pausing freezes all of them.
  Pick Block World hero and Block World fairy under LOOK. J.A.I. retrieves the named skins
  from Mojang once and keeps them under `minecraft/skins`. Both inner and outer layers move
  with the limbs, with slim or classic arms. The built-in game skins are the fallback.
  Other songs in this style use the pier and their own words.

- Forge, Vinyl, Brushwork, Pow, Deal (`gui_party_rock.rs`): words struck white-hot into iron that
  cools and cracks, laid in black lacquer and gold, painted on and painted over in black, punched out
  in comic bursts, or dealt one at a time on playing cards as they are sung.
- Visor and Repulsor (`gui_party_iron.rs`) project Back in Black across a curved visor.
  The camera moves past the reactor's copper coils, glass, blades and metalwork into a
  wider view of red and gold armour (`party_reactor.rs`, `reactor_mesh.rs`). A pair of
  projectors flank the reactor. The breastplate and articulated gauntlet
  (`reactor_hologram.rs`) rotate and open up between verses. They settle below the
  words as a narrow reflection travels along each sung line.
- Marquee (`gui_party_jukebox.rs`), Comic (`gui_party_web.rs`), Credits (`gui_party_credits.rs`):
  concert-poster capitals in tungsten light, comic print in caption boxes with red and cyan ink, and
  title cards and end credits between a film's black bars.
- Bolt, Fuse, Toll, Claw, Runes, Sand, March, Aria, Vines, Floor, Pulse, Diagonal, Frost,
  Spotlight and Mirrorball each belong to a song below. Polygon keeps the original turning
  wireframe letters. The [thirteen rock shows](#thirteen-rock-shows) add their own lettering.

Nothing in a show, a scene or a genre's look moves with the beat (the owner, 2026-12-20): nothing
shakes, jumps or pumps, and no ring grows out of the middle; light drifts, breathes and turns slowly
by the song's clock. The lyrics are centred, even in narrow columns and between a film's black
bars. Hells Bells leaves room beside the words for the bell. Each scene keeps its own exit
(`Exit`), fading, sliding aside, dropping, passing the eye or falling back into the dark.

Party Lyrics recognises all 84 distinct songs in Focus by title and artist, wherever they play.
Where a song has a signature effect, such as the lightning in Thunderstruck, it takes at
least three lines out of four, including the opening, title refrains and last line.
Other custom scenes use their own lettering for three turns out of four, with an extra
choice for quick passages. Back in Black by AC/DC stays in the visor for
the entire song. Its instruments count down to the vocals and show progress through the
track and the current line. Fairy by John Michael Howell plays as one continuous film.
Bohemian Rhapsody by Queen follows a path of piano keys over moonlit water. The guitar
solo breaks the path apart, lightning crosses the opera section and the sky turns red
before the stars form a crown. The words stay centred and a point of light crosses the
word being sung. Pausing freezes the scene. Seeking takes you straight to the matching
moment. Exports use the same timing and scenery.

In *It's me, It's Verity* by Horror Skunx, a paper bird asks a flower-shaped radio
questions. A tower unfolds over Paris and a calf answers beside a windmill. Then the
radio starts asking questions of its own. Watch the windows on the two counts.
The bird's beak and the tuning dial follow the two voices, even when they share a line.
The pages turn with the song, including when you pause, skip ahead or export the video.

Choosing a style by name still pins it. “Party lyrics in changing styles” restores the
automatic show. Each show keeps its colours, backdrop (`gui_party_backdrops.rs`), type
and placement. Highway to Hell (AC/DC) is struck white-hot beside a road to a
red horizon. Juke Box Hero (Foreigner) stands under a jukebox's chrome arch and steps into
stadium beams for the chorus (`gui_party_jukebox.rs`), Loser (Tame Impala) is a comic over New
York's rooftops at dusk (`gui_party_web.rs`: caption boxes, red and cyan misprint on the strong
words, still webs in the corners), What I've Done (Linkin Park) runs as a film's end credits between
black bars (`gui_party_credits.rs`: title cards in the verses, a main title under a quiet
anamorphic flare and credit blocks of role and line in the chorus), Paint It, Black (The Rolling
Stones) is brushed on and painted over beside a red door turning black, ...Baby One More Time
(Tenacious D) bursts in comic stars on a stage, and in Ace of Spades (Motörhead) each word slides
onto the felt on its own card. The four aces arrive on the refrain, with the spade last.
On tall screens the hand forms two rows. The table clears for the guitar solo.
Fifteen more have their own stage. Thunderstruck plays under storm clouds,
T.N.T. on a concrete wall with a burning fuse, Hells Bells beside a bronze bell that swings
between arched windows and settles after each toll, Eye of the Tiger in a boxing ring in steel
light, Immigrant Song under an aurora over carved runes, Enter
Sandman by moonlight, Seven Nation Army in stripes, Bohemian Rhapsody under the stars, Welcome To The
Jungle among neon vines, Virtual Insanity in a white room, Kickstart My Heart at speed,
Take Me Out on a cream paper poster, Snowman in snowfall, My Way
in a smoky club and I Was Made For Lovin' You under a mirror ball. A show's title card stands where
its words do (`gui_party_breaks.rs`). No word of a song is kept in him: its
chorus is what comes again in its lyrics. A style Sir keeps comes before the show; colours he keeps
colour it.

Another 59 songs each have a scene in `party_scenes_a.rs` through `party_scenes_j.rs`.
The layers in `gui_party_kit.rs` and `gui_party_scenery.rs` fade between the intro, verse,
climb to a chorus, chorus, solo and outro. A train crosses a bridge at sunset in Guns for Hire.
The keys of a cabaret piano light up beneath My Alcoholic Friends. A record turns in Another One
Bites the Dust, and a wheel carries its cabins above the crowd in Carnival.
Each scene has its own combination of scenery and lettering (`every_scene_is_its_own`).
Individual words still trigger brief effects.

A song with neither a show nor a scene wears its genre's look (`party_genres.rs`): rock, metal,
hip-hop, pop, electronic, indie or cinematic, each a scene of the same kit with its own stage, type,
light and styles (rock low in condensed capitals before a crowd, metal high in angular crimson and
bone under a jagged ridge, hip-hop flush left in bold capitals, pop airy with words that fill as
they are sung, electronic beside a striped sun over a grid, indie in a serif through a warm haze,
cinematic between black bars under tall lit arches). The genre comes from the artist (about four
hundred are known; "A feat. B", "A & B" and "A, B" are tried name by name), else from the title (a
remix, an acoustic take, a main title) or, for rap, from how fast the words come; what was found is
kept for the session. A song of no known genre keeps the styles in turn.

Block World's pictures come from the Minecraft on this PC, never from the repository (`mc_assets.rs`).
J.A.I. takes the newest client .jar of the official launcher (`.minecraft/versions`, also its
Flatpak), Prism Launcher, MultiMC, PolyMC, the Modrinth app, CurseForge or LabyMod, and copies its
`assets/minecraft` (textures, the font, animation strips and colour maps) once into the folder
`minecraft` beside him; a new game version is copied again. Without a launcher, drop a client .jar
into `minecraft/`, or the textures in the game's own layout (`minecraft/assets/minecraft/textures/
block/stone.png` and the rest). Skins are kept as `minecraft/skins/<name>.png` with their arm width
in `<name>.json`; a 64×64 skin dropped there under a name is worn as it is. A scripted session draws
with what is there and fetches nothing.


Words act out what they say (`gui_party_acts.rs`), calmly (2026-12-20: nothing of them shakes, hops
or strobes; lightning stands still and eases in and out): "fire" burns, "cold" freezes over, "love"
swells once like a heartbeat, "money" lets coins fall. Names bring who they name (`gui_party_beings.rs`: "Green
Goblin" past on its glider, a fairy, a dragon, a king's crown), and the sky comes up behind its words
(`gui_party_nature.rs`: sun, moon, stars, a turning globe, wind). Batman stands in his searchlight,
a billionaire on gold bars, each of the seven sins has its picture, and a word that names a colour
glows in it (`gui_party_vices.rs`); a grave rises behind "grave", and "dead" beats on a heart monitor
until it flatlines. There are 73 such effects, for English and German words, in every style but
Tide and Stardust, which take the plainer ones; a word that is held stretches and echoes, one that
is said again leans the other way. "Party lyrics effects off", the E key or the settings switch them
off.
While nobody sings, the song's title moves with the music in one of four pictures
(`gui_party_breaks.rs`), as steady under a heavy bass as under a quiet one, and three dots below it
fill, one a second, just before the words go on.

"Party lyrics in the Torque style" shows them in it, "next lyrics style" or the S key goes on to
another, "party lyrics in all styles" gives every one the same share, "party lyrics in the glow
styles" keeps to the six, and "party lyrics in changing styles" goes back to the mix. "Party
lyrics in neon colours" (or ember, haze, clear, or paper: red and gold on white), "next lyrics
colours" or C choose the colours, "party lyrics colours from the cover" goes back to the cover's.
All of it stands under LOOK in the settings as well, and is kept. The letters are drawn as shapes
(`gui_party_type.rs`) from free fonts he carries (`assets/fonts/party`), sharp at any size; what
those lack comes from the fonts on the PC. Arabic letters are not joined and Indic ones not composed;
Chinese and Japanese, written without blanks, are cut into words. The light runs with the loudness
and lifts with the kick (on Linux he hears the speakers through PipeWire's `pw-record`).

The words come from the best source that has them timed (`lyric_source.rs`): the lyrics Sonora keeps
on this PC, the Better Lyrics service (it is sent the song's title, artist and length), NetEase, and
LRCLIB (both are sent the title and the artist). They must fit the song's title, artist and length
(within two seconds), and are kept on this PC; titles and credits written between the lines are left
out, and words run together ("stay.now") are taken apart. The first lines found show at once; word
times that come later take over between two lines. No source is right to the tenth of a second for
every recording, so he listens to the music itself (`lyric_sound.rs`, `lyric_ear.rs`): where its
sounds begin tells how far the words are off, mostly within the first lines, and they glide to where
they are sung, all through the song and from its first word the next time it plays. Where only the
lines are timed, Whisper listens along as well, on this PC (never while a game runs), lays what it
hears against the known words and so finds when each one is sung. Where nobody timed them at all he
takes LRCLIB's plain words: they are laid over the song by their length, every line he hears gets its
time, and those still to come move with it; a refrain that is sung once more than it is written stands
there once more. So the first time a line can come too early or too late, and the next time it fits.
While a game runs he only keeps such a song's sound, in memory, and listens to it when the game is
over, as he does with what is left of a song that ended before he had heard it all. (The line under
the emblem, the song quiz and the film of the party lyrics take such words once he has heard the song
to its end.) The clock
(`lyric_clock.rs`) runs by itself between the player's words for its place: it leans towards them
where it is a little off. Pausing holds the words, effects and lighting still. You can seek to
another line while paused. Playback resumes from there. "The lyrics are too
late", "party lyrics 200 ms earlier for every song" or the left and right arrows (50 ms, with Shift
for every song) move the words, "reset the lyrics timing" or Backspace puts them back, and "show
the lyrics timing" or D shows the clock, the source and the word it is at.

It opens on the monitor you work on; "move the party lyrics to my third monitor" (or, while it shows,
"move it to my 3rd monitor") fills that one instead, and "move them to my TV" your [Samsung TV](#samsung-tv). "Party lyrics off", "stop the party lyrics",
"deactivate party lyrics mode" or Escape ends it. The "party lyrics" protocol (in the protocol
window) starts it, and its step names the playlist he plays when nothing is playing: "show party
lyrics, if no music is playing play Party Mix". Change that step there to pick another list.

While the words are up, "the party is over", "just the music" or "die Party ist vorbei"
leaves the music playing and ends the lyrics. "Bring them back" shortly afterwards brings
the lyrics back. "They're too early", "next style", "use Highlighter" and "rotate the styles"
work in the show. Try "switch to the next style", "turn off the word effects" or
"turn the word effects back on". A song request or a question about a party stays a separate request.

#### Thirteen rock shows

Play one of these songs and say “Jay, party lyrics in changing styles.” J.A.I. matches
the title and artist, including live takes and remasters. The scenery stays in place
through changes of lettering. Pausing, seeking and exporting follow the same song clock.

| Song | Artist | What you see | Lettering |
| --- | --- | --- | --- |
| Master of Puppets | Metallica | The full album cover from your player. If it has no picture, strings reach down to rows of crosses at sunset. | Marionette |
| Smoke on the Water | Deep Purple | A burning lakeside house, smoke drifting over the roof and firelight on the ripples | Cinders |
| Money for Nothing | Dire Straits | Chunky yellow type and pink marker strokes on a curved CRT with a rolling scan line and wireframe floor | Music TV |
| Ride the Lightning | Metallica | Blue arcs converging on an empty electric chair | Strike |
| High Voltage | AC/DC | Copper coils throwing sparks across a gold lightning bolt | Voltage |
| Rock ’n’ Roll High School | Ramones | A paper plane looping over a school bus, brick classrooms and a clock | Chalk |
| Crazy Train | Ozzy Osbourne | A steam locomotive with turning wheels and moving connecting rods under a red moon | Express |
| Girls, Girls, Girls | Mötley Crüe | A neon club stage with pole dancers in silhouette and spotlights crossing the curtains | Cabaret |
| Electric Eye | Judas Priest | A mechanical iris with a red scanning beam and brackets around the sung word | Scanner |
| Sharp Dressed Man | ZZ Top | The red coupé from the *Eliminator* cover, with twin gold stripes and spinning chrome wheels | Chrome |
| Shout at the Devil | Mötley Crüe | A spark tracing an inverted pentagram in candlelight | Brimstone |
| Space Oddity | David Bowie | An astronaut tethered to a spacecraft above Earth's sunlit rim | Weightless |
| Rainbow in the Dark | Dio | Seven bands of light reflected on dark water, with the colours running through the words | Spectrum |

To use just the lettering on any song, say “Jay, party lyrics in the Music TV style.”
“Party lyrics in changing styles” restores the automatic show.

#### Twelve more songs

Each of these has a stage, a hero and lettering of its own. They start as the thirteen above
do. In a long solo the title moves up and the hero comes closer.

| Song | Artist | What you see | What the sung word does | Lettering |
| --- | --- | --- | --- | --- |
| Painkiller | Judas Priest | A winged rider of steel on a dragon with saw blades for wheels, above a burning city | A saw runs along its foot and leaves the cut glowing | Sawblade |
| Madhouse | Anthrax | A padded cell, a swinging lamp and somebody in a straitjacket | It swells out of the padding | Padded Cell |
| Nightrider | Venator | A motorcycle on a winding road at night, the city ahead | A headlight runs over it, the tail light draws a line below | Headlight |
| Hell Bent for Leather | Judas Priest | Three riders side by side between burning fires | It burns, and studs are punched into the strap under it | Leather |
| Black Dog | Led Zeppelin | The dog in the mist under the moon. Its eyes follow the words | Claws tear it, and paw prints lead on | Hound |
| Dr. Stein | Helloween | The doctor's laboratory, with his creature between two coils | A current runs over the stitched letters | Stitches |
| Samouraï de l'univers | Animalize | A samurai before a red sun, among planets and petals | One stroke cuts it in two, and it closes again | Katana |
| Tarot Woman | Rainbow | A fortune teller, her crystal ball and the wheel of signs | Its card turns over | Tarot |
| Stonehenge | Spinal Tap | Hooded figures with candles in the ring of stones. In the solo a very small Stonehenge comes down on ropes | It glows from within, and runes light up under it | Megalith |
| Emerald Sword | Rhapsody | The whole quest as one story: the castle at dawn, the ride, the dark forest, the dragon, the sword in the stone and the way home | It turns to emerald, and a sword is drawn under it | Quest |
| Drink | Alestorm | A captain in a tavern on a rolling ship. In the refrains the tankards meet | Beer rises in it, with foam on top | Tavern |
| Dead Skin Mask | Slayer | A man with a chainsaw in front of a Texas sunset | A saw goes through it, and behind it the cut is sewn up | Chainsaw |

The steel rider and the man with the saw are drawn by J.A.I. himself. They are not pictures from
the album cover or the film.

#### The chess song

"Rook B1" by PIEchess has a chess board under its words, and the board plays what they tell
(`concert_chess.rs`): the endgame that White throws away with one step of the king, what would
have won it up to the mate, the rook that goes to b1 instead of castling, and the knight that
shuts in its own bishop. A square that is named lights up on the board and stands in the line as
one of its tiles. The bar at the side shows who stands better. Every move is legal chess; where
the song leaves a position open, the rest of the board is his own. The board follows the squares
as they are sung, so another version of the song keeps time as well. The men are turned wood under a
lamp, on a polished brown board: they are lifted, set down and knocked over as a hand would do it,
and what moves fast is blurred along its way (`Canvas::smear`). Beside a board that stands still this
costs a millisecond and a half a frame. The lettering is called Gambit.

#### The ball

"Big Balls" by AC/DC is one evening at a palace (`concert_ball.rs`; its guests and all its balls
stand in `concert_guests.rs`, what they bring in `concert_props.rs`, the house and its people in
`concert_house.rs`). A carriage drives up under fireworks, the footmen bow, and in the hall of
mirrors the couples dance to four musicians under the eyes of the ancestors. Then the evening
follows the song: the invitation, the host with a golden ball on his hat, the mirror ball, the
sea of balls with the cat in it, the guest list, the balloons, the balls of fire, the hat for
charity, the masks, the champagne, the calendar, the snow globe with the whole hall inside, the
buffet, and a bowling alley before the curtain falls. A ball hops from word to word as they are
sung (`concert_type.rs`: `hop`), another one with every scene, and the letters O hold balls of
their own. All of it hangs on the song's time alone, so it stands still when the song does. The
lettering is called Ballroom.

### Sounds and music

"Play rain sounds", "brown noise for an hour", "play ocean waves", "white noise" or "spiel
Regengeräusche": rain, the sea, or white, pink or brown noise, made by him as it plays
(`focus_sounds.rs`: no recording, no internet), fading in on the speaker his voice uses for an
hour unless you say how long. They step back while he speaks; "the sounds quieter" or "louder"
sets them, and "stop the sounds" or plain "stop" fades them out. They never go into a Discord
call. "Play Rain" alone is still a song.

A metronome, Morse code and the rounds of a workout are beeps he makes himself too (`tones.rs`),
on the speaker his voice uses and never into a call:

- **Metronome.** "A metronome at 120", "metronome at 90 in three four", "Metronom auf 100": 30 to
  240 beats a minute and one to twelve beats in a bar, the one higher than the rest. "Faster" and
  "slower" move it by ten beats a minute ("a bit faster" by five), "in six eight" changes the
  bar, and "start the metronome" takes the tempo it had last. It is exact to the sample, and he
  keeps listening while it ticks.
- **Morse code.** "Say SOS in Morse" beeps it at fifteen words a minute and shows the dots and
  dashes; "what does dot dot dot, dash dash dash, dot dot dot mean?" (a pause or a comma between
  the letters) or a typed "decode ... --- ..." reads Morse back. Letters, digits and the German
  umlauts, eighty letters at most.
- **Rounds.** "Eight rounds of 20 seconds on and 10 seconds off", "start a Tabata" (exactly
  that), "5 rounds of 1 minute work and 30 seconds rest": three beeps in, a high beep to work and
  a low one to rest, three quick ones and a long one at the end. "How many rounds are left?"
  says where you stand.

"Stop the metronome" (or "the intervals"), or plain "stop", ends any of them.

**Without your headset.** A wireless headset that is switched off still is an output for the PC,
since its receiver stays plugged in: he would speak into nothing. So he asks the headset itself
every three seconds (`headset.rs`; Logitech's, such as the G733, over HID++, on Linux where
Solaar's or Steam's device rules let programs talk to it). While it is off he is heard from every
monitor and speaker with sound, and a few seconds after it is on again from the headset alone. "Is
my headset on?" asks him. On Linux his voice is linked to the monitors beside its own way, so your
mixer keeps it where you put it; on Windows, where a program has one output, it moves to the first
speaker that is no headset and back. Settings, "Microphone, devices and memory", has "While you
don't wear your headset": every monitor and speaker, a single one, or none of it. "Speak over my
monitors when my headset is off", "use the MM2400 when my headset is off" and "stay quiet when my
headset is off" say the same. Should the chosen one be gone, he is heard from the others. His
loudness there is one of its own: the slider, or "speak louder" while he speaks from there. What
only Windows or Plasma plays, and your music, stays where it is.

**A headset that is on but not on your head.** While he watches through the
[room camera](#room-camera) he sees it: take the headset off, or hang it round your neck, and some
seconds later he is heard from the monitors as well, until you wear it again. He is careful with
that, since he would speak aloud while you wear it: his eyes count only once they have seen the
headset on your head, only with the finer finder of things (on public pictures it found the headset
in every one of 24 views of four people, the smaller one in half of them), and where your hands were
not at your head right before, only after a minute. In a call he goes by the headset alone, and once
he no longer watches, or saw nothing for five minutes, what he saw before counts no more. Without
the camera, or where he is wrong, a word of yours does it: "I can't hear you", "I took my headset
off" or "speak over my monitors" brings him to the monitors at once, "I have my headset on again" or
"speak over my headset" back, and so does switching the headset off and on. At "I can't hear you" he
looks first whether he was told to be silent or is muted in the mixer, and where no headset is in the
way he speaks up.

He also listens for what you mean while a sound is active. "That's too loud" after starting a
focus sound lowers that sound. "The rain can stop" applies to rain. If he hears "the rain
can't stop" or "the ocean can't stop" with the matching sound playing, he asks before stopping it.
"I can't keep up" slows the running metronome by ten, "practice is over" ends it and
"I'm done exercising" ends rounds.

## Voice memos

"Record a memo" ("take a voice memo", "nimm ein Memo auf"): after his "Recording, Sir", what you
say is the memo and never an order. It ends when you pause for two and a half seconds, or after
ten minutes. He keeps it as a 16-bit WAV named by its date and time in `voice_memos/` beside his
memory database (never committed), and Whisper writes its words into a text file beside it, a
closing "end the memo" or "stop" left out. "Play my last memo" or "play the memo from yesterday"
plays it on his speaker ("stop" ends it), "what did I say in my last memo?" reads its words and
"how many memos do I have?" counts them. A test or scripted session keeps none.

## Journal

"Let's do my journal" ("lass uns Tagebuch schreiben") has him ask three questions about your day
(how it was, what went well, what is on your mind for tomorrow). While they run, what you say is
the answer and never an order: "skip" passes one, "that's all" ends early, and three quiet minutes
end it with what was said. The answers are kept under the day's date in his memory, on this PC
only; a second round the same day adds to the first. "What did I do last Tuesday?" ("was habe ich
gestern gemacht?") reads one day back, "how was my week?" the last seven. "What did I do today?"
stays the recap of your screen time.

## Your documents

He learns the words inside your documents (PDF, Word, text and Markdown in Documents, Desktop and
Downloads, hidden folders left out) in the background: first two minutes after he starts, then
every half hour, paused while a game is in front, only new or changed files. "Where did I write
about the tax return?" ("wo habe ich etwas über die Steuer geschrieben?") shows the files that
hold those words, best first, with the lines they were found in; "how many documents have you
read?" counts them.
"What does this PDF say about the deadline?" reads a document and answers from it, naming the
page: the one you name ("what does my contract PDF say about …"), the one selected in Explorer or
Dolphin, or the one open in front. The index and the answers stay on this PC.

## Widgets on the TV and the desktop

"Put a clock and the weather on the TV", "add a weather widget to my desktop", "put the PC stats on my second
monitor", "stell ein Wetter-Widget auf den Fernseher": small pieces that stand there all the time and keep
themselves up to date (`tiles.rs`). He has six ready: the clock, the weather, your day (appointments and the next
lesson), the music that plays, your timers and how busy the PC is. The clock and the weather are on the TV from
the start; "put some widgets on the TV" adds your day.

- **On the TV** they stand left and right of him on his page (see [Samsung TV](#samsung-tv)) and make room for a
  film, a picture, a sign, the large clock or the quiz.
- **On the desktop** each is a small window of its own under your other windows (`gui_tiles.rs`). Drag it where you
  want it: it stays there. Its lower right corner makes it larger or smaller, its right edge wider or narrower, the
  cross in the upper one takes it away. The clock is the desktop's own where that stands: there is never a second one.
- **The music** has the song's cover above its title, on the PC and on the TV.
- **By word:** "move the weather widget to the top left", "make the widgets on the TV bigger", "make the music widget
  twice as big", "make the weather widget normal size again", "keep the clock widget in front" (above your windows;
  "behind my windows", "to the back" again), "take the weather widget off the TV", "hide the widgets", "show my widgets", "what
  widgets are there?". The TV and the PC each have a size of their own.
- **On your phone** they are on his page under CONTROL, Widgets: a key each for the TV and the PC, and a line for a
  new one.

### Any widget you can describe

"Make a widget with my next lesson, the weather and a countdown to the weekend", "a widget with my CPU as a ring and
a graph of the temperature", "bau mir ein Widget mit der Uhrzeit in Tokio und dem Bitcoin-Preis": he takes the wish
apart (`widget_design.rs`), finds a source for each thing (`widget_data.rs`) and sets the parts out in one widget. A
theme is enough as well: "a gaming widget", "a morning widget", "a dashboard", "a cosy widget". He has some eighty
sources:

| | |
|---|---|
| Time | the clock (also with hands), the time in any city, the date, the month with its busy days, a countdown to a day, the days since one, the sun, the moon, timers, a stopwatch, the next alarm |
| Weather | now, the temperature and the chance of rain as graphs, the next days, wind, humidity, UV, air quality, pollen, the weather anywhere else |
| Your day | appointments, the next lesson, the timetable, homework, exams, holidays, reminders, birthdays, your to-do and shopping lists to tick off, notes, habits, unread mail, the next trains and buses where you are |
| Music | the song with its cover, its lyrics, keys to play and skip, what you heard last and most, the sound as bars |
| This PC | processor, graphics card, memory, every core, temperatures, disks, the network, the busiest programs, batteries, screen time, the loudness with keys to change it |
| Games | what you played today and this week, your chess results, the free games of the week, dice, a coin, a calculator |
| The world | news, the Bundesliga table, earthquakes, the next rocket launch, prices of coins and shares, a Minecraft server, who is in the call, your 3D printer |
| Your own | a counter ("a counter for water up to 8"), a checklist, words, a picture of anything, your last screenshot, your pictures one after another, a key for any order of yours |
| What moves | the turning earth with its day and night, a solar system, a galaxy, stars, an aquarium, a fireplace, a lava lamp, rain, snow, waves, the Matrix, an hourglass, fireworks, a strand of DNA |

Each stands as a figure, a ring, a bar, a graph, columns, a list, words or a clock with hands, wherever that makes
sense (`widget_face.rs`). Up to sixteen things fit into one widget. A key in a widget carries out an order of yours,
never a command of the system.

**He changes one by word**, "it" just after it came up, by its name later: "make it prettier" (the next of its
designs), "make the weather widget blue", "show the CPU as a ring", "use bars instead of the rings", "add the humidity
to the weather widget", "take the wind out of it", "put the graph below the numbers", "make it wider", "make the text
bigger", "call it Machine room", "make it red above 80", "refresh it every minute", "show it without the frame". "Change
it back" takes back one change after the other.

**The widget studio** (`gui_widget_studio.rs`) does all of that by hand: "open the widget studio", "edit the weather
widget", the mark with two sliders on a widget, or a widget's name on the phone's page. Your widgets and everything one
can show stand on the left, the one in work in the middle, its parts and its look on the right. It fits the phone and the
iPad as well. What its keys do goes the same way as your words, so "undo that" takes it back.

On the TV the page draws clocks, figures and rows by itself; everything else comes to it as a picture that the PC draws
for its screen (`widget_picture.rs`), ten times a second where something moves.

**One he has nothing ready for he builds from an answer.** "Make a widget that shows my ping", "a
widget with a quote of the day": he first looks for the answer among all he can tell you himself (the timetable,
mail, the ping, the moon, the price of a coin or a share) and asks that again every five minutes; else he looks it up on the web and lets his
language model read the figure out of what he found, every 45 minutes. Only a figure that stands in that text
goes on the widget. If he finds nothing sure, he says so and takes it down. A quote or a motto he writes himself.
What a widget asks himself never goes to the web instead. After three failed looks a widget turns pale: what it
shows was true before. While a game is in front, none of these asks the language model.

## Widgets by voice

Notes, lists, clocks and charts go up without the language model: "add a note saying call Tom at
5", "make a shopping list with milk and eggs", "add butter to my shopping list", "check off milk",
"start a stopwatch", "pause the timer", "show me a CPU chart". "The note", "the timer", "the list"
mean the latest one of that kind. "… in a new window" gives a note a window of its own, and "close
the note" closes that too. "What's on the board?" names his board, blocks, windows and widgets.

"Count down to New Year" opens a clock with the time that is left: seconds on the outer ring, minutes
and hours on the two inside it. The last ten seconds stand large and he counts them aloud (they tick while his
voice is muted); at midnight fireworks go up for a minute and a half over the year's figures, with their sound,
and he wishes a happy new year. On the last day of the year "start the countdown", "show me the countdown" and
"count down the last ten seconds out loud" mean the same; by itself it never opens. On the TV the countdown stands over your music, which plays on and
gets quieter while he counts.
"Wish Max a happy new year at midnight" waits until then and asks before the message goes out.
"Show me fireworks" has them at once, "stop the fireworks" ends them. "When does the new year start in
New York?" and "when is it midnight in Tokyo?" are answered with the time it is here then, and "where is
it already 2027?" with the places midnight has reached and the next one. "Add learn
guitar to my New Year's resolutions" keeps them as a list of their own, and "what are my New Year's
resolutions?" reads it.

"How was my year?" ("wie war mein Jahr?", "recap of the month", "how has my week been?") opens a window that
looks back: rays round a clock for the hours in which you spoke to him, a strip with every single day, and
beside them the days in a row, the busiest one, the time at the screen, the games, the songs and the games of
chess. Under the pointer an hour or a day tells its own number. In the first days of a new year or month the
one just over is meant; "last year" and "last month" always are. "How many orders did I give you this year?" is
answered without the window. It counts what is kept anyway, and nothing of it leaves the PC.
After a timer rings, “Thank you, can you close that window?” dismisses that timer. “Close all
windows” clears finished timers along with his other cards. Running and paused timers and your
lists stay open. Start on a finished timer runs it again for the original duration.

"Put a note on my screen: call mom at 5" ("leg mir eine Notiz auf den Bildschirm: …") puts the
note on the desktop in light, a card of its own that stays across restarts until you say it is
done ("done with the mom note": a word or two of it is enough), close its window, or say "take all
notes off my screen".

Questions are looked up, not guessed at: "is Firefox open?", "läuft Discord?", "is the mixer
open?", "how long is left on the timer?", "is my mic muted?", "why is it so quiet?", "are you in
orb mode?", "did you mute Discord?". And a plain question only reads: whatever the language model
reaches for beyond reading ("what happens if I close Firefox?") is left undone and it is told so,
and a question about the PC's power ("should I lock my PC?") never starts it. "How do I mute
Discord?" and "should I close Firefox?" are answered with the words that do it, and do nothing;
"what happens if I close Firefox?" says what closing it costs; "what is orb mode?" and "what does
the mixer do?" are told as they are.
"Can you close Firefox?" and "would you mind opening the mixer?" are orders in good manners and
are carried out. A thing he is told not to do stays undone: "don't close it", "schließ das nicht",
"don't open Discord and Spotify", "lösch den Wecker nicht" get a plain "I'll leave it as it is" (`typos::held_off`).
Where a second clause says what he is to do instead, he does that: "don't turn off the TV, turn off the
lights", "nicht Discord, sondern Spotify öffnen". And what is to stay as it is falls away: "close Discord,
not Spotify", "not the PC, turn off the TV", "cancel the timer but not the alarm", "leave the lights on and turn off
the TV", "close all apps but keep Discord open". "Leave it as it
is" and "do nothing" change nothing.

"Close it" means the last thing of his that came up (a window, a widget, the mixer, the Theme
Studio) and only then the program the conversation is about. "Get rid of that" (or "weg damit")
is about his own things alone: with none up he says so, and no program is touched.

## PC power

"Shut down my PC" (or "put my PC into shutdown mode") and "restart the whole system" ask once and
run on a yes within 30 seconds; anything else said meanwhile calls it off. "Put my PC to sleep"
and "lock my PC" run straight away. A "yes" that comes after the question has lapsed runs
nothing, and for two minutes he says that it lapsed. "What happens if I restart my PC?" is told
what that does (what closes, what is lost), "how do I shut down my PC?" the words that do it, and
none of these questions starts anything.

With a time, each of them waits for it: "shut down my PC in half an hour", "put the PC to sleep at
23:00", "fahr den PC um halb elf herunter", "lock the PC in five minutes". He asks about the time
you named, and after your yes it stands among what is scheduled. A minute before, he says so and a
card shows it: "no", "cancel the shutdown", "leave the PC on" or the card's Cancel stop it, "yes"
does not wait for the minute, and nothing else you say touches it. Saying nothing means yes, for
you have said it already. If the PC slept or he was off at that time, it is told and not done late.

In a sentence with other orders the PC's power comes last: "set an alarm for 7 and put the PC to
sleep" sets the alarm first, "close Discord and shut down my PC" closes Discord and then asks. With
the time in front it is said of all of them: "in half an hour pause the music and lock the PC". So it is
where one verb stands for both: "open Discord and Steam at eight".

One verb is enough for several things: "turn off the music and the lights", "close the weather and the
calendar", "mach Discord und Steam zu". And one order may name two times: "wake me at eight and at nine",
"remind me at eight and at nine to take my pills", "a timer for ten minutes and one for twenty", or two
errands: "remind me at 5 to feed the cat and at 7 to take out the trash".
"Remind me tomorrow morning to take an umbrella if it rains" is only told when rain is forecast for the
twelve hours after it. "Close the game in ten minutes and shut down the PC" means both in ten minutes.

If something would be cut short he says so: "Sir, a download is still running. Shall I shut down
regardless?" "No, when it's done" is an answer: he waits for the download (or the build) and then
shuts down.

"Turn off the screens" ("schalte die Bildschirme aus") makes all your monitors dark while the PC
goes on, also "in ten minutes" or "when the film is over". The mouse or a key brings them back, and
so does "turn the screens back on". One of them goes dark alone when you name it: "turn off the left
monitor", "black out the side monitors", "turn off all monitors but the main one". The desktop has
no switch for that, so he lays black over it and turns its brightness down as far as it goes. A
click on it or "turn the left monitor back on" lights it again, as bright as it was. "When I play,
turn off the side monitors" does it for every game.

### When this is done, do that

An order can wait for something to happen instead of a time, said before it or behind it:

- "When the download is done, shut down the PC", "fahr den PC runter, wenn der Download fertig ist":
  what your browser is fetching into the Downloads folder and what Steam is fetching, all of it.
- "When Example Quest is downloaded, start it": one Steam game.
- "Stop the music after three songs", "play three songs and then stop": this one and two more.
- "Stop the music after this song", "when the film is over, put the PC to sleep": what plays now, in
  any player. Paused in the middle it is not over.
- "When I'm done playing, open the mixer", "after this game …": when the game you are in is closed.
- "When the call is over, play music", "when I hang up …", "nach dem Telefonat …": the call you are in,
  in Discord, a browser or any other program that listens to your microphone for one.
- "When Blender is done …", "when the build is done …", "when the update is finished …": the
  program, the build or the installation that runs now.
- "When GitHub is back up, open it": a website that does not answer now.
- "Wait until the song is over, then open the mixer", "wait ten minutes and then …", "warte, bis der
  Download fertig ist, und …" is the same order said the other way round.
- "When the pasta timer is done, play music": one of your running timers.
- "When everything is done, shut down the PC": the downloads, else the build or the installation.

The whole sentence waits: "pause the music and shut down the PC when the download is done" does
neither now. He answers with what he waits for and asks nothing more; the PC's end is announced a
minute before, with the same ways out as above. "What is scheduled?" lists such an order, "cancel
that" and "cancel everything scheduled" drop it. If there is nothing to wait for (no download, no
game) he says so and plans nothing. If the download is cancelled, the order is called off and he
tells you; one that is only stuck he goes on waiting for, seven days at most. Started anew (a new
version) he waits on; gone for more than ten minutes he no longer does, and says so. "When Discord closes, mute the music" stays a rule for every time, and so
does "when I start Terraria, open Discord", though he knows no program of that name (he says that he
does not); a game counts by its own name, whatever its program is called (Minecraft's is "java"). "The
next time Discord closes, …" and "wait until I'm back, then play music" are for once. The moment may
stand in front or behind: "lock the PC when I close Discord", "turn on do not disturb whenever I play",
"lower the music when Discord starts". Where he cannot tell the moment ("pause the music when the ad
comes") he says so and asks whether to do it now; "when you're done", "if possible" and "when you have a
minute" are only polite. Spoken German is written out first ("mach ma lauter", "in ner Stunde", "kannste"),
and so is what the ear writes by its sound ("on mute", "shut the music of"). What you tell of yourself is no order: "I always pause the music when somebody
calls", "I turn off the PC when I go to bed". "When I turn on the PC, open Discord and Steam" ("open Discord
at startup", "wenn ich mich anmelde, …") he does each time you have logged in, a few seconds after he is up
himself, however often he is restarted later; if he is started by hand hours later, he leaves it.
"Take a screenshot every ten minutes", "every hour, turn on night light" and "alle zwei Stunden pausiere
die Musik" are rules by the clock: every ten minutes means on the hour, at ten past, twenty past and so
on. He does it without a word each time. "Until six" and "for the next hour" end it, "undo that" and
"stop taking a screenshot every ten minutes" as well, and it stands among your rules. The PC's power he
still only asks about: "lock the PC every hour".

The quick settings run straight away too: "turn off the Wi-Fi", "Bluetooth on", "airplane mode
on" (every radio off), "switch to high performance mode" (or balanced, or power saving: Windows'
power plans, of which many PCs have only Balanced) and "switch to dark mode" (or light:
the desktop's apps and taskbar; "for an hour" puts your colours back after it). "Dark mode" alone is still his own look.

"Keep the PC awake for two hours" (or "don't let the PC sleep until 6 pm", "keep it awake",
"lass den PC zwei Stunden wach") keeps the PC from sleeping until then, through Windows' own
`SetThreadExecutionState`; "keep the screen on" holds the screen on as well. It ends by itself, or
at "let the PC sleep again", and "what is scheduled?" tells until when. It lasts while he runs.

## Desktop settings by word

The settings changed most are changed at once, without the language model, and read back to be
sure: "move my taskbar to the top", "make my taskbar hide itself", "make my terminal font 14",
"make my terminal 30 percent transparent", "turn on night light", "Nachtlicht an". "Is night
light on?" only reads. "Undo that" puts the old value back. Say "taskbar" (or "Plasma panel") for
the taskbar: any other "panel" is one of his own windows, and "clock with seconds" is his own clock
on the desktop.

- **On KDE:**
  - the taskbar: where it stands, hiding itself, height, floating, width, see-through and alignment;
  - the clock's seconds, night light and how warm it is ("make night light warmer"), animations, opening files with one click, and when the screen locks itself;
  - the title bars of maximised windows ("hide the title bars of maximized windows");
  - the mouse: its speed ("make my mouse faster", "my mouse is too slow"), acceleration, the pointer's size, the wheel's speed and
    which way it scrolls ("reverse the scroll direction"), for every mouse that is plugged in;
  - notifications: where they come up ("move the notifications to the top right") and for how long;
  - the hot corner that opens the overview, and Num Lock when you log in;
  - the terminal Plasma starts (kitty or Konsole): its font size, and kitty's see-through;
  - do not disturb ("turn on do not disturb", "is do not disturb on?", "turn off my notifications", "don't bother me until six", "lass mich eine Stunde in Ruhe"): Plasma's messages wait until you turn it off again, or as long as you say ("do not disturb for an hour", "turn off notifications until six"): Plasma ends that by itself, also while he is closed.
- **On Windows:**
  - the taskbar's alignment and hiding itself;
  - the clock's seconds, file extensions and hidden files;
  - Windows Terminal's font size and see-through;
  - the mouse's speed and acceleration, the pointer's size, and how long notifications stay;
  - do not disturb: Windows' own messages stay away until you turn it off again.

Each setting is a recipe in `assets/pc_settings.json`: where the setting lives, the words for it
and its values. A new one needs no code. Anything else about the desktop goes to the Workshop,
which finds the setting's file and asks before it changes it.

## Programs from GitHub

"Install that on my screen" with a GitHub page open, "install https://github.com/owner/project",
"install the link I copied", or only a name: "install LocalSend", "installiere Obsidian". He finds
the project, works out how it gets onto this PC, installs it and checks that the PC has all it needs
(a program of the terminal he also starts once).

- **Finding it.** On the screen he reads the browser's window title, then the addresses in sight,
  then the page's name. A name is looked up with GitHub's search ("rip grep" is ripgrep). Where it is
  not plain which project is meant, or the project is little known, he says whose it is and asks.
  "Yes" or "install it" is the answer, and it may come late: the window keeps the question, with
  a key that opens the project's page.
- **Installing it**, the first way that works:
  1. the release's file for this system and processor, checked against GitHub's checksum: an
     AppImage, an archive, a bare program, on Windows also a setup (run quietly where its kind is known);
  2. Flathub or the system's own package of the same project (pacman, after KDE has asked for the
     password), on Windows winget;
  3. another distribution's package, unpacked;
  4. its source: Cargo, Go, npm, Python, CMake, Meson, configure, make or a script. Missing tools and
     libraries come from pacman. Building runs at the lowest priority and waits while a game runs.
- **Where it goes.** A folder of its own (`~/.local/opt/<name>`, on Windows
  `%LOCALAPPDATA%\Programs\<name>`), a launcher in `~/.local/bin` and, when it has windows, an entry in
  the applications menu. A command the system has already is not shadowed: his is `<name>-github`.
  A program that is on the PC already he asks about first, and what was there before him he never
  takes off.
- **The window** shows each step, how much of the download or the build is there and how fast it
  comes, and what the tools print. STOP ends it and leaves nothing behind; a version that was there
  before comes back. When it is in, OPEN starts it and REMOVE takes it off again.
- **What cannot be installed he says, and why**: made for macOS only, a library and no program, a
  web app for a server, something the PC lacks, or the line the build ended with.

"Install Blender and call me when it's done", "install Blender, then shut down the PC", "installiere
Blender und fahr danach den PC runter": what follows waits until the program is in, and is called off
when it could not be installed. "… and open it" starts it.

"How far is the installation?", "stop the installation", "what have you installed?", "update
LocalSend" and "uninstall LocalSend" (he asks first, and leaves alone what he did not install) work by
voice too. He asks GitHub without an
account, which allows 60 questions an hour: enough for a dozen installations.

## The Workshop

What no tool of his does, and coding, goes to his workshop: "code me a pomodoro timer app in
Rust", "fix the failing test in my project", "programmier mir ein Spiel". An order he simply has
no tool for is offered first ("I have no tool for that, Sir. Shall my workshop try it?") and starts
only on a yes; a coding order starts at once. The workshop is a
coding model on the PC (Ornith-1.5-35B-A3B, MIT licence). It works step by step, with tools to:
- read, search, write and edit files, and run commands;
- search and read the web;
- keep a plan;
- use his own tools and the desktop settings.

Only the job's web searches leave the PC.

- **It asks before every change.** It reads and plans freely, then asks: "May I edit two files and
  run cargo test, Sir?", with the change shown in its window. Answer "yes", "yes to all" or "no",
  with what to do instead ("no, use tabs"); German works too. "Yes to all" means no more questions
  this job, except for what cannot be undone: deleting, pushing, installing, root.
- **Other orders:**
  - "How far are you?", "pause the job", "stop the job" and "open the workshop".
  - "Also add a pause key" adds to the job at work, or the last one.
  - "Plan only: …" gives a plan and changes nothing.
  - "Undo that" takes back every file the job changed.
  - "Give me the file" (or "send me the code", "where are the files?", "gib mir die Datei") puts
    the files the last job wrote on your desktop, in a folder named after the job, and opens it.
- **How it works.** It first settles what the task is and when it is done, asks once if the order
  is unclear, runs what it built to check it, never calls something done it did not test, and
  tries another way instead of the same failing step. Its report says what it checked and lists
  the files.
- **Its window** shows:
  - the task, where the engine runs and how fast;
  - the plan, and every step (folding open to its output or change);
  - the question with YES, YES TO ALL and NO;
  - its report, the files it wrote and TO MY DESKTOP;
  - a line to add to the job.
- **Its folder** is the one named; a new app ("code me a …") gets a folder of its own in
  `JAI-Projects` in your home folder; otherwise the project open in VS Code; otherwise the one he
  last worked in; otherwise home. `AGENTS.md`, `CLAUDE.md` or `JAI.md` there are read first.
- **What worked is remembered.** After a job of several steps, what worked is kept and offered to
  the next job like it.

**The model** is fetched once, after a yes, and is chosen by the PC's memory:

| Memory | File | Size |
|---|---|---|
| 24 GB or more | APEX I-Mini | 13.5 GB |
| 16 GB (a Raspberry Pi 5) | IQ2_XXS | 10.3 GB |
| Less | none: desktop settings only | |

`workshop_model` in `jai_config.json` names another GGUF file instead. The model and its prompt
cache live in `workshop/` beside J.A.I. (`~/.local/share/jai/workshop` on Linux).

**Games come first.**
- While no game runs and the graphics card has 3 GB free, as much of the model as fits goes on
  the card, leaving 1.5 GB free. This uses llama.cpp's Vulkan build, 37 MB, fetched on the first job.
- When a game starts (one he knows, a Windows game under Wine or Proton included, or the card's
  free memory falls under half a gigabyte), he stops the engine within seconds and the job waits.
  After the game it goes on by itself.
- "Keep working" during a game lets it go on with the processor alone, at idle priority, so the
  game keeps every core it needs.
- After 15 minutes without a job (`workshop_idle_minutes`) the engine is unloaded, so it holds
  nothing while idle.

**How fast**, measured on 2026-12-08 on a PC with an i7-10700F, an RTX 3060 Ti (8 GB) and 32 GB,
with five test jobs: a new Rust program, a failing test, a rename across three files, a font in a
config file, and a plan. All five succeeded each way.

| | On the card | On the processor | Beside Fortnite, "keep working" |
|---|---|---|---|
| Model | APEX I-Mini | APEX I-Mini | IQ2_XXS |
| Video memory | 4.5 GB (1.4 GB stays free) | none | none |
| Memory | about 12.5 GB, most of it the model file | about 14 GB | under 12 GB |
| Reading | about 180 tokens a second | 30–50 | 15–20 |
| Writing | about 22 tokens a second | about 8 | 2–5 |
| A job | 20–45 seconds (the first, with loading: 3 minutes) | 1–4 minutes | 2–16 minutes |

The engine loads in 8 seconds from an SSD. Its system prompt and tools are read once and kept on
disk (about 240 MB), so later jobs start from them. Beside a game the engine only gets the
processor's spare time, so letting the job wait for the game's end is usually quicker. The
Raspberry Pi's model ran here inside a 12 GB memory limit; on a Pi itself it is not yet tested.
Desktop settings by word take about 30 milliseconds, and "undo that" as long.

## 3D printing

"Open my 3D print desk" opens a separate window with a first-print checklist. The profile is for
the [ELEGOO Centauri 2](https://global.elegoo.com/products/centauri-2) with a 256 × 256 × 256 mm
build volume and a stock 0.4 mm nozzle. Use the profile for the exact printer, plate, nozzle
and filament in [ELEGOO Slicer](https://eu.elegoo.com/blogs/3d-printer-user-guide/how-to-use-elegoo-slicer).
Calibrate following the printer's prompts. [Ventilate the workspace](https://www.cdc.gov/niosh/bulletin/2024/safe-3d-printing.html)
and keep clear of moving and hot parts.

| Try saying | What happens |
|---|---|
| "Will 300 by 20 by 20 mm fit my printer?" | Compares the part with the bed and height, tries each face and a 45° turn, then checks room for a 5 mm brim. |
| "What about 80 percent?" or "What if I lay it flat?" | Rechecks the displayed dimensions. The file stays unchanged. He reads measurements in digits or words, like "a hundred by sixty by thirty millimetres". |
| "Check my latest STL" | Measures it in millimetres. On smaller meshes he also checks edge pairing and estimates enclosed volume where possible. |
| "Make a 100 by 60 by 30 mm parts tray" | Saves a new open-top STL with 2 mm walls and floor in `Documents/JAI Models`. Those are outside dimensions. |
| "My PLA spool has 350 grams left at 20 euros per kilo" | Records the net weight and optional price. With a scale, try "My PLA spool weighs 540 g, empty spool 190 g". |
| "Check my latest G-code" | Reads slicer comments for profile, time and filament. He flags mismatched profiles and leaves your stock unchanged. |
| "How much will 45 grams of PLA cost?" | Uses your price and tells you how much would remain. "I used 24 grams of PLA" records real consumption. |
| "It costs 18 euros per kilo" or "What about 30 grams?" | Recalculates the open filament estimate for 75 seconds after a quote or a single-material slicer estimate. Trial prices and amounts leave the stored spool alone. |
| "Show my filament stock" | Lists the current spool for each of PLA, PETG, TPU and PLA-CF. “PLA CF” and “PLACF” both refer to PLA-CF. |
| "My first layer is not sticking" | Shows checks for [adhesion](https://help.prusa3d.com/article/first-layer-issues_1804). You can also ask about [warping](https://help.prusa3d.com/article/warping_2011) and [stringing](https://help.prusa3d.com/article/stringing-and-oozing_1805). |

"Latest" searches Downloads and `Documents/JAI Models`. You can give the full path to an
`.stl` (up to 64 MiB) or text `.gcode` instead. Check the original units, supports, brim and
clearances in the slicer. A bounding box can overestimate the footprint of an irregular part.
The desk reads estimates only. It never runs G-code or sends a print.

**The printer on your network** (`printer_link.rs`). "How's the print going?", "how long until the
print is done?", "what layer is it on?" and "how hot is the nozzle?" ("wie weit ist der Druck?") ask
the printer itself. "Pause the print" and "resume the print" do so at once, "stop the print" asks
first. "Tell me when my graphics card is over 80 degrees" ("warn me if the processor gets hotter than
90 degrees", "… when my memory is 90 percent full", "… when the GPU cools down to 50 degrees") tells
you once, the moment it is so. "Tell me when the print is done" looks every half minute, and also tells you when it stands
still halfway, out of filament say; "when the print is done, turn off the desk lamp" waits for it
with an order. He never starts a print.

This is made for ELEGOO's second generation (the Centauri Carbon 2, and the Centauri 2 so far as it
speaks the same), after what the
[elegoo-homeassistant](https://github.com/danielcherubini/elegoo-homeassistant) project found out: a
call on UDP port 52700 finds the printer, and it runs an MQTT broker of its own on port 1883. The
printer has to be in LAN mode, which its own network settings switch on. Where it shows an access
code there, type that in the integrations hub under 3D printer; it is kept in the vault. Nothing
leaves the home network.

## ESP32 workbench

1. "Detect my ESP32" or "Open the ESP32 workbench". With one positively identified board,
   he selects it automatically. For a USB bridge or several devices, choose the correct board
   **and** port. "Use my ESP32-S3", "select ESP32 port 2" and "select ESP32 board auto" work too.
   You can design and compile without a board attached.
2. "Show the ESP32 wiring for a DHT22 and an OLED" or "write an ESP32 program for a button
   and an LED". Choose the parts you actually have. The wiring checklist, source and required
   libraries come from the same pin assignments. Try "add a button to it", "move the LED to
   GPIO 27" on a WROOM or "remove the button from it". Adding parts keeps the existing pins
   on the same board. Review all pins whenever the board changes.
3. "Save my ESP32 sketch" writes a new project with `Wiring.txt` under `Documents/JAI ESP32`.
   "Compile my ESP32 sketch" uses Arduino CLI. The serial monitor speed is 115200 baud.
   "Load my ESP32 sketch" followed by the full path opens an existing `Project/Project.ino`.
   Review the entire folder, including its other source files. For other modules or custom logic,
   say "Write a custom ESP32 program …" or "Extend my ESP32 project …" to use the Workshop.
4. "Prepare the upload to my ESP32" compiles an image for review. Check the code, board and
   USB device. Disconnect motor power. Close any serial monitor using the port. **Flash**
   replaces the firmware on the chosen board. Only that button starts the
   [upload](https://docs.arduino.cc/arduino-cli/commands-reference/arduino-cli_upload).
   The review expires in five minutes. J.A.I. checks the port again and asks Arduino CLI to
   verify the upload. A USB bridge without a serial number may look identical after a swap.
5. "Open the ESP32 serial monitor" or press **Serial**. Select the board and USB port and
   press **Connect**. Opening the port can restart a board. Disconnect motor power first.
   The monitor reads at 115200 baud and sends no commands. On the [S3](https://docs.espressif.com/projects/esp-dev-kits/en/latest/esp32s3/esp32-s3-devkitc-1/user_guide_v1.1.html)
   and [C6](https://docs.espressif.com/projects/esp-dev-kits/en/latest/esp32c6/esp32-c6-devkitc-1/user_guide.html)
   DevKitC-1, use the USB-to-UART connector for the starter sketches. The Button sketch
   reports **Released** and **Pressed**. The DHT22 shows separate temperature and humidity
   graphs. A bare number on a line works for a custom sensor. Recent output stays in memory
   only, up to eight lines and 60 samples per measurement. **Disconnect** keeps the display
   for inspection. "Close the ESP32 serial monitor", changing the target, starting an upload
   or closing the workbench releases the port and clears the display. For sending commands,
   disconnect J.A.I.'s reader first and use an external serial terminal.

**Board profiles** cover [ESP32 DevKitC with WROOM](https://docs.espressif.com/projects/esp-dev-kits/en/latest/esp32/esp32-devkitc/user_guide.html),
DOIT DevKit V1, [ESP32-S3 DevKitC-1](https://docs.espressif.com/projects/esp-dev-kits/en/latest/esp32s3/esp32-s3-devkitc-1/user_guide_v1.1.html),
[ESP32-C3 DevKitM-1](https://docs.espressif.com/projects/esp-dev-kits/en/latest/esp32c3/esp32-c3-devkitm-1/user_guide.html),
[ESP32-C6 DevKitC-1](https://docs.espressif.com/projects/esp-dev-kits/en/latest/esp32c6/esp32-c6-devkitc-1/user_guide.html)
and [Arduino Nano ESP32](https://docs.arduino.cc/tutorials/nano-esp32/cheat-sheet/).
Nano builds use GPIO numbering. The generated sketches use the D and A labels.
Check numeric pin constants in imported sketches before using this mode.
For a Nano upload, connect just one Nano and select its detected port. The DFU uploader
identifies that model by its USB product ID.

| Module group | Built-in projects and parts |
|---|---|
| Controls and lights | Button, LED, potentiometer, photoresistor, passive piezo, WS2812B |
| Environment | DHT11, DHT22, DS18B20, BME280, BMP280, AHT20, SHT31, BH1750 |
| Displays and time | SSD1306 and SH1106 I²C OLEDs, DS3231 |
| Movement and distance | SG90 positional servo, DRV8833 DC motor driver, MPU6050, HC-SR04, VL53L0X |
| Diagnostics | I²C address scanner |

**Disconnect power before wiring.** Follow the wire list by header label and check the
specific breakout's pinout and ratings. Use 3.3 V logic and a shared ground. Follow the
[HC-SR04](https://learn.adafruit.com/distance-measurement-ultrasound-hcsr04?view=all)
divider and [WS2812B](https://learn.adafruit.com/adafruit-neopixel-uberguide/best-practices/)
level conversion instructions. Use separate, correctly rated supplies for servos and
[DC motors](https://learn.adafruit.com/adafruit-drv8833-dc-stepper-motor-driver-breakout-board/pinouts).
Motor examples wait for a serial command. Test them unloaded.

**Toolchain setup.** Install [Arduino CLI](https://docs.arduino.cc/arduino-cli/installation)
on the PATH for J.A.I. (Arch package `arduino-cli`). Install the Espressif package and
libraries once with internet access. With the packages present, generated projects build
locally on Windows and Linux. These are the versions of the CLI and core used to compile
the examples, Arduino CLI 1.5.1 and esp32:esp32 4.0.0.

```
arduino-cli core update-index --additional-urls https://espressif.github.io/arduino-esp32/package_esp32_index.json
arduino-cli core install esp32:esp32@4.0.0 --additional-urls https://espressif.github.io/arduino-esp32/package_esp32_index.json
arduino-cli lib update-index
arduino-cli lib install --no-deps --no-overwrite "Adafruit BusIO" "Adafruit Unified Sensor" "Adafruit GFX Library" "Adafruit SSD1306" "Adafruit SH110X"
arduino-cli lib install --no-deps --no-overwrite "Adafruit AHTX0" "Adafruit BMP280 Library" "Adafruit BME280 Library" "Adafruit SHT31 Library" "DHT sensor library" "Adafruit MPU6050"
arduino-cli lib install --no-deps --no-overwrite "Adafruit NeoPixel" "Adafruit_VL53L0X" "BH1750" "RTClib" "Esp32RmtOneWire" "Esp32RmtDs18b20"
```

## Undo

"Undo that" (or "change it back", "put it back", "mach das rückgängig") takes back the last thing
he changed of his own, for ten minutes after it: a volume, a window or widget of his that opened
or closed, the look and layout of the HUD (what you have set by hand since stays), the music he
stopped or skipped, a file he edited, an alarm, reminder or appointment. "Cancel that" does the same within a minute and a
half of it; otherwise it only stops him. One step, the latest; a second "undo that" finds nothing
rather than redoing. An order you put off that fell due while the PC slept or he was off is not
carried out late: he tells you of it. Windows of your programs that he moved, sized, tiled or
minimised go back to where they stood, and a program he closed is opened again (not what you had
in it). A sent message does not come back this way. "What did you just
do?" tells his last actions as they went, and "what's new?" what this build does that the last one
did not.

An order from one time to another ("do not disturb tomorrow from eight to ten", "block YouTube from four
to six", "every day from nine to eleven, keep the PC awake") begins at the first and ends at the second.

An order he can take back may say for how long, or until when: "make the HUD red for an hour", "set
Discord to 20 percent for half an hour", "turn on night light until six", "play jazz until it gets
dark" (the music pauses then), "mach das HUD für eine Stunde rot". It is done now and put back by itself when the time is up: only what that order changed,
and what Sir changed since stays. The end may also be something that happens: "mute Discord until
the film is over", "do not disturb while I'm playing", "mute the music
until the call is over", "turn the lights off until the download is done", "pause the music until the timer rings", "nicht stören, solange der Film läuft", or you ("mute me until I'm back": away from mouse and keyboard for a minute, then there again). When there
is nothing of the kind (no film plays), he says so and changes nothing. These ends are listed in "what is scheduled?"; "cancel that"
keeps the change, "undo that" puts it back at once. Orders with a time of their own keep it
("mute for ten minutes", the sleep timer, timers, "keep the PC awake for two hours"). A restart changes none of it;
what fell due while he was off is put back as he starts, unless it would set something going (music, a lamp) long after.

## Phone page

"Pair my phone" shows the code; the page then opens in the phone's browser, in your PC's colours, and
can stand on the home screen like an app.

**It is yours alone.** The page asks for the name and the password of your account, the one you made
on the PC (Accounts), once per phone and browser; after that the phone stays logged in. A link by
itself opens nothing. What the phone keeps is a key in a cookie that no script can read and no other
page can use, and J.A.I. keeps only its fingerprint. Wrong passwords are counted: a handful for one
name within ten minutes, and thirty a day from outside your home, whoever they come from; then the
door is shut for a while, out there alone: at home you get in all the same. The PC notes quietly when a phone logs in. More, Settings, Logged-in devices lists them
and logs one out, or all but this one; so do the Accounts window and "log out all my phones". Friends
with an account of their own get their own page, without your PC's keys.

Four screens, by a tap below or a swipe:

- **Talk:** his core as it stands on your PC (the same drawing code, compiled for the browser:
  `web/`, `assets/core.wasm`). Tap the round key and speak: he answers when you stop. Held, it listens
  until you let go. He answers in his own voice, made on the PC sentence by sentence; the phone's own
  voice only steps in when that one doesn't come. "Hands-free" makes the phone his ear in another room
  ("listen through my phone" switches it on, "stop listening through my phone" off): his name counts
  there, and so do two claps, a snap of the fingers and a knock, where a rule or a protocol waits on them;
  what holds none of these is thrown away. In Safari or Chrome he goes on listening while another app is in
  front. A page opened by its icon on an iPhone's home screen loses the microphone then
  (the phone's rule, not his): the page says so and offers the way into Safari, where you log in once. A
  call, or an app that wants the microphone or the sound for itself, stops him until his page is in front
  again. Where your PC hears you as well, an order is carried out once. In a loud room the phone sends up
  to 80 MB an hour, so leave it to your Wi-Fi.
- **Touch:** your fingers steer what stands on the PC's screen or on your TV; two keys at the top switch
  between them. On the PC the phone is a touchpad with a keyboard: drag to move the pointer, tap to click,
  two fingers scroll, and two that open or close make a page, a map or a picture there larger or smaller.
  On the TV it is the remote: a swipe moves the choice, a tap is OK, two fingers go back, or up and down for
  the volume. A view of his (the Earth, a picture, a 3D model, his mind) has a key of its own on the side of
  the screen it stands on: one finger drags, two zoom, twist and tilt, two taps go closer, and "To the TV" or
  "To the PC" moves it over. "Earth" opens the Earth there. While you steer, the TV shows
  single pictures that come at once instead of the film, which is about a second behind.
- **Control:** what plays, with its cover, its place in the song and the keys for it; the keys for
  your TV; his windows (below); lock, sleep, wake and your protocols; your widgets.
- **More:** files to and from the phone, your lists, a note, the scanner, colours for the
  phone alone, the phones that are logged in, and a new password (every other phone then logs in again).

**His windows on the phone** (`gui_far.rs`). Control, Windows lists what is open and what he can open there:
the Earth, your home network, the disk map, chess, your clips, the mixer, the settings, the Feature Lab, these
changes. A tap brings the window over; "show me the Earth on my phone" does the same by word, and what you ask
for on the page itself opens on the page. The PC draws it anew for the phone, upright and as fine as the phone's
own screen: what stands side by side on the PC stands one below the other, and every key is large enough for a
finger. Drag, zoom with two fingers, press long for the right mouse button; a tap into a text field brings the
phone's keyboard. What opens from inside a window ("how it works" in the changes) lies over it, and the phone's
way back leads to the first. A window stands on one screen at a time. The keys above it send it to the TV or back to the
PC, "Back" closes it, or gives it back to the PC if it came from there. Whatever only makes sense at the PC stays
there: accounts, sign-ins, the voice set-up, target practice. So do the pictures of your cameras. A line of the phone network shows it a little coarser
while something moves, and sharp again as soon as it rests. Every window fits the low page of a browser with its bars
showing as well as the whole screen of the page on your home screen, upright and sideways; "close it", said to
the phone, closes the one that stands there and nothing on the PC. (For the workshop: with `JAI_LAYOUT=1` the log
names whatever a window cuts off or lays over something else on a far screen.)

**On an iPad** (or another tablet, a laptop, a phone held sideways) the page has a layout of its own: the four keys
stand at the left side with his core above them, and what has room stands side by side: his core beside your talk,
where a line to write in is always there, the cover beside the music's keys, the remote beside the TV's apps, the
settings of More in two columns. In a narrow half of a split screen it is the phone's page. His windows are drawn
for the iPad's size too: a phone gets one thing below the other, an iPad held sideways gets them beside each other,
as on the PC, a report's cards in two or three columns. "Show me the Earth on my iPad" and "let me listen to the music on
my iPad" name it; "on my phone" means the phone. With a keyboard and trackpad on the iPad, two fingers scroll and
zoom on the touch page and in his windows. Open the address that "pair my phone" shows in its browser and log in
once, as on the phone.

**The PC's sound on the phone.** The switch "Listen on this phone" (Control, Music) or "let me listen to
the music on my phone" sends what the PC plays there: the music player's sound, or while it is silent
that of every other program. It is an MP3 stream of 192 kbit/s, about 86 MB an hour, taken from the
programs themselves: neither the PC's volume nor its speakers matter. It goes on with the phone's
screen off, and the lock screen shows the song and its keys. It begins at once; a browser keeps it two
or three seconds late, the app (below) half a second. When the
line breaks (from the Wi-Fi into the street) the page asks for it again by itself. An iPhone starts
sound only after a tap, so by word alone it may ask for one. A phone you log out stops within seconds.

A phone whose browser draws no WebGL gets a plain ring in the core's place; all else works there.

The mobile page is served over HTTPS and reached through a tunnel. Without any setup that is a
Cloudflare quick tunnel whose address changes on every start. For an address that never
changes, set a permanent address in the Integrations hub (Quick Connections, Worldwide address):
a Cloudflare named tunnel (token plus your own hostname), Tailscale Funnel or your own server.
The free one: install Tailscale on this PC (tailscale.com/download), sign in, and restart JAI.
With the provider on "auto" he takes Funnel by himself; the first time he shows a link to switch
Funnel on for this PC (or run `tailscale funnel 8444` once). The address is then
`https://<pc>.<tailnet>.ts.net` for good, and so is the pairing link. This PC reaches its own
Funnel address through Tailscale itself, so its check proves nothing for a phone outside your
tailnet: the pairing window then says CHECKED INSIDE YOUR TAILNET ONLY and opens the link for
home. A phone with the Tailscale app switched on opens the address anywhere.

On Linux Tailscale serves Funnel only to root or to the user named its operator, and ufw shuts
the phone port to the home network. So the first time you ask for the phone link after Funnel
was refused, JAI asks for your password once (KDE's own dialog, through `pkexec`): it names you
Tailscale's operator (`tailscale set --operator`) and lets your home network (its /24) reach the
phone port in ufw. Until then the quick tunnel stands in at once, instead of after two more
Funnel tries.

## iPhone app

J.A.I. is an app of his own on your iPhone and iPad (`ios/`, its own crate, pure Rust: UIKit through
objc2). Talk, Touch, Control and More with all that lies below it are Apple's own pages: lists in cards, switches, sliders, menus and
fields, large titles, glass keys, a swipe from the edge to go back, text as large as you have it on the phone. They wear J.A.I.'s
colours and faces, and he himself is drawn by the phone's graphics chip, by the very code of the PC. They are there at once, in your
theme, before the PC has said a word. His windows (the Earth, chess, the calendar and all the others) open there too: the PC draws each
for the very screen it stands on, your fingers turn, drag and tap in it, and keys at its top send it to the PC or the TV. On the Touch page
the points of the trackpad rise to a half sphere under each finger and follow it; two that come near each other flow into one
(`ios/src/points.rs`, drawn by the graphics chip, and only while something moves). Under More the
camera reads codes and pages of text, and your workout is logged and drawn. Nothing of a web page is left in the app.
It goes on listening behind other apps and with the screen off, and works without a PC too.

- **Onto the phone (no App Store, nothing to pay):** "pair my phone" ("Handy koppeln") opens the window,
  and its part "As an app on your iPhone or iPad" leads the way. Connect the phone with its cable, unlock
  it and tap Trust; sign in with an Apple ID in that window, and type the six figures Apple sends you.
  J.A.I. signs the app and puts it there (`iphone_app.rs`). What is left the phone lets only you do, and
  the window names it: Settings › General › VPN & Device Management, tap your Apple ID and Trust;
  Settings › Privacy & Security › Developer Mode. Then open the app and log in with your own name.
- **It stays there:** Apple signs an app of an account that pays nothing for seven days. While half of
  it is left, this PC renews the signature by itself over the Wi-Fi at home, or over the cable; nothing
  is installed anew and the app runs on. It looks every five minutes, and whenever you open the app at home (the phone is
  unlocked then). Over the Wi-Fi it has two ways in, the one for a trusted PC and, where a newer iOS keeps that shut, the one
  for developers; both are made ready on the cable the first time. On the first the device calls every few seconds and
  hangs up on whoever does not answer: the PC does, and tries the way before it fetches or signs anything. A new version
  comes the same way by itself, while the app is closed and it has been there for eight hours ("Renew it now" in the window
  fetches it at once). By the way for a trusted PC that works on a locked device too: the PC keeps it awake meanwhile, as
  Apple's own sync does. From ten hours before one of your alarms until an hour after it, while the app waits there for news
  of your alarms, and while a timer runs on a phone, nothing new is put there. Open the app once after an update: only then it
  hears again, while it is closed, of a lesson that is cancelled at night. The window shows until when it holds. Was the phone away from home for a week, the app opens again once it is renewed. The password goes to Apple alone and is not kept; what lies sealed in the vault is Apple's
  token for signing, which holds for a year. After that, or where Apple wants to know you again, "Renew it now" in the window asks for
  the sign-in once more. Where that is needed he says so on the PC, days before the app would end. Apple talks of such things only with a Mac: what a Mac would say of itself comes from a helper
  on the web (`ani.iloader.app`; `mac-ani.jkcoxson.com` where Apple turns that one away), which learns neither your name nor your password. An account that pays
  nothing may have three apps of its own on a phone and make ten names for apps a week. Where another program
  (AltStore, SideStore) holds the last certificate Apple gives it, the window asks whether J.A.I. may take its place; the
  apps of that program open again only once it has signed them anew. (On Windows the
  talk with a phone needs Apple's app Apple Devices; on Linux `usbmuxd`.)
- **Settings** (More, Settings; on the phone page without the app too): which version J.A.I. has on the PC and which the app, until
  when its signature holds, and a key that renews or updates it at once while you hold the phone. Below stand what is this phone's
  own (answers read aloud, colours, logged-in devices, how much of him is on it) and J.A.I.'s own settings: every row of the settings
  window on the PC (`gui_settings.rs`, `for_page`), as the phone's own switches. What you change there holds on the PC at once.
- **Hands-free:** the switch beside the talk key. The phone listens from then on, also behind other apps,
  with the screen off and beside the music it plays; the orange point at the top says so. It cuts out
  sentences and what may be claps, and only those go to the PC, which finds out whether one was for him.
  His answer sounds from the phone. A call or another app may take the microphone away: the switch then
  says "He hears nothing", and he listens again by himself as soon as he gets it back.
- **The bar at the bottom** of an iPhone is Apple's own, in Liquid Glass (from iOS 26 on): the page runs on beneath it. On an
  iPad, and on a phone held sideways, the keys stand at the left side, on a rail of the same glass.
- **Short orders are quick:** he looks at what you have said as soon as you pause (0.4 s), and carries it out if it is a whole
  order. Anything else waits until you are done (0.9 s hands-free, 1.3 s at the talk key).
- **Music:** the page's keys and your words steer what plays on the PC. Where the PC plays nothing and the phone does, "pause",
  "next song" and "louder" go to the phone: to its Spotify, or whatever else plays there. "Play …" opens the song itself there: out of your own
  library, else where the PC finds it (through Sonora); else Spotify opens with the search done. Where it does not start by itself, one tap does it.
- **The phone's music without the PC,** and without any internet: "pause", "go on", "next song", "reshuffle", "play my gym playlist",
  "shuffle my gym playlist", "play Back in Black". Control, Music has the same as keys, and your playlists on Spotify to touch. J.A.I. presses
  the keys of whatever plays, as headphones do, and hands Spotify the playlist or the song (`ios/src/player.rs`); the names and links of your
  playlists and songs the phone took along from the PC. A song plays in a playlist of yours it stands in, since Spotify keeps playlists and
  albums on a phone and no song alone. Spotify tells no app what it has downloaded: so he starts it, listens whether anything sounds, and says
  so where nothing does. A playlist that has played without internet once comes first from then on. To start one Spotify has to come to the
  front, so J.A.I. must be there before it; pause, go on, next and shuffle work behind other apps too. Spotify sleeps after a while
  without music: then it has to be opened for a moment. What plays there no app learns from iOS, not even its name.
- **The PC's sound here:** "Listen on this iPhone" (Control, Music) plays on the phone what the PC plays, also behind other apps and
  with the screen off. The app decodes it itself (`ios/src/mp3.rs`): it begins at once, half a second behind the PC, and a line that
  stutters gets a little more in store each time it ran dry (`ios/src/radio.rs`). The song and its cover stand on the lock screen with
  play, pause, next and previous, and the keys of your headphones and of the Control Centre do the same. (With hands-free on iOS keeps
  the lock screen for other apps.) After a call it goes on where the phone allows that, and headphones that are pulled out pause it. It
  begins by itself only within a quarter of an hour, and never over another app's music. Where the line breaks it is fetched anew, five
  times. Once it is switched off, what played on the phone before may go on, and the app lets the phone rest.
- **Your alarm clock** (the key Alarm; from iOS 26 on). His alarms ring as Apple's own do: in silent mode, in Do Not Disturb and every
  other Focus, on the lock screen, with the app closed and after the phone was switched off and on. The page has what Apple's has: the
  hour, the days it comes back on, a label, the sound, snooze from one minute to fifteen, a switch for each; swipe one aside to delete it.
  The first one asks whether he may ring: allow it. (An app that is hidden or locked with Face ID rings for nobody: that is Apple's rule.)
  It can ring with six sounds of his own (worked out in `ios/tones.rs`), with Apple's alarm, with Apple's other tones where the phone lets
  an app read them, and with any audio file of yours, of which the first 28 seconds ring. A touch on one lets you hear it. How loud it is
  says the phone: Settings, Sounds & Haptics.
  By word it is the same: "wake me at 6:45 every weekday", "make it seven", "no alarm tomorrow", "when is my alarm?".
  There is one list, on the PC and on the phone, and of each alarm the later change counts (`phone_alarms.rs`). What the phone holds rings
  there and not on the PC; one you set at the PC rings there as well while you sit at it. One with music rings on the PC, where the music is.
  An order given at the PC reaches the phone at once while the app is open or listens, else as soon as it runs again. Until then the PC
  rings, and where the phone would still ring by the old hour he tells you to open the app once.
- **Lessons that are cancelled move your alarm.** One with "Sleep in when lessons are cancelled" (a wake-up you set by word has it by
  itself) he holds against WebUntis from fourteen hours before on, every twenty minutes, and every five in the last three hours. Are the
  first lessons cancelled, it rings as much later; is there no school at all, it keeps quiet that day; and what the school takes back he
  takes back too. Your phone tells you of it, as it does of every lesson the timetable watcher finds cancelled; at night without a sound.
  For that the phone has to hear of it in time: open or listening it does at once; closed, the app is woken by the PC the moment there is
  something (`ios/src/night.rs`: a download that the phone carries on while the app sleeps, and that the PC lets end then), from fourteen
  hours before your next alarm on. It takes a PC that is on and has its address in the world; else iOS wakes the app now and then. An app
  you swiped away is not woken at all. Has the phone not heard, the alarm rings at the hour you know.
- **An alarm that goes by your day** (New alarm, Adaptive; `smart_alarm_ahead.rs`) has no hour of its own: you set how long before your first
  lesson it rings, and he works the hour out for every day anew. What is cancelled doesn't count; a day without a lesson and the holidays
  stay quiet. It can go by the first appointment of your calendar instead, or by whichever comes first, and on the days you name alone. Below
  the wheels stand its next three rings. By word: "always wake me an hour before my first lesson", "wake me every school day 75 minutes before
  school"; "ten minutes earlier" and, right after it, "make it 90 minutes" change how long before, "move my alarm to 7" and "no alarm tomorrow"
  count for that day alone. Is a lesson held after all, or brought forward, and the hour for it is over, he rings at once. He reads three
  weeks of the timetable every six hours, and the week of the next ring every twenty minutes from fourteen hours before on, every five in the
  last three. Does the next one change, your phone tells you. Each such alarm carries what is known of them along, so the phone rings rightly
  with the PC off; what changes meanwhile it can't know. An empty answer of the school's server counts as none, and the alarm stays as it was.
  Could he not read the timetable for three days, he says so. Many a school shows its timetable only a week or two ahead: he reads as far as
  it does, and plans what comes after that as soon as the school shows it. Where there is nothing to ring before yet, as in the holidays, the
  page says up to which day he can see. Before the first morning nobody knows yet the phone listens for news as it does before a ring; and is
  nothing known at seven the evening before, the phone says so by itself, also with the PC off.
- **Your next alarm on the lock screen.** Hold the lock screen, Customize, Lock Screen, touch the place below the clock and choose J.A.I.:
  round with the hour, or wide with the day and what it is for; above the clock, beside the date, it is a line of text. A touch opens the page
  of the alarms. It goes on from one to the next by itself. (App and widget share a folder, which the PC's signing makes for them:
  `ios/clock/Live.swift`.)
- **Timers** stand on the same page, with wheels for hours, minutes and seconds and keys for the usual ones, and go by word: "set a pizza
  timer for 12 minutes", "how long is left?", "pause the timer", "five minutes more", "cancel the timer". They ring the same way and count
  down on the lock screen and in the Dynamic Island, in the colour of the theme you picked in the app: pick another, and those that run take it
  too, as your alarms do. Said in the app a timer runs on the phone, and needs no PC; said at the PC it runs
  there, and "how long is left on the timer?" finds the phone's too.
- **While one rings** the keys on the lock screen and in the Dynamic Island stop it or let it sleep on, and so do "stop" and "snooze", said
  to him. Did you put it aside instead, the app opens with both keys on its page.
- **Without your PC** (it is off, you are on the train, in airplane mode) he runs on the phone itself: all of him is in the app,
  with his ears (Whisper), his voice (Kokoro) and his language model on the phone's processor. His ears and his voice come up first, in a
  few seconds; what else a start reads in waits until they are there and you want nothing of him (`phone_self::at_rest`). He speaks there in
  his own voice as far as the phone's processor carries it, never in Apple's. At the top of the page stands
  "Without the PC". He has taken along what he knows of you (his memory and your settings, without passwords and keys), and what
  he hears, speaks and thinks with: two gigabytes, fetched once over the Wi-Fi at home; the app says under Settings how much
  of it is there. Then he answers as at home: the time, sums, facts, your lists, notes, calendar, timers, alarms, reminders, the
  phone's flashlight, calls, apps and music. His windows open too (the Earth, chess, 3D models, pictures, news, departures, your
  contacts, finances, widgets, the simulation lab, settings). Without any internet he says the weather and your timetable as he
  read them last, and from when that is. The app shows only what works without the PC then, and what needs the PC he says so of ("That needs your PC …"). Notes, lists and dates you
  gave him on the way reach the PC by themselves as soon as the phone finds it again, and from then on the PC answers.
- **Where the PC is,** the app knows from J.A.I., who wrote it in and tells it anew each time: the address
  at home, where it takes this PC's own certificate and no other, and the worldwide one. An app that
  finds no PC gets both from the code in the same window (`jai://pair?home=…&print=…&world=…`, read by the
  phone's camera); it asks before it takes them. No link and no code lets anybody in: you log in in the
  app, which keeps that key in the phone's keychain.
- **Orders for the phone** ("on my phone", "auf meinem Handy"): "call Max on my phone", "turn on my phone's
  flashlight", "set an alarm for 7 on my phone", "how much battery does my phone have". He says so
  truthfully when the phone is not connected or refused.
- **Phone settings:** iOS lets no app switch Wi-Fi, Bluetooth, Focus, Low Power Mode, dark mode,
  airplane mode, mobile data or the volume, but Shortcuts can, and J.A.I. runs them. Make the ones
  you want in the Shortcuts app, named exactly `JAI Wi-Fi On` and `JAI Wi-Fi Off` (action Set
  Wi-Fi), `JAI Bluetooth On`/`Off` (Set Bluetooth), `JAI Focus On`/`Off` (Set Focus), `JAI Low
  Power On`/`Off` (Set Low Power Mode), `JAI Dark Mode On`/`Off` (Set Appearance), `JAI Airplane
  Mode On`/`Off` (Set Airplane Mode), `JAI Mobile Data On`/`Off` (Set Cellular Data) and `JAI
  Volume` (Set Volume to the Shortcut Input). Then "turn off Wi-Fi on my phone" or "set my phone's
  volume to 40" runs them; a Shortcut that is missing is reported, never pretended.
- **Find my phone:** "find my phone" ("wo ist mein Handy") makes it ring, buzz and flash its torch
  for half a minute, while the app is open or he listens there.
- **Show him something.** More > Show him something: the camera, and a question. Words in the photo are read and
  worked with by the language model (translate, explain, solve, sum up), everything else the picture model looks
  at. Further questions go on about the same photo for five minutes (`src/shown_picture.rs`). On the PC the same
  goes for a picture you copied.
- **Today.** More > Today shows the day: the weather, the lessons with rooms and what is cancelled, exams, open
  homework (a touch ticks it off, on the PC too), the calendar and the reminders (`src/today.rs`, `/api/today`).
- **His icon, held down,** offers: talk to him, the trackpad, what to do next, the alarms.
- **Hey Siri, Jay:** Shortcuts app > + > Open URLs > `jai://listen`, named "Jay".
- **What iOS allows:** a call (iOS confirms), FaceTime, a message or WhatsApp with the text filled in
  (you tap send), mail, links, known apps, Maps, music play/pause/next and library songs, alarms and timers,
  reminders, flashlight, brightness, clipboard, Shortcuts, location and
  battery. It cannot send or call without your tap, or switch a setting without a Shortcut.
  Torch, brightness and links need the app in front.
- **Inside:** what stands on a page is plain data made from what the PC answers (`ios/src/pages.rs`), drawn with Apple's lists
  (`screens.rs`). Whatever it asks goes over a small server in the app (`door.rs`, on the phone's own address 127.0.0.1, which
  answers the app alone): it keeps lines to the PC open before anything is asked (`line.rs`), and hands everything on. `hub.rs`
  hears, speaks and plays; `ear.rs` cuts out the sentences as the phone page does in a browser. Apple gives its alarms to its own
  language alone: `ios/clock/` is the one part in Swift, a line to them for `alarms.rs` and what stands on the lock screen meanwhile. Where
  a phone does not take that second part of the app, the PC puts it there without (`iphone_app.rs`): then nothing counts down there.
- **The link (API 1)**, served by `satellite.rs` to whoever is logged in as Sir:
  `POST /api/phone/hello` (status, every 60 s; the PC answers with its name, where it is, and until when the
  signature holds), `GET /api/phone/events?since=&wait=` (long poll, 90 s at most; each outbox entry is an
  action `{id, kind, args}`), `POST /api/phone/ack {id, ok, detail}`, `POST /api/tts {text}` (a 24 kHz WAV in
  his voice). The tools are `phone_do` and `phone_status`. Nothing of it is OS-specific: Linux serves it as
  Windows does.
- **He inside the app** (`src/ios_inside.rs`, the app's feature `inside`): the whole library as it runs on a PC, with no window, no
  microphone of its own, reached at the phone's own address (127.0.0.1, with a key only the app has). It starts the first time the
  PC answers nowhere. An app may start no programs, so his engine and eSpeak NG are libraries beside it (`ios/libraries.sh`).
  `phone_self.rs` holds what goes along, what needs the PC, and what he has to tell the PC later.
- Built by the `iOS` workflow (`ios.yml`) on macOS; the release attaches the `.ipa` about an hour after the rest. The workflow takes
  pictures of its pages in the simulators of an iPhone and an iPad, with made-up answers (`--features demo`).

## Accounts

Only Sir may do everything: his voice, his paired phone, this PC. Anyone else needs an account.
On the phone page anyone can ask for one with a name and a password (3 to 20 characters each); a
six-digit key appears on Sir's screen only, and the account is made when it is typed in. A new
account may ask questions and nothing else: it gets its own conversation and nothing of Sir's
(not his place, his messages, his PC). "Open the accounts list" ("öffne die Kontenliste") shows
every account with its password (SHOW; CHANGE sets a new one, also where the one kept was sealed on another
system, as after the move from Windows to Linux, and opens no more) and what it may do in two places apart, on its own PC and on
Sir's: talk only, what Sir switches on (tools by the Feature Lab's groups, down to single options:
the Earth, but not its satellites), or everything. Everything on its own PC is all Sir can do, on
that PC alone (its settings, Feature Lab and Discord included); on Sir's PC (his phone page, or a
known voice at his PC) it never opens his own windows, and those switches all start off. Sir
closes topics (where they are, maths, words of his own), pauses an
account ("time out Max for two hours") or removes it. "What did you do for Max today?" (or this
week, or for everyone) reports what JAI did for others. Logging in and asking for accounts are
limited per address, so the page cannot be flooded.

A voice JAI has never heard that calls him is asked "Who am I speaking with?". Its answer ("I'm
Erika", "ich bin Erika", the name alone) starts learning it; after a few sentences it may ask
questions. A name that belongs to an account or a known voice already is refused: Sir introduces
that person himself.

## J.A.I. on other PCs

Every PC logged into Sir's admin account is a Main PC of his; any other PC is registered at one of
them. The one-file setup below (`JAI-setup.exe` from GitHub's Releases page; the phone page's
"J.A.I. for your Windows PC" leads there too) opens on that choice. LOG IN takes Sir's admin
account, the same name and password as on his other Main PCs, and asks no other PC: this PC
becomes one of his Main PCs, its admin account made with them (on a second try they must match).
REGISTER is a friend's: the address of Sir's Main PC, then log in there with an account, or ask
for one (a key appears on Sir's screen); that is all it takes from Sir's PC. No graphics card is
needed: he answers on the processor, and his brain (Qwen3.5 2B) takes about 2.3 GB of RAM.
Everything else is downloaded from GitHub: JAI and eSpeak NG come inside the setup,
his engine from llama.cpp's release (the version Sir's PC runs, checked by its SHA-256), the voice
lock's model from sherpa-onnx's. Then come the voice, ears and brain, from where every JAI fetches
them; the setup adds JAI to the Start menu and starts him. A download the connection cuts off
goes on where it stopped, by itself or when the setup is started again. Until it is logged in,
such a JAI answers nobody.

"Open the earth on Max's PC", "turn the volume down on Max's computer", "shut down Max's PC": the
order goes to Max's PC (it waits ten minutes if that PC is offline) and never acts on Sir's. A JAI
on another PC sends no orders anywhere but in Sir's admin mode (see Admin): asked to act on Sir's
PC, it says it can't. It always runs
the version Sir's PC runs (a newer one is fetched at once and started; Sir's own PC updates only
when he says "update yourself", which fetches GitHub's newest release on any PC and restarts with
it; "is there an update for you?" only looks, and offers it). Every half hour it also looks at GitHub's newest release and takes it by itself when it is
newer, even while Sir's PC is off, as long as its account's key was good when Sir's PC last
answered (the release's `JAI.exe` or `jai-linux`); it never goes back to an older version. It shows
in the accounts list with its version and its
PC's load. Voice prints are shared both ways and held in memory only: each stays on its owner's PC.
A Linux PC installs him as well (see Linux).

GitHub's Releases page has one file for each: `JAI-setup.exe` (Windows) and `JAI-setup-linux`
(`chmod +x` first). Each carries the installer with everything it starts with (on Windows the
Visual C++ runtime, DirectML and eSpeak NG, so nothing has to be installed first; on Arch it
installs the packages below with pacman, asking for the password). On a PC where JAI is installed
already, the same file updates him: the running JAI quits, UPDATE puts in the version the file
carries with the key that PC holds, or on a Main PC with its admin account (no login either way),
and he starts again (and then takes the version
Sir's PC runs, if that is another); called off, he starts as he was. It never
touches a JAI that runs from another folder, such as Sir's own. The files are built from `setup/`
(a crate of its own that packs the built JAI) by the `Release` workflow, which publishes them when
a tag `v…` is pushed; `--check` unpacks the installer and starts it with `--help` only.

### What a restart does not end

A new version restarts him at once, in about ten seconds, whatever he is in the middle of. What ran goes on
with the time it has left: mutes, sleep timer and slow fades; what was to last "for an hour" or "until the film
is over"; "tell me when …" and orders that wait for something; the focus session, rain, metronome and rounds; a
protocol's steps after its pause; that he is not to listen, sleeps, keeps his voice off or answers your guests;
Away Mode with its messages, the journal and the quizzes; an alarm that rings; the party lyrics on a monitor and the music on the TV;
your mute in Discord (held for you meanwhile, so that nobody hears you) and his place in the call; the countdown
to the new year; "undo that"; and his open windows. A screen recording goes on in a second film. An installation
or a job of the Workshop ends with him, and he tells you. Gone for more than ten minutes (closed, or the PC was
off) he begins anew, and only the mutes still come to their end. Not brought back: pictures, 3D models and street views
that were open, the reading coach, and a drawing on the screen.

## Admin

"Open the admin window" ("activate admin mode", "öffne das Admin-Fenster") shows every window JAI
can open, in groups, Sir's own first; a click on one opens it. His own are his alone on every PC:
the accounts list and the report, and the settings, the Feature Lab (the Tool Forge is in it) and
Discord unless that PC's account may do everything there.
"Close the admin window" ("admin mode off") closes it.

A Main PC of Sir's (one with no main PC of its own) installed without LOG IN asks once for his
admin account, a name and a password typed twice, and answers nobody until it is made; from then
on it is his. That account
logs in nowhere: it only signs Sir in at another PC, and it is never paused, removed or shown from
there.

On another PC, JAI does what that PC's account may: Sir's switches in the accounts list under "On
Max's PC", each window among them. A new account only talks to him. A window it may not open
does not open: a pop-up asks for Sir's admin sign-in instead, and the PC stays logged in with its
own account. Signed in, that window is his until it closes; opened again, it asks again. The admin
window there is admin mode: everything on that PC is his until it closes, his accounts list (the
main PC's, changed there) and his orders to other PCs included. When the last window his sign-in
opened closes, the sign-in ends at once, there and at his main PC (which also lets one go that its
PC has not asked about for two minutes). An order Sir sends to that PC from his main PC opens its
window there all the same.

## Linux

On Linux J.A.I. is made for KDE Plasma 6 (Wayland) on Arch. The same crate builds on Linux; the
`Linux` GitHub workflow builds it on Ubuntu, runs every test (one that fails turns it red) and keeps
`target/release/jai` as the run's artifact, and on Arch checks the KDE parts against a real KWin
without a screen (`live_checks::kde`). To build it yourself on Arch:

```
sudo pacman -S --needed base-devel rust cmake clang alsa-lib opus vulkan-headers vulkan-icd-loader shaderc
WHISPER_DONT_GENERATE_BINDINGS=1 cargo build --release
```

(The variable keeps whisper's own bindings: generated with Arch's newer clang, they lose the
fields of `whisper_full_params`. After a build without it, run `cargo clean -p whisper-rs-sys
--release` once, as whisper's build script does not run again for the variable.)
`vulkan-headers` and `shaderc` (its `glslc`) are for whisper.cpp's Vulkan path: as on Windows, Whisper
moves onto the graphics card (any make with a Vulkan driver, the larger model with it) and stays
on the processor where there is none.

At run time he needs `espeak-ng` (his voice), `vulkan-icd-loader` (Vulkan's loader, which he starts
with: Whisper on the graphics card), `libpulse` (`pactl`: the volume of every app and
the microphone), `tesseract` with its English and German data (reading the screen),
`pacman-contrib` and `discover` (app updates), `geoclue` (where the PC is), `xdg-utils`, `yt-dlp`
and `ffmpeg` (the media grabber), `wl-clipboard` (the selection in Dolphin), `polkit` (`pkexec`: the rights to write a J.A.I.OS stick)
`webkit2gtk-4.1` (the sign-in window), `at-spi2-core` (browser accessibility), `pipewire-audio` (`pw-record` for the
party lyrics and the light that moves with the music), `gst-plugin-pipewire`, `gst-plugins-base`,
`gst-plugins-bad` and `gst-plugin-va` (recording the screen; he offers to install them where they are
missing) and `arduino-cli` for the [ESP32 workbench](#esp32-workbench). The NVIDIA driver's `nvidia-smi` tells him the video memory.

```
sudo pacman -S --needed espeak-ng vulkan-icd-loader libpulse tesseract tesseract-data-eng tesseract-data-deu pacman-contrib discover geoclue xdg-utils yt-dlp ffmpeg wl-clipboard polkit webkit2gtk-4.1 at-spi2-core pipewire pipewire-audio gst-plugin-pipewire gst-plugins-base gst-plugins-bad gst-plugin-va arduino-cli usbmuxd
```

Desktop settings by word and the Workshop need nothing more. The settings use `qdbus6` and
`kreadconfig6`/`kwriteconfig6`, which come with every Plasma. The Workshop's engine on the card
is llama.cpp's Vulkan build, fetched on its first job, and uses the same `vulkan-icd-loader` as
Whisper.

Programs from GitHub need nothing more either: archives are unpacked by `bsdtar`, which pacman itself
brings, and a build's tools are installed when the first project asks for them. With `flatpak` there,
Flathub is asked as well.

On an NVIDIA card both engines keep their buffers in the card's own memory
(`GGML_VK_DISABLE_HOST_VISIBLE_VIDMEM`): without Resizable BAR the processor sees the card
through a 256 MB window, and the driver's Wayland path ran out of it while Discord shared a
screen (`can't alloc VA space for mapping`, then a frozen desktop). In a call the Workshop pauses,
Whisper decodes at normal priority and his windows draw at 30 frames a second. Turning on
"Above 4G Decoding" and "Resizable BAR" in the board's firmware widens that window for good.

The file orders ("rename this", "zip these", "print it twice", "copy the path of this") read
Dolphin's selection by copying it; with nothing selected he takes the folder itself, which the window's
title names and Dolphin confirms over D-Bus. "What's in this folder?", "how big is this folder?", "which file here is
the biggest?" and "what's the newest file in my downloads?" are answered aloud, and "open it" is the file just named. "Unzip my last download", "how big is my downloads folder" (he counts for eight seconds at
most) and "delete the last screenshot" (he asks first; it goes to the Trash) need nothing selected, nor do "zip my
school folder" and "rename the last screenshot to map". "… and open it" or "… and send it to my phone" behind such an
order, or behind "take a screenshot", means the file it made. "What are my biggest files?" ("the largest files in my
downloads") looks for twelve seconds at most, names the first three and lists eight with where they lie.
"Empty my downloads folder" asks with the count, then all but half-fetched files goes to the Trash. "Send that
screenshot to my phone" and "send my last clip to my phone" mean the newest one.
"Eject my USB stick" asks UDisks2 to unmount it and to switch off its port, as Dolphin does.
"Give my browser more processing power" ("divert processing power to Firefox") raises the weight of
that program's own unit in systemd (`CPUWeight` 1000, 20 for "less", until the program is closed, "back to normal" or "divert processing power equally"; on Windows it is
the priority class of its processes). A program that has no unit of its own he cannot set apart.
Zips are made and unpacked by `bsdtar` (libarchive, which pacman itself needs); printing
needs CUPS (`lp`). "Free up some space" empties only the Trash: Linux clears its temp files
itself. "What colour is this?" brings up KWin's own colour picker, since Wayland lets no program
read the screen: click the colour. Waking another PC works on the same network only, as on
Windows. Duplicate files go to the freedesktop Trash in the home folder (Dolphin can put them
back); a copy on another drive than the home folder's stays where it is. "Keep the PC awake"
asks KDE's power management (`org.freedesktop.PowerManagement.Inhibit`, and the screen saver's
inhibit for "keep the screen on"). Time limits and break reminders read the window in front
and the idle time from KWin. The PowerShell skills (`.ps1`) are Windows' own: on Linux they are not
among his tools, and one called by its name says so.

He listens for the sound server's changes instead of asking it again and again
(`sound_events.rs`), and while a screen share records his sound he pauses his stream once he has
been silent for ten seconds. Discord's share with sound (1.0.176 and 1.0.177) has a fault of its
own: when the music is paused or a program that plays is closed, it can read on without end until
its memory is full and it crashes. So while Discord shares the programs' sound, a small process of
his (`jai --share-guard`, the user unit `jai-share-guard`; `share_guard.rs`) plays silence beside
them that keeps the share in step. It goes on when you quit him, and ends with the share (without
systemd he plays it himself, as long as he runs). It was tried on a copy of Discord's mixing, not
on Discord itself.

A webcam serves one program at a time on Linux. [One camera for him and
Discord](#one-camera-for-him-and-discord) makes a second one for the other program. His hand
control moves the pointer through KWin itself, as his keys do.

The mixer is PipeWire's through `pactl` there: "mute" fades and mutes every sink, a kept app
volume is set on its sink input as it appears, and the rain and noise and the memos play and
record through ALSA as his voice does. He hears through the sound server itself (PipeWire's
Pulse side, in Rust): there every microphone has the name Plasma's settings give it, while ALSA
offers only the default one. He listens to the default microphone and keeps the PC's others
open beside it. When you begin to speak and another one hears you much better (6 dB and more over its
own room), or the default stays silent (a headset whose microphone is off), he goes on with that
one, as on Windows. A microphone chosen in his settings is heard alone. Without a Pulse server (no `pipewire-pulse`) he hears ALSA's default microphone.
At login he may come before the sound server: for two minutes he looks every five seconds which
microphones there are, then every half minute, and opens them once they are others than before, so
one plugged in later is heard too (never in the middle of a sentence).

His own windows are X11 windows (XWayland). As the background he lies beneath Plasma's desktop
itself, its icons, their selection and its menu in front of him: his board is a window of the
desktop's own type, and Plasma's desktop wears his own wallpaper (`org.jai.background`, which he
writes into `~/.local/share/plasma/wallpapers` and sets over D-Bus on the screens his board
covers; the other screens keep theirs). It draws nothing, so the desktop is clear. Plasma's
desktop window still tells KWin that it hides what lies beneath it (it was made opaque, and Qt
never takes that back), and KWin would draw nothing there: the screen would keep whatever it
showed last. So KWin gets a small script from him first (`jai-desktop`, loaded over D-Bus and
gone when he quits): while he lies beneath one, every desktop window of Plasma's is 99 % opaque
as a whole, wherever it stands (a monitor that drops out as the screens wake comes back with a
desktop made anew), and KWin blends them over him. KWin numbers a script by how many it holds, and a
program runs and stops its script under that number (OpenDeck loads one every second): he
loads his where the next script's number is not his, and again within ten seconds should
another program have stopped it. He then looks once at KWin's own picture of the screen;
where he is not drawn beneath the desktop, it gets its wallpaper back and he stands over it,
under every window, for that run. He stands over it too where KWin shows a desktop on a
hardware plane of its own, which no script reaches: on Intel graphics, and with
`KWIN_USE_OVERLAYS=1`. Your wallpaper stays in the desktop's
settings beside his and comes back when he quits. His wallpaper is clear only while he holds the
name `org.jai.Desktop` on the session bus, which the bus takes back when he ends, however he
ends: killed, crashed, or logged out before Plasma answered him, he leaves a black desktop, never
a hole, and gives your wallpaper back at his next end (or choose it again in the desktop's
settings). A Plasma without the D-Bus watcher for QML shows his wallpaper clear at all times. A
second J.A.I. leaves the desktops to the one that holds that name. A clear layer over the desktop takes the clicks on his keys alone.
His orbs (the one that comes out to a corner, the floating one) are see-through windows over the
others (the floating one unless its "always on top" is off) that never take the keyboard; they
take clicks on the orb and on the plate beside it alone, so what lies under the rest of their
window keeps the pointer. The layer and the orbs are on every virtual desktop, as his background
is: KWin takes no word for that from an X11 window itself, so he takes them off their one desktop
through KWin's window list, which puts them on all. His windows close with their own fold alone:
what the fold has left is clear at once, and KWin's closing effects pass them by
(`_KDE_NET_WM_SKIP_CLOSE_ANIMATION`). While he is
see-through (Opacity under 100) he stands over the desktop instead, your wallpaper showing
through him and the icons behind him, since Plasma draws wallpaper and icons as one window. His
hearing, Whisper's reading of it and his windows' thread ask rtkit (part of every Plasma) for
the higher priority Windows gives them. His frames keep to the screen's own refreshes as the X
server counts them under his board (Present), as they keep to DWM's on Windows, while those come
at the fastest monitor's rate; otherwise to a clock of that rate. Other programs' windows, the keys he presses for Sir
and screenshots go through KWin, which allows them only to a program its menu entry names: at
every start he writes `~/.local/share/applications/jai.desktop` for the program he is, so start
him once more after the first start (or after moving him). Music and media keys go over MPRIS,
power and sleep over logind, the lock to KDE's own lock screen, and his tray icon is a
StatusNotifierItem. Other desktops get what works without KDE (`wmctrl` and `xdotool` on X11,
`hyprctl` on Hyprland, `xprintidle` for the idle time). The Wi-Fi, Bluetooth and airplane mode
switch through `rfkill` (util-linux, which every Arch has), the charge of a wireless mouse,
keyboard, headset or controller ("how much battery does my mouse have?", "does anything need
charging?") from the kernel and, where it runs, from BlueZ (a wireless Logitech headset is asked
itself, over HID++, where Solaar's or Steam's device rules let programs talk to it; so he also knows
whether it is switched on), dark or light through
`plasma-apply-colorscheme` (Breeze), and the power plans through `powerprofilesctl`:
power-profiles-daemon, which Plasma's battery applet uses too. It is not in the list above, as it
cannot stand beside TLP; without it he says so.

Started on its own, `jai` is the installer, with the same LOG IN and REGISTER as on Windows: it
fetches llama.cpp's server for Linux (x86-64 or ARM64, checked by its SHA-256) into
`runtime/llama` and the models, and installs into `~/.local/share/jai` with an entry in the
applications menu. J.A.I. himself is built for x86-64 only so far: on a Raspberry Pi he does not
run yet, though his engine and his model do (a phone: see Android below). Only on Windows: WhatsApp Desktop
(Linux opens WhatsApp Web; his own link to WhatsApp is the same on both and needs no package)
and the microphone's level meter. A playlist's Play in Sonora is
pressed through AT-SPI, which needs KDE's accessibility service running (`at-spi2-core`, part of
every Plasma). Sonora shows itself there only while the desktop's accessibility is on
(`org.a11y.Status`), which KDE keeps off but for a screen reader: he switches it on for the
press and off again at once. KDE's own programs and Firefox, once listed there, stay listed
until they restart, answering only when asked. Where the switch does not take, no list starts
as itself that run, and none is ever queued.

"Make a J.A.I.OS stick" works on Linux too: polkit (`pkexec`) asks for the rights, the stick's
partitions are unmounted and the device is written directly and read back; drives are read with
`lsblk`. "Is my PC ready for J.A.I.OS?" tells UEFI, Secure Boot and the newest image. Making room
for J.A.I.OS is not offered on Linux, as Linux cannot shrink a BitLocker partition: ask J.A.I. on
Windows.

## J.A.I.OS

> **Archived.** J.A.I.OS was discontinued on 9 December 2026. For the desktop assistant on
> Linux, follow the [Linux instructions](#linux).

J.A.I.OS is an operating system made of J.A.I.: Arch Linux with CachyOS's repositories and kernel
(`linux-cachyos`), KWin as the compositor, and J.A.I. in place of the Plasma shell, the login
screen and the system's control. Everything for it lives in `os/` in this repository; the program
is the same `jai`, started in other modes. It has been installed on one real PC (2026-11-27,
where it lagged and did not hear; what was changed since has only run in the build's virtual
machine).

**From Windows.** "Is my PC ready for J.A.I.OS?" shows UEFI, Secure Boot, GPT, BitLocker, Fast
Startup, the room after C: (40 GB needed) and the newest install image. "Make room for J.A.I.OS"
(or "make 150 GB of room for J.A.I.OS") shrinks C: with Windows' own storage API, which works
with BitLocker on: he says how much C: can give, suggests 100 GB, never leaves C: under 30 GB
free, and shrinks only after your yes and Windows' own permission question. Keep the BitLocker
recovery key at hand. "Switch off Fast Startup" does that (a dual boot needs it off). "Make a
J.A.I.OS stick" (optionally "on the SanDisk" or "to drive E") fetches the newest
`jaios-<version>-x86_64.iso` from the GitHub releases, checks its SHA-256, asks before erasing the
stick, writes it and reads it back. Only USB sticks up to 300 GB that hold nothing of the system
are written to. Rufus and Ventoy work with the same ISO. The steps that need rights are flags of
the same program, started by him with Windows' permission question: `--make-room`,
`--write-stick`, `--fast-startup-off`.

**Installing J.A.I.OS.** Start the stick in UEFI mode; the installer (`jai --os-install`) opens by
itself. It asks for the language (English or German), the time zone and keyboard, where on the
disk J.A.I.OS goes, your J.A.I. account, and a user. Three ways onto the disk: *beside Windows,
into free space* (chosen by itself when a disk with Windows has 40 GiB or more unallocated; make
that room from Windows first, the installer never shrinks Windows), *erase this disk* (type the
disk's name), or *replace a partition*. Windows' partitions, its EFI partition and the stick are
never taken. A summary lists every change before anything is touched. J.A.I.OS gets its own
4 GiB boot partition and a btrfs root (@, @home, @root, @srv, @cache, @tmp, @log), encrypted with
LUKS2 if you switch that on. Packages come from CachyOS's repositories for your processor
(x86-64-v3, v4, znver4), Arch's and `[jaios]`; the list is `os/packages/target.txt`. `chwd`
installs the graphics driver; an NVIDIA card from 2018 on that it leaves without one gets
NVIDIA's open driver (`linux-cachyos-nvidia-open`), and an installed system whose NVIDIA card
runs without NVIDIA's driver does the same by itself twenty seconds after the desktop is up and
tells you to restart (without the driver everything is drawn by the processor and lags). His
engine, llama.cpp's server, comes inside the `jai` package
(`/usr/lib/jai/runtime/llama`), and the language model answers on the processor. Limine
starts what was started last after 3 seconds and has an entry for Windows. Secure Boot: with the
firmware in Setup Mode J.A.I. enrolls his own keys next to Microsoft's; otherwise he tells you at
the first start how to finish. With Secure Boot on and the maker's keys, J.A.I.OS does not start
until you do that or turn it off. Account: LOG IN makes this PC a Main PC with your admin
account; REGISTER joins a Main PC. Anywhere but on the stick, `jai --os-install` is a preview on a
sample PC and changes nothing.

**The desktop.** On J.A.I.OS, J.A.I. draws the desktop himself, on KWin: `jai --shell` is a small
process beside the assistant (no models, no voice), started with the session by
`jai-shell.service`. Every monitor gets a taskbar: the [J] key, a key per open program (a click
brings its window to the front or steps it back, another click goes round a program's windows,
a middle click opens another), the tray, his lamp with what he is doing, and the clock. The [J]
key or the Meta key opens the menu: type to search programs; whatever matches none is an order
for J.A.I. on Enter; a right click pins a program to the favourites; shut down, restart and log
out ask for a second press. The desktop shows his core and the icons of your Desktop folder.
The assistant has no board of his own there: it stays unseen behind the shell's desktop, and his
views and cards open as windows, as everywhere. He hears through the sound server's default
microphone. Five seconds after the desktop is up he looks at it (`pactl`): if the default is no
microphone (the loudspeakers' monitor) or a jack with nothing in it, the first real one becomes
the default, a headset on USB before the board's own; it is unmuted, and turned up when it
stands under a third. System Settings → Sound chooses another.
Notifications from every program appear as cards at the top right; the volume and brightness
keys show their reading at the bottom. If the shell crashes it starts again; after three crashes
in a minute KDE's own desktop opens as safe mode (`systemctl --user start jai-shell.service`
brings his back). The shell is drawn on the CPU into shared memory, so it comes up on any
graphics driver.

**Root core.** `jai-system.service` runs `jai --system` as root: the D-Bus service
`org.jaios.System1` on the system bus. Only root and members of the group `jai` may call it; it
checks each caller's Unix user itself. It runs pacman, the update (`pacman -Syu`, then Flatpak;
snap-pac takes snapshots before and after), snapper's way back, Secure Boot's enrolment and single
commands as root, always as argument lists, never as a shell line. Whoever is in `jai` is root
through it.

**By voice.** "Install Firefox", "uninstall VLC", "update yourself", "are there system updates",
"undo the last update", "show the snapshots", "go back to snapshot 12", "finish Secure Boot", "run …
as root". Installing from the repositories and updating run at once (never during a game).
Removing, going back, Secure Boot's keys, any command as root and a package from the AUR are asked
aloud first. AUR packages are built by paru as you, never as root. Once a day he tells what updates
wait.

**Undoing an update.** He takes back exactly what the last update changed (`snapper undochange`),
makes a snapshot of now first and rebuilds the boot files; restart afterwards. If the system no
longer starts, pick a snapshot in Limine's menu.

**Secure Boot.** If the firmware was not in Setup Mode at installation he tells you on the first
start: clear the Secure Boot keys in the firmware's setup, start again, say "finish Secure Boot".

**Login.** greetd starts `jai --greeter` inside KWin. He greets when the screen is up; if he knows
your voice he greets you by name and chooses your user. The password is always required. Voice
prints for the login screen live in `/var/lib/jaios/voices` (root's, readable by the login screen
only).

**Accounts.** Root is the switch "System" in an account's list, off by default and not part of
"everything".

**The look.** `jai --os-look <folder>` writes what the OS shows outside J.A.I.'s windows, from his
theme: Plymouth's theme `jaios` (a light runs round his reference ring while the PC starts, then
his core draws itself and settles), Limine's wallpaper and colour lines, KDE's colour scheme `JAI`
and the system's kdeglobals, Konsole's colours, the install stick's boot picture and the logo.
`jaios-settings` runs it when it is built.

**The repository.** `[jaios]` is the rolling GitHub release `jaios-repo`: `Server =
https://github.com/JayKaey/JAI/releases/download/jaios-repo`. Every push to `main` replaces its
packages; the release number of a package is the commit count. The packages are not signed yet.

**The release.** A tag `v…` attaches `jaios-<version>-x86_64.iso` and its `.sha256` to that
version's release (under 2 GiB, GitHub's limit for one file). The stick's own boot loaders are not
signed: switch Secure Boot off for the install; the installed system signs its own with sbctl.

**Building it.** J.A.I.OS's files are in `os/`: `os/settings/` (the tree of the package
`jaios-settings`), `os/pkg/` (the PKGBUILDs of `jai`, `jaios-settings` and `jaios`) and `os/iso/`
(the install stick's archiso profile). The `J.A.I.OS` workflow builds all of it on Arch, packs the
repository, builds the stick and starts it in QEMU until the installer's window is up. By hand, on
Arch:

```
WHISPER_DONT_GENERATE_BINDINGS=1 cargo build --release
for p in jai jaios-settings jaios; do (cd os/pkg/$p && PKGDEST=$PWD/../../../repo makepkg -d -f); done
(cd repo && repo-add jaios.db.tar.zst *.pkg.tar.zst)
sed -i "s|%JAIOS_REPO%|$PWD/repo|" os/iso/pacman.conf
bsdtar -xf repo/jaios-settings-*.pkg.tar.zst -C /tmp usr/share/jaios/iso && cp /tmp/usr/share/jaios/iso/* os/iso/syslinux/
sudo mkarchiso -v -w /tmp/archiso -o out os/iso
```

(The builder's pacman must trust CachyOS's key first: `pacman-key --recv-keys F3B607488DB35A47
--keyserver keyserver.ubuntu.com && pacman-key --lsign-key F3B607488DB35A47`, then install
`cachyos-keyring`.)

## Android

J.A.I. as an Android app (his home screen and the assistant) is being built; nothing of it is in a
release yet. The same crate becomes `libjai.so`, which Android's NativeActivity loads
(`src/android.rs`; `src/main.rs` is only the program around the library). The app's manifest, its
icon and the two small classes Android itself must be able to start (the activity and the
"listening" notice's service) are in `os/phone/`. To build it:

```
rustup target add aarch64-linux-android x86_64-linux-android
export ANDROID_HOME=~/Android/Sdk ANDROID_NDK_HOME=$ANDROID_HOME/ndk/27.3.13750724
tools/phone.sh            # a phone (arm64-v8a): target/phone/JAI.apk
tools/phone.sh x86_64     # the emulator on a PC
adb install -r target/phone/JAI.apk
```

That needs the Android NDK (r27), the SDK's build-tools and a platform, CMake and Ninja (the
system's or the SDK's own) and a JDK. The app is signed with Android's debug key unless
`JAI_KEYSTORE` names yours. For a phone, llama.cpp's own Android build of his engine rides in the
app; the emulator runs him without his language model.

What he does there so far, seen on the Android 14 emulator: at the first start his window comes up
at once (with the admin account to make, as on a main PC) and he fetches his models beside it
(850 MB, and 1.3 GB more where the phone has room for the language model; the line over the HUD's
bottom strip says which one he is at and how far, and his ears
and voice come up when they are there), he draws the HUD between Android's bars (its strips stay
lit there, as no mouse comes near), takes touch and Android's keyboard, asks for the microphone
and for notifications and opens the microphone once you allow it (a "J.A.I. is listening" notice
keeps his ears while another app is in front, and he is as he was when you come back), loads
Silero, Whisper and Kokoro, routes typed orders as on a PC, shows one view at a time, filling the
screen above the bottom strip, and "open the clock" starts the phone's own app of that name. The
changes list, the Feature Lab, the text console and the settings keep to a phone's width (a row
too wide for it takes a second line; the settings were only drawn at that width on a PC, not
opened on the emulator). Android's Back (the key or the swipe from the edge, from Android 13 on)
puts away what is on top: Android's keyboard, an open menu, then a view; with nothing left it
puts J.A.I. himself behind the app you came from, where he goes on listening.
On a real phone (6 GB of memory, Android 16) the phone's build starts, fetches his
models, opens the phone's own microphone and stays up. A phone with less than 7 GB of memory goes
without the language model, which is neither fetched nor started: Android closed him over and over
with it. He knows his fixed orders there and holds no free conversation. His ears take their time
to come up (40 s for Whisper on that phone). Untried: spoken orders, his voice out of the speaker,
and the engine with his language model on a bigger phone. A PC's emulator cannot start that build as it is: the ARM translator in
Google's emulator images lists a single processor, numbered 1, on which ONNX Runtime stops as it
loads, and it answers one JNI question (whether an exception is pending) wrongly, on which the
window toolkit's glue stops. With both worked round for a trial, the phone's build came up there
(his window, his log, the fetch of his models). Not there yet: a layout made for a phone (the
PC's board and panels are shown, and a row of another view may still run off the right edge),
Back before Android 13, signing in to your main PC's account from the phone, eSpeak NG (it is
not built for Android, so Kokoro spells with its own plainer rules), and everything he does on a
PC through Windows or KDE (windows, the mixer, the tray, global keys). A test starts him with a
command line in the intent, and his log is in logcat (`RustStdoutStderr`) and in his folder:

```
adb shell "am start -n io.github.jaykaey.jai/.Main --esa args '--chat,what time is it'"
```

## Smart home

Say **“Jay, open smart home”** or choose **Smart Home** in the Integrations hub.
Connect the device to your trusted home network first. J.A.I. accepts local addresses and
keeps your selections and credentials in the PC's vault. Enter credentials only in the setup
window. Keep device ports inside your network.

1. For a **Shelly 1 Mini Gen3**, use **Find Shellys on Wi-Fi** or type its LAN address.
   Enter its local password if you enabled one. The local relay can switch a lamp on and off.
   Have a qualified electrician check the load, space and required neutral before installation.
   A dimmer needs its own brightness control.
2. For **WLED**, choose WLED and enter the strip controller's address. A colour order sets
   a solid colour on the main segment.
3. For **Home Assistant**, enter the hub address, for example `http://homeassistant.local:8123`,
   and a long-lived access token from your profile under Security. Prefer HTTPS. The hub
   can expose lights, switches, plugs, fans, thermostats, blinds, scenes and a selection of
   sensor readings. Pair Matter devices with the hub before selecting them here.
4. Choose **Read devices**, select the ones safe for voice control and give each a unique
   spoken name. Tick **Controls a light** only for relays wired to lamps. Choose **Save selection**.

Try “Jay, list my smart home devices”, “Jay, turn on the desk lamp”, “Jay, is the desk lamp on?”,
“Jay, mach das Licht an” or “Jay, schalte das Licht im Wohnzimmer aus”. With compatible devices,
try “Dim the desk lamp to 40 percent”, “Make the desk lamp red”, “Close the bedroom blinds” or
“Set the hall thermostat to 21 degrees”. “Dim the lights”, “make the lamp a bit brighter” and “turn
the kitchen lights down” go from how bright each lamp is now, by 30 percent, 15 for a bit and 50 for
a lot, and never quite out. “A bit more” and “too dark” go on from there. For a custom name use
“Smart home turn off Aurora”.
“All lights” includes only the selected lights and marked relays. A generic name needs one
unambiguous match. If an address changes, read the device at its new address and save it again.

## Room camera

He watches through a USB webcam, a Tapo camera or both, for as long as you like and with no
window open (“activate my room camera and show it to me” opens it as well). Say **“Jay, start
watching”** once (or “watch me”, “beobachte mich”): from then on he
sees you whenever he runs, also after a restart. **“Jay, stop watching me”** ends it for good, as
do “don't observe me anymore”, “give me some privacy”, “beobachte mich nicht mehr” and the Stop
watching button. The camera's own light shows whether it is on, and so does **ROOM WATCH ON** in
the HUD's top line.

**“Jay, show me what you see”** opens the window: your outline and your hands in lines of light,
the things he knows by name, his readings (here and since when, sitting or standing, headset, who
else is there) and what happened of late. “Hide the camera preview” or closing it changes nothing
about the watching. Its three switches are watching with the window closed, hand control, and
pausing your video when you leave.

Everything is worked out on this PC, on one core of the processor. Pictures stay in its memory:
none is sent, and none is kept but a photo you ask for. The first start downloads about 113 MB of models
([OpenCV's](https://huggingface.co/opencv), [RTMPose's hand finder](https://huggingface.co/Tau-J/RTMPose),
[MediaPipe's larger hand reader](https://huggingface.co/madihoang0310/rfy-hand-landmarker-full-onnx)
and [D-FINE](https://huggingface.co/onnx-community/dfine_s_obj365-ONNX)) and checks them. The larger
hand reader is used where one look takes it less than 14 ms, else the small one. Where he watches
for good he also fetches [a finer finder of things](https://huggingface.co/onnx-community/dfine_l_obj365-ONNX)
(126 MB): on 520 public pictures it found a third more of the small ones. He opens it beside the
watching where 6 GB of memory are free and no game runs, and goes on with it if one look takes it
less than 1.2 seconds. While nothing
moves he looks every five seconds, else about twice a second; beside a game about once a second.
He never uses the graphics card for it. Which sign a hand shows he learnt from the pictures of
[HaGRID](https://github.com/hukenovs/hagrid) (its own licence, after CC BY-SA 4.0) and
[IPN Hand](https://gibranbenitez.github.io/IPN_Hand/) (CC BY 4.0). J.A.I. carries only what he
learnt from them, no picture.

- **A webcam** he finds himself if it is the only one; else choose it by name in the window. It
  should see your head and your shoulders. Above the monitor you use most is a good place. In the
  evening the light of the monitor is enough for him.
- **A Tapo** such as the C520WS or C200C sees the room. Connect it to power and the home network.
  In the Tapo app create a separate **Camera Account** under Advanced Settings. Enter its
  username, password and the camera's private IPv4 address under **Cameras** in the window. Use the
  standard stream first: high resolution needs more CPU. Keep the camera's clock accurate and
  disable its own automatic tracking while J.A.I. aims it.
  [TP-Link's local streaming guide](https://www.tp-link.com/de/support/faq/2680/) explains
  third-party access and stream limits. Video is H.264 over RTSP on port 554, the motor uses ONVIF
  on port 2020, and both need a trusted local network. J.A.I. asks for video only. What the camera
  records itself is set in its app. “Remove the Tapo camera from the room camera” (or “the other
  camera”) takes it out again once you no longer have it, and its login with it, after a yes.

### What you can ask

| Say | What happens |
|---|---|
| “How many fingers am I holding up?” | He counts them, on both hands if you hold up two. |
| “Take a look at my desk”, “What's on my desk?” | What lies there, the most striking first. |
| “What's the most expensive thing here?”, then “Which one would you make a headset out of?” | He looks and says which and why; what you ask right after is answered from a new look. |
| “How many calories does this have?” | Of food you hold up, its usual figures ([What's in your food](#whats-in-your-food)). |
| “What do I have in my hand?”, “What am I holding up?” | He names it. While you hold something up, “What's this?” will do. |
| “What does this say?”, “Read this” | He reads what is written on the thing you hold up, if the letters are large enough. |
| “Scan this QR code”, “Scan the QR code on my phone” | He reads the one on your screens, else one you hold up (at least three centimetres wide). He says which site it leads to and opens it after a yes. A Wi-Fi's key or a text goes on a card. |
| “And now?”, “And this?” | The same question again, for the next thing or number of fingers. |
| “What am I doing?”, “What am I wearing?”, “How do I look?” | He looks at you and says so in a sentence. |
| “What colour is my shirt?”, “Is my door open?”, “What's behind me?” | Any question about the picture. |
| “Am I alone?”, “Can you see me?”, “Am I wearing my headset?” | Who is there, and how he sees you. |
| “Tell me when I slouch”, “Watch my posture”, “Remind me to sit up straight” | He says so once your head has been too low for 20 seconds, and then leaves you alone for five minutes. |
| “Am I slouching?”, “How's my posture?” | Slouching or upright, as he sees you now. |
| “I'm sitting up straight” | From then on he goes by how you sit at that moment. |
| “Do you see my hand?”, “Why don't my gestures work?” | How well he sees it, how it went when it last steered, or what stands in the way. |
| “What can you see?” | The people and the things in view. |
| “Take a photo of me”, “Take a selfie in ten seconds” | You see yourself as in a mirror while he counts down, three seconds if you name none. He keeps the clearest of six pictures in Pictures/JAI and shows it. “Another one” takes the next. |
| “Let's play rock, paper, scissors”, “another round”, “what's the score?” | He counts aloud, you show your hand on “shoot”, and he says who has won. His own is chosen before he looks at yours. |
| “When did I leave?”, “How long was I away?”, “How long have I been sitting?” | By the clock. |
| “Was anyone in my room?”, “What did I show you?”, “What did you see today?” | From what he noted. |
| “Remember my face”, “Remember this person as Max”, “Forget Max's face” | He tells you from others by name. |
| “Forget what you saw” | Clears what he noted and where he saw things. |
| “Where did you last see my phone?”, “Is my cup still on the desk?” | The last sure sighting: which camera, where and when. |
| “Find my bottle with your camera”, “Look for my keys” | He looks round the room for it. Without words about the camera, and while he isn't watching, he only says where he saw it last and turns no camera on. |
| “Show me where my mouse is” | Opens the clearest view and marks it. |
| “Where is my blanket?”, “Show me my jacket” | For what his detector has no name for he looks at the picture himself and says where it lies. |
| “Track my mouse”, “Follow me”, “Follow person two” | Keeps it marked. A camera with a motor turns after it. |
| “Look left”, “Schau nach unten”, “Find my bottle with the camera” | Aims the camera or searches with it. |

All of it works in German too (“Wie viele Finger halte ich hoch?”, “Was habe ich in der Hand?”,
“War jemand in meinem Zimmer?”). While he isn't watching, a question turns the camera on for the
answer and off again.

Questions that need words for a picture go to a small model of their own (the picture part of
[Qwen3.5-2B](https://huggingface.co/unsloth/Qwen3.5-2B-GGUF), 668 MB, fetched the first time). It
takes about 3 GB of memory while it works, answers within a few seconds and is gone ten minutes
after the last question. Without the memory for it he falls back on the 365 kinds of things his
detector knows. Small, covered or blurred things he can only guess.

He notes in words that you left, came back, had a visitor or held something up, for 30 days, and
per kind of thing the last place he was sure of. In Away Mode a visitor is also told to you on
Discord. Without a face to go by, whoever sits at your desk alone is you: say “remember my face” to
be told from visitors. Once he knows it he learns it by himself from more sides and in other light,
while you are alone. A face is kept as numbers in the PC vault. Only teach people who agree.

### Your hand on the PC

Raise your open hand to the camera and hold it still for a third of a second. A small card at the
edge of the screen shows your hand as he reads it. Then:

| Your hands | The PC |
|---|---|
| First finger up, moving | Moves the pointer. Quick moves go far, slow ones aim. |
| Thumb and first finger together, and apart again | Clicks. Twice quickly makes a double click. |
| Thumb and first finger together, then moving | Picks up the window you point at and carries it. Open your fingers to let go. |
| Thumb and first finger opened or closed slowly, the hand held still | The window gets bigger as they open and smaller as they close, also after they were closed for a moment. Keep them closed for a second, or take the hand away, and it stays as it is. |
| Both hands pinching, apart or together | The same with both hands. |
| The same pinches over a hologram | [It is in your hand](#holograms-in-your-hand) instead of the window. |
| Thumb and middle finger together | Right click. Moving with them together drags with the button held. |
| Two fingers up, moving | Scrolls: above where you began up, below it down. |
| Three fingers up, moving | Volume, up or down. |
| Closing the open hand | Pauses or plays. |
| Swinging the open hand, or two fingers, to the left or right | The window [your hand is held before](#swiping-a-window-out-of-the-way) flies to the next screen on that side. Where there is none it goes out of sight. Swing back, and it is where it was. |
| Swinging the open hand up or down | The page goes on by about a screenful, the way your hand goes, as on a phone. |
| Taking your hands down | Lets go after two and a half seconds. So does eight seconds of doing nothing. |

Without taking hold first, the open hand silences him while he speaks, and a thumb up or down
answers a question of his. Every other sign that no resting hand makes works without it too: the
peace sign, three or four fingers, the little finger, the OK sign, the horns and a phone hand.

Your head answers him as well. For twenty seconds after he has asked you something he looks at your
face twenty times a second: nod twice for yes, shake it for no. He goes by how your nose moves
against your eyes and mouth, to and fro at the pace of a nod, so a look at the keys, a turn to the
other screen or a rocking chair is no answer. It works while you play, too, where your hands have no
say. A nod says yes to nothing that can't be taken back, such as deleting or sending: there he wants
your thumb or your word, and for the PC's power always your word. **Nod for yes, shake for no** under
your gestures switches it off.

While a hand steers he reads it in every picture the webcam sends, whatever else he looks at
meanwhile: a second hand, your face, the room. A hand he loses he looks for at once, first where it
was and about your head, then to both sides. He weighs a few pictures before he acts, so one bad
picture does nothing, and a clear sign counts within a tenth of a second. As your fingers close the
pointer goes back to where it stood just before, so you get what you pointed at. Your thumb may
stand off while you point, or lie beside the finger: the nearer it rests, the longer he looks before
he takes it for a pinch. A swipe begins with a hand that stands still for a moment, and a flick
of the wrist is enough, for he goes by your fingertips. The way back counts for nothing. The hand
that works steers: one that lies on the desk in the picture has
no say, and after three seconds of rest it is no second pinching hand either. Your hand may be close to
the camera: at twenty centimetres it fills half the picture, and in the middle of it he still reads
nine signs of ten. Near an edge, where part of the hand is cut off, it is two of three. A hand on its
way down says nothing, though it closes to a fist as it goes.

The pointer does not run after your finger: it goes where your finger is about to be. A picture is
old by the time he has read it, so from the last third of a second he foresees the next tenth. A
moment later he sees where your finger really went, and learns from how far off he was. The longer
you steer, the better he knows how you move. A finger that rests stays calm, and one that bends to a
pinch takes the pointer nowhere. What he learns are numbers on this PC, and should they ever make him
worse than he was at first, he begins anew. How far off he is of late stands on the page of the
gestures, under **Where you point**.

Your mouse comes first: move it, and the hand lets go at once. Raise your palm again to go on.
“Turn off gestures” and “turn on gestures” switch it (“Schalte die Gestensteuerung aus”). While a
game is in front your hands have no say, so it keeps all of your PC; a game that only stands open
behind your other windows changes nothing. “Turn on hand control in games” or “deactivate game mode”
lets them steer there as well (the switch **Steer in games, too** below your gestures), “activate game
mode” ends that.

With others in the room, only your own hands count. He knows you by your face (“remember my face”),
which he then reads every other second, and follows each arm to its hand, so a friend's hand in
front of you steers nothing, and yours does in front of them. While he sees no arm that leads to a
hand, and it is about as near to both of you, it counts for nobody. Hold up your palm then, and the
small card at the edge of the screen says why it takes no hold. If your face was never shown to
him, you are the one who was there first.

### He guesses with you

While you point, brackets close for a moment round the window he thinks you mean: the one most of
what lies about your finger belongs to. A finger that slips over an edge takes no other window, and
one that points a little beside a window still means it. While you carry a window, a frame shows
where it will stand once you open your fingers:

- Opened in a quick movement, they throw it: it flies to the next screen on that way. (Not in the
  first moment: a hand that flies on from a click did not mean to take the window.)
- It keeps its size wherever you let go of it. Only one larger than the screen you throw it to is
  made to fit there.
- A window that filled its screen fills the other one as well. Pulled loose, it has its own size
  again.
- Where the windows of a program usually stand he remembers, on this PC only. One you bring to that
  screen goes there, if you throw it or come near the place.
- Anywhere else it stays where you left it, wholly on one screen if it fits there. Sides that nearly
  touch the edge or another window meet it.

If he guessed wrong, take the window again right away: this time it stays exactly where you put it. “Guess where
a window goes” on the page of the gestures switches this off.

### Swiping a window out of the way

Hold your open hand up before a window, or two fingers of it, and the same brackets close round the
window. They stay as long as your hand does. Move your hand over to another one, and they go along.
Then flick it aside. Where your mouse pointer stands makes no difference, and you need not point at
anything first: he goes by the middle of your palm, on the same map of your screens as when you
point ([show him your screens once](#where-your-finger-points); before that the pointer's window is
meant). A hand that swings out a little first still means the window it stood before.

Flick back within five seconds, and the window comes back to where it was. Later the flick takes
whatever stands there by then, and brings the other one back once nothing does. Two fingers need a
little more swing than the open hand, for they also scroll; what they do in the first second after a
swipe scrolls nothing. The page your hand turns, and what two fingers scroll, is that of the framed
window too: the pointer goes into it by itself.

### What you are about to click

Buttons are small, and a finger in the air is not. So the pointer is drawn onto what you are about to
click as soon as your finger slows down beside it, and it stays there while your hand trembles. In his
own windows he knows every button. In other programs and on the taskbar he learns: where you have
clicked twice he expects you again, wherever the window stands by then and however large it is. The
buttons of a title bar he expects in all windows. And he remembers what you click one after another:
what mostly comes next draws the pointer from twice as far.

Move on and the pointer comes along, and he doesn't pull it back to what you left. In his own windows
a click just beside a button counts for it; elsewhere he can't know what else stands there, so a click
stays where you make it. What you only pass draws the pointer less and less. He keeps places, not what
stands there: which program, how far from its edges and how often, on this PC alone. “Draw the pointer
to buttons” on the page of the gestures switches this off.

### Holograms in your hand

Point at something he draws and pinch, and you hold that instead of its window: it turns as your hand
moves, and spins on when you let go in the movement. Pull two pinching hands apart, or thumb and two
fingers, and it grows. It works with a 3D model, the Earth, his mind, a simulation, the map of a
research and a picture you have zoomed into. When you let go, the pointer is back where you took
hold: pinch again and turn it further.

The same pinch moves a slider, and carries a chess piece to its square and his core to another place
on the board. To move a window itself, pinch it by the bar at its top. The board stays where it is.

### That, and there

While your finger moves the pointer, your words may point too. “Put that over there” takes the window
you pointed at first and stands it where you point in the end, on any screen (“Stell das da hin”).
“Close that”, “minimise this” and “make that full screen” mean the window under your finger, whichever
one you worked in last. With a name he needs only the place: “Put Discord over there”. Without your
finger “here” is the screen you are working on: “Bring Discord over here”.

He goes by where your finger rested while you spoke, and by where it was a moment ago if your hand is
down again. A window that fills its screen fills the other one as well.

### Words where you point

“That” is also the words under your finger: the whole paragraph, in a picture or a video too. Brackets
close round what he takes.

- “Translate that”, “translate that into Spanish”, “was heißt das?”
- “What does that mean?”, “explain that”, “sum that up”
- “Read that to me”, “what does that say?”, “lies das vor”
- “Copy that” puts the words on the clipboard, also where a page won't let you mark them.
- “What's that?” is about the picture there. The model that puts pictures into words answers.

Without your finger “translate this”, “explain this” and “read this to me” take the text you have marked,
and if you have marked none the words under the mouse. All of it is read on this PC.

### Where your finger points

At first the pointer goes as far as your finger does: 36 centimetres take it across the main screen,
near the camera or far from it, and a quick move farther. Show him your screens once, and it goes where
your fingertip is, on every one of them: “Calibrate my hand”, “learn where my screens are”
(“Kalibriere meine Hand”) or **Show my screens** on the page of your gestures. A ring stands on one
screen after the other. Point as you always do, he allows for being a hand's breadth off, and each
screen gets a way of its own. Hold your fingertip over the ring, as you see it, until it closes: six rings on
the main screen, four on each of the others, about half a minute for three. Your arm may tremble a
little. While the camera sees no finger that points, the ring tells you.

After the middle of your main screen come its lower corners. Hold your hand so high that the camera
sees it there, and it sees you point at all the others. Beside the ring a small frame shows your
hand as the camera sees it, as in a mirror. When your hand is out of that frame he can't see it, and
he goes on with the next ring after a few seconds. The screens you could not point at are not lost:
hold your hand at the edge of the camera's picture, and the pointer runs on to them by itself. It is
back under your fingertip as soon as your hand is in the middle again.

- **Near or far is the same to him.** Your palm tells him how near your hand is, so he knows where
  your finger is in centimetres, and a hand that comes closer points where it did. Right before the
  camera he sees only a small part of the room. A small move goes a long way then, so that you
  still get to every edge of your main screen.
- **Pointing right at the camera** makes your hand look tiny in its picture. He goes by how large it
  really is, so he keeps hold of it, and your other hand does not take over.

- **A quick move** puts the pointer where you point. With **a slow one** you aim: the pointer is calm
  then, and where the smallest movement would take it far, as with a hand close to the camera, it
  goes less far. A pinch without pointing first takes the window your finger is over.
- **It stays where it is** while your finger rests, also when you nod or turn your head. If you hold
  your finger before the thing you mean, your head makes no difference at all. If you look at the
  thing over your fingertip, he sees that by the rings and counts where you look from.
- **He goes on learning.** When you click after a quick move he remembers what you meant by that
  way of pointing. Clicks in one place count together, and he keeps the last forty places.
- **The camera may move.** He remembers how the room behind you stood in its picture, as light and
  dark squares and never as a picture. If the camera was turned, he sees how far and allows for it.
  If it stands somewhere else, or you sit elsewhere, two clicks put him right again.

“Forget where my screens are” takes you back to the first way. Nothing is taught while a game is in front.
[Target practice](#target-practice) teaches him the same with twenty-four shots.

### Gestures of your own

Every gesture can be changed, and you can add your own. “Edit my gestures” (“Bearbeite meine
Gesten”) or the key **My gestures** in the Room camera window opens the page: each gesture is drawn
as the hands that make it, beside what it does.

- **What it does** is the list on its line: a mouse button, the players, an answer to his question,
  something the PC does along with your hand (the pointer, a window, scrolling, the volume), or
  **My own order…**, any order you could say.
- **How it is made**: click the gesture. Choose the hand, add the other hand, choose the movement,
  or press **Show it to the camera**, make it, and hold still.
- **Several steps**: a gesture has up to six, one after the other: a fist, then two fingers to the
  right, then a heart in the air. After each step he waits two and a half seconds for the next.
- **Shapes** are drawn with any sign, large or small. He knows them again by their form, so a
  circle and an oval are the same to him, a circle and a triangle are not.
- **A sign of your own**: he brings sixteen signs along and learns up to eight more from you. Show
  him any shape of your hand and hold it still. If it is none he knows, he has learnt it after two
  seconds, for either hand, draws it on the page as **My sign 1** and lets you choose what it does.
  Press **It's a sign of my own** while you show it if he takes it for one of his. Only what looks
  just like one of them he can't tell apart, and he says so. Your signs work at any time, like a
  thumb up, also while your hand steers the PC. He keeps numbers and the drawing of the hand on
  this PC, never a picture.

By word: “what does the fist do?” tells you, “delete the gesture for mute” takes one away after your
yes, and “make the hand control slower” (or faster) changes how far the pointer goes.

What you change counts at once. **Undo** takes it back step by step, and **Put the originals back**
restores the list above. The sign that takes hold of the PC and the speed of the pointer are at the
bottom of the page. A list you changed before there were swipes gets them once, but for one that
means something already.

By voice: “When I make a fist, open Spotify”, “take a screenshot when I swipe up”, “when I make a
fist and then open my hand, lock the PC” or “wenn ich mit zwei Fingern nach links wische, nächstes
Lied” add a gesture, or give one that is there its new meaning. “Let me make my own gesture”
(“Ich will eine eigene Geste erstellen”), “make a gesture that opens Discord” and “when I do this,
open Spotify” open the camera for one that has no name. If you haven't said what it is for, he asks
once he has seen it: “What shall it do, Sir?”, and your next words are the order.

If he keeps missing one of your gestures, show him your own way of doing it: “let me show you my
right click”, then hold up the sign you like for it.

### One camera for him and Discord

On Windows several programs share a webcam, and there is nothing to do. On Linux a webcam serves
one program at a time, so say **“Jay, share my camera with Discord”** once and enter your password.
From then on there is a second webcam named **J.A.I. Camera** whenever he runs: choose it in
Discord, Zoom, OBS or your browser, and he watches on beside it. The other program gets the pictures
as the webcam sends them. When he isn't watching, he still hands them on, unseen. While no program
uses it, it shows black.

It uses the kernel module `v4l2loopback`. CachyOS's kernel brings it along; on Arch install
`v4l2loopback-dkms` and your kernel's headers first. What your password allows is written in two
files, and deleting them undoes it: `/etc/modprobe.d/jai-camera.conf` and
`/etc/modules-load.d/jai-camera.conf`.

### Camera protocols

In the protocol window choose **Camera** under **Starts when**: you stand up, sit down, slouch, take
your headset off or put it on, leave (with the headset on or off), return, someone else comes in, or
you hold up a sign with your hand. Under **Only if**, combine posture or headset state with other
conditions. Add orders under **Then I do**. You can also say a rule in one sentence.

- “Whenever I take my headset off, pause the music.”
- “Whenever I stand up from my chair, only if my headset is on and music is playing, pause the music, turn off the desk lamp.”
- “When I leave the room with my headset off, turn off the desk lamp.”
- “Whenever someone enters my room, pause the music.”
- “Pause the music when I leave the room.”
- “When I come home, play some music.” (He means the moment the camera sees you come back.)
- “Lock the PC when I leave the room.”
- “Tell me when someone comes into my room.”
- “Whenever I slouch, dim the desk lamp.”

They run while he is watching. One webcam at your desk is enough, and nothing has to be taught: he
knows how high your shoulders are while you type, and higher is standing. The first looks only
tell him how things are. A change must last over several looks. You have left once you were out of
every view for two seconds after you stood up or walked out at the side, or for seven after you
vanished from the middle of the picture, because then you may just be bending down; keys you press
meanwhile say that you are there. A lost picture, the dark or a turning camera say nothing. A face
that has not moved at all within a minute is a photo or a figure to him, and nobody. How high you
hold your head he picks up while you work: slouching is a face three tenths of its own height lower
than that (about six centimetres), near the camera or far, for 20 seconds. He follows you up within
seconds and down over half an hour, so a raised chair or a moved webcam needs no word. Light, angle and
things in the way can fool him, so use camera protocols for conveniences, and keep access control
and safety independent of them.

With no rule or protocol of yours for it, a video that plays waits for you when you leave and
plays on when you are back; with your headset on it plays on, as you still hear it. “Don't pause
my videos when I leave” ends that, “Pause my videos when I leave” brings it back.

## Signing in

"Log into Google", "connect my calendar", "sign in to WebUntis", "log into itslearning", "log into
example.com" (German: "melde mich bei Google an", "verbinde dich mit meinem Kalender"). The site's
own sign-in page opens in a window; Sir logs in there as he always does, and J.A.I. takes what he
needs, fills in the settings, tests the connection, closes the window and says so. "Fix my
connections" ("repariere meine Verbindungen") opens the Integrations hub on its Sign in tab: every
connection with its state and a key, and a field for any other site. A connection that fails puts
a card up with the same key.

| Connection | What he takes |
|---|---|
| Google | an app password he has Google make for him ("JAI"), for the mail; it needs 2-Step Verification |
| Apple | an app-specific password he has Apple make for him ("JAI"), for the iCloud calendar |
| WebUntis | the login typed there; where the school signs in elsewhere, the session once the window is closed |
| itslearning | the session of its app, which renews itself (Schule@BW schools too) |
| any other site | the login it leaves behind once the window is closed: its web feeds are read with it |

All of it is sealed in the vault. The one password he reads is WebUntis's, which takes nothing
else, and its window says so. What runs in the page is `assets/sign_in.js`, in a world of its own
that the page cannot see; what it saw counts only from the site it belongs to (`sign_in.rs`).

On Linux the window is WebKitGTK (`webkit2gtk-4.1`), in a program of its own. On Windows, and on
Linux without it, it is a window of Edge or Chrome with a profile of its own, deleted with it. If
Google lets neither in, its page opens in Sir's own browser and the app password he copies there
is taken off the clipboard.

## WhatsApp

"Log into WhatsApp" (or "open the WhatsApp settings" and LOG IN) shows a code; scan it with your
phone under WhatsApp → Linked devices. From then on J.A.I. is a linked device of your account, as
WhatsApp Web is one, without a browser: he sees what comes in, knows how each contact is saved on
your phone, and writes himself. He never says that you are online, so your phone goes on telling you
of every message. **This is an unofficial way in.** WhatsApp's terms allow only its
own apps, and an account that uses another client can be suspended; the window says so before you
link. "Log out of WhatsApp" ends the link and removes its key (`jai_whatsapp.db`) from the PC.

- "Write mom that I'll be late", "tell Tim on WhatsApp that I'm on my way", "schreib Mama, dass
  ich später komme": he shows the message and sends it on your yes ("send WhatsApp messages
  without asking" drops the question, "ask me before sending WhatsApp messages" brings it back).
  An order behind a whole message is his: "tell Max I'm late and pause the music" sends the first half.
  What has to wait for your answer, a second message or the PC's power, comes after it: "tell Max I'm
  coming and turn off the PC", "tell Max and Tom I'm running late". "Let Max know I'm late" and "gib Max
  Bescheid, dass ich komme" are messages as well. What may still be part of the message
  stays in it ("tell mom I'm home and bring pizza").
- "Read mom's message" reads it out word for word; "what did Tim write?" and "what should I answer
  mom?" have him read it and give his own view and a reply you could send; "reply that I'm on my
  way" answers the last one; "react to Tim's message with a thumbs up" puts an emoji on it.
- He finds people by how your phone has them saved: "mom" finds "Mama", a first name finds the
  full one, and when two fit he asks which. Where the saved name has nothing of what you say, tell
  him once: "Tim is saved as Mustermann Mobile" ("forget who Tim is on WhatsApp" drops it).
- A message starts rules and protocols: "whenever mom messages me, tell me" (that she wrote),
  "… read it out" (what she wrote), or any other order; "someone" is anyone. In the protocol
  window, ADD → A MESSAGE gives a protocol that start and READ IT OUT is a step. While he is not
  listening such a line goes to the board, unless you said always: "always tell me when mom
  messages me, even when you're not listening", or afterwards "always tell me that, even when
  you're not listening". Then he says it whatever mode he is in.
- Photos and documents people send you are kept on this PC as they arrive: "show me the picture
  mom sent" opens the newest in a window, "read me the document Max sent" reads it out, "what does
  the document Max sent say about the price?" answers from it, and "send mom the last screenshot", "send Max my last clip" or "clip that and send it to Max" (made small enough first)
  sends your newest screenshot (on your yes, like every message).
- When a message names a day and a time ("dinner at mom's Saturday at 7"), he offers to put it in
  your calendar with the place and who wrote it; when you promise something ("I'll send it
  tomorrow") or are asked for something ("can you send me the photos by Friday?"), he offers a
  reminder for that day. A "yes" within a minute does it; nothing happens without it. E-mails are
  looked at the same way when you check them.
- Group chats are left out until you switch them on ("include WhatsApp groups", the window). A
  rule about a person hears them anyway: "tell me when mom messages me" also tells you when she
  writes in one of your groups, and he says which ("Mom writes in Family: …").

The WhatsApp window holds all of it: the link, the two switches, the rules on messages (with the
key to the protocol window) and your names for people. Without the link the older ways remain:
WhatsApp Desktop's own window for sending, and its notifications for reading.

## Notifications

What he brings up on his own has switches, in the settings under NOTICES and by voice. Heat and a
nearly full drive are warned of from the start. That the PC is busy is no fault: full memory, full
graphics memory, a processor at its limit and failed Gradle builds are told only after "warn me
about memory", "tell me when a build fails" and the like. "Stop warning me about memory" ends one
alone, "turn off your notifications" ends everything he brings up by himself ("turn on your
notifications" brings back what was on), and "which warnings are on?" lists them. "Don't notify me about
that anymore", right after he brought something up, ends that kind of remark, whatever it was; "which
warnings are on?" names it too, and "turn on your notifications" brings it back. The rain heads-up, the weather
warnings and the knock alert stand in the same group. What you asked for yourself (a timer, a
reminder, a rule of yours) is still said. "Turn off my notifications", without "your", means
those of the PC: that is its do not disturb.

## Discord's own mute and deafen

Discord lets another program press its mute and deafen only through a Discord application of yours.
Set up once, “mute me in Discord” and “deafen me in Discord” are the real thing: your friends see
the crossed-out microphone or headphones, and Discord's own buttons change with it.

- **With a Stream Deck** that has the Discord plugin on it (OpenDeck, on Linux) there is nothing to
  set up: he asks once whether he may use the application that plugin has, and a yes is enough. Or
  press **Use my Stream Deck's** under Quick Connections.
- **Without one**, make a New Application on discord.com/developers. On its OAuth2 page add the
  redirect `http://localhost`, copy the Client ID and the Client Secret into **Discord's own mute
  and deafen** under Quick Connections, and save. The first time you use it, Discord asks whether
  the application may control your voice settings.

Both values are sealed in the vault. Discord must run on the same PC. While he holds the mute,
Discord's documentation says that no other application can change it, and that Discord takes it back
if he quits. Until he is linked, “mute me in Discord” mutes what Discord records from your
microphone, as it does for any other program.

Through the same link “hang up” (“leg auf”) leaves the voice channel you are in, and “who's in my
Discord call?” names the others in it. A friend in the call can ask him for neither.

**One friend's voice.** “Make Max louder”, “Max is too loud”, “set Max to 150 percent”, “mute Max”, “how loud
is Max?” (“mach Max lauter”, “Max ist zu leise”) change how you alone hear one of them: from silent to 200
percent, Discord's own most. “I can't hear Max” finds out why: a friend who muted themself stays muted, and he
says so; one you muted is heard again; anyone else gets louder. He finds “Max” in “xX_Max_2010” too, and with one
friend in the call “him” or “her” will do. “Mute Max and Tom” does both, “mute everyone in Discord” turns Discord
itself silent. While you are in no call the order needs “in Discord” in it, since
“mute Max” could mean anything then. “Undo that” takes a change back. Discord keeps these levels only as long as
J.A.I. runs, and gives you your own again when he quits.

## Your friends in a Discord call

“Listen to my Discord call” (“Hör im Discord mit”) lets him hear the others, through what Discord
plays: never your microphone, and only until you say “stop listening to the call” or close him (a new
version's restart he comes back from, if you are in the call still).
“What did they just say?” then has an answer, and the strip at the bottom shows for a moment what he
heard.

A friend who says his name gets an answer, which you and the call both hear. “Hey Jay, …” is always
for him. A bare “Jay, …” may be you, so it counts only for an order he knows or a question about the
world, and so does what follows his name said alone.

| A friend asks | He |
|---|---|
| The time, the weather of a town, a sum, a fact, a joke | tells them. |
| For music, a video, an app, a website, a timer, louder or quieter | asks you: “That one needs your word, Sir. Shall I?” Only your own yes, into your own microphone, does it. |
| For your messages, your calendar, where you are | tells them it stays between you and him. |
| For anything else, such as shutting down the PC | tells them only you can ask for that. |

What he says to you alone the call does not hear. “Talk to my friends” lets it hear everything he
says, and “be quiet in the call” lets him only listen.

For one thing alone say it with the order: “tell my friends in the call that I'm late”, “wish everyone in the call
a happy new year”, “ask them in the call if they want to play Minecraft”, “say good night in the call”, “sag im
Call, dass ich gleich komme”. He is out of the call again once he has said it. What is your own (“I'm late”) he
begins with whose words they are. With “at midnight” or “in ten minutes” he says it then.

On Linux his voice goes straight into what Discord records, beside your microphone; your own sound
routing stays as it is. On Windows it plays on a channel of Wave Link or a virtual cable that
Discord's microphone hears; the Discord window in the board's Modules menu picks another.
What he heard he keeps in memory for half an hour and never in a file, not in his log either.

## JAI's own Discord account

JAI can have a Discord account of his own: a bot you create once.

1. On discord.com/developers, make a New Application. On its Bot page, copy the token (Reset
   Token) and switch on the Message Content Intent. Switch on the Presence Intent too if he
   should tell you who comes online.
2. Under OAuth2 → URL Generator, tick the scope `bot` and the permissions View Channels, Send
   Messages, Read Message History, Connect, Speak and Use Voice Activity. Open the link it gives
   and invite him to your server.
3. Paste the token into the Integrations hub (Quick Connections, JAI's Discord account) and
   save. The token is sealed in the vault, never in the settings file.
4. Say "pair my Discord" (or press Pair my account) and send him the six-digit code as a direct
   message. From then on your DMs to him are orders from anywhere ("what's my GPU temperature",
   "lock my PC"), answered in the DM.

Friends who DM or mention him get a short answer in character (never a tool, never your private
things), one every five seconds and twenty an hour per person at most. "Join my call" puts him
into your voice channel as himself, end-to-end encrypted (DAVE): he hears everyone, answers
whoever says his name, and what he says goes into the call. What he hears stays in memory for 30
minutes and is never written down; the first time in a channel he says so in its chat. "What did
they say?", "summarise the call", "who's in the call?", "only listen", "leave the call". "Write in
#general that I'm late" asks first; "what did they write on Discord?" reads it out. Bots can join
server voice channels, not private calls.

## Away Mode

"I'm heading out" (or "ich bin weg", "away mode on") and he minds the PC; it also turns on by
itself after the PC has been locked for ten minutes (Quick Connections, Away Mode). While it is on,
friends' Discord and WhatsApp messages are kept for you (a Discord DM gets the answering machine
once), and every alert (a reminder, the Guardian, an urgent WhatsApp, a finished download, a drive
plugged in, someone using the PC after you said you were leaving) also reaches your phone as a DM
from his account. When you're back (you say so, or unlock the PC after an automatic Away Mode) he
says how long you were gone and what came in; "what did I miss?" goes through it. After a game he says
how many things came in and offers to read them: "yes", "read them" or "what came in?" does it.

"Tell me when my download is done" (the browser's and Steam's), "tell me when Blender is finished",
"tell me when this song is over" and "tell me when GitHub is back up" are watched until they happen
(eight at a time, twelve hours at most). An order can wait for the same things ("When this is done,
do that", under PC power).

## Telephone

J.A.I. can have a telephone line of his own: he logs in at your router as one more IP phone, with
no service in between (`telephone.rs`, the line itself is `phone_sip.rs`: SIP, the sound in HD
(G.722) where the line carries it, else G.711). He rings from your home number; saved in your phone as "J.A.I.", it shows his name.

**Setting it up, once.**

1. On a FRITZ!Box open `fritz.box` → Telefonie → Telefoniegeräte → Neues Gerät einrichten →
   Telefon → LAN/WLAN (IP-Telefon). Give it a name, a user name and a password. (Any router or
   phone system that takes IP phones by user name and password works the same way.)
2. In the connections, under Telephone, type the same user name and password, your number, your
   name as he tells it to others, and a code of 4 to 8 digits. The password and the code are sealed
   in the vault. "Save and call me now" tries it.
3. "Save yourself in my phone" (or "show me your contact card") draws his contact card as a code: your
   phone's camera reads it and saves him. The first time he asks which number he rings from, which is
   your home number; it stands under Telephone too.
4. On an iPhone, "Emergency Bypass" under the contact's ringtone lets his call ring in silent mode;
   on Android a starred contact may ring through "Do not disturb".

**He calls you.** "Call me", "call me in ten minutes", "call me and read me the news", "call me when
the download is done" (he then says that it is). "Ring my phone" calls it when the app isn't connected.
"Call me when my alarm goes off" (or "wake me with a call at seven") lets every alarm ring your
phone as well: for about 20 seconds, before a mailbox takes it, and again a minute later, five times
at most, until you are up, have put it off or sit at the PC again. "I'm awake" stops the alarm and
you hear the morning briefing; "five more minutes" puts it off, and he calls again then. With
"Alerts and reminders ring my phone while I'm away" the same goes for what he has to tell you in
Away Mode.

**In a call** you talk with him as you do at the PC, without his name in front, and may talk over
him. "Bye" or "that's all" ends it, and so do 25 seconds of silence after he has asked whether there
is anything else. His voice goes into the call only; the speaker at the PC stays quiet.

**You call him.** Ring your home number from your own phone. He takes the call only from the number
you typed in, only once a code is set, and only after ten seconds of ringing (you can set how long), so
that somebody at home can be quicker; every other call just rings your house's phones as always. He asks
for the code, spoken or on the keys, and says nothing else until it is right; after three wrong ones he
hangs up and takes no call for a quarter of an hour.

**He calls others.** "Call Max and tell him I'm late", "call Max and ask him when he's coming",
"call the pizzeria at 0711 … and order two pizzas". He shows and reads you the words he will say and
dials only after your yes. He begins with "this is Jay, the AI assistant of …", says your words,
answers a question only from those words (anything else he passes on to you) and then tells you
what was said. A mailbox gets the message after the tone. "Hang up" ends it at any time. With others
he uses his built-in voice, never your private one; he has no access to your data in that talk, and
nothing they say is written down: it stands in the window while the call lasts, and you hear the
answer. Contacts with a German number are spoken to in German.

He never dials emergency or short numbers and none that cost by the minute (0900, 0137, 0180, 118 …),
and he says so when a number is abroad. What a call to a mobile costs depends on your contract; one
that nobody answers costs nothing, and calls to a phone in the house (`**620`, or FRITZ!App Fon) are
free. The PC has to be on.

## Tests

```
cargo test --release
JAI.exe --selftest --no-llm     # silent TTS -> VAD -> Whisper check, no language model
JAI.exe --live-test             # every probe in the running app; nothing is sent or changed
JAI.exe --live-test --headless  # the same with the HUD drawn offscreen (no window)
JAI.exe --exhaustive 5          # the live test plus the exhaustive matrices, five runs in a row
JAI.exe --silent --chat "..."   # ask him for real, unseen and unheard; answers go to jai.log
JAI.exe --silent --show --monitor 2 --chat "..."   # the same in the real window, on monitor 2
JAI.exe --live-test --monitor 2   # the live test with its window on monitor 2
JAI.exe --silent --show --window-drill --chat "What time is it?"   # SCREENS buttons in the real window
```

`--monitor <n>` puts a test session on monitor n (1 = the primary) for that session only: its
background covers that monitor alone, so a test never lands on the monitor you are playing on.
His other windows open on that monitor too. A test session never moves the focus: none of its
windows asks to be brought forward, and without `--monitor` its board is a borderless window
rather than winit's fullscreen (which forces a new window to the front with an Alt tap).

`--window-drill` (without `--monitor`, where a test session's board is a window) clicks every
SCREENS button (each monitor, the span and back, CLOSE) in the real window, one step at a time,
and checks where Windows really put the window after each (`[DRILL]` lines in `jai.log`).
The clicks go into the window's own input, so the cursor and keyboard are never touched. The
checks that change real things on the PC (the real mixer, a
shutdown that is scheduled and cancelled, the lock screen, voice samples) are ignored tests in
`src/live_checks.rs`, each behind its own environment switch.

On KDE a scripted session never touches Sir's desktop: its board stands over Plasma's desktop
on its monitor. `JAI_TAKE_DESKTOP=1 jai --silent --show --monitor 2` lets one take the desktop
of that monitor alone, as the real one takes his, and lie beneath its icons (while he runs
himself it stands over the desktop instead: the desktops are his who holds them); KWin's own picture
must show him there then (`spectacle -b -n -f -o <file>`: a clear pixel on that monitor is a
place KWin draws nothing). A Plasma of its own inside a window (a
virtual KWin with Xwayland, `kwin_wayland --virtual --xwayland --socket <name>` starting
`plasmashell`, under its own `dbus-run-session`, `HOME` and `XDG_*` folders) takes the same
session and shows his keys beneath the icons, but not what a real KWin does with a clear
desktop: it drew him where the real one left him out. `JAI_PROBE_DESKTOP=<seconds> cargo test
--release probe_a_desktop_window -- --ignored --nocapture` is a red desktop window with one
key on it whose clicks are printed.

`--silent` (with one or more `--chat` requests) is a scripted session through the real
pipeline, language model included, that nobody sees or hears and that leaves no trace in the
conversation log or the settings. It acts inside JAI only: reads and his own HUD are carried
out, the volume works on a copy of the mixer, and anything that would reach the PC around him
(an application, the music, another window, a message) is logged and left undone. `--show` runs
it in the real window.

`--exhaustive` needs no window and makes no sound: the real HUD is drawn into a private egui
context and inspected as geometry (text against clip rectangles, blocks against each other and
the orb, stroke colours against the theme, animations frame by frame) at four screen sizes.
Every command family goes through the real dispatcher in five passes (English, German, misheard,
four commands spoken over JAI, compound sentences), both voices are measured against their
clips and against each other, and every Feature Lab button is pressed five times. What Sir says
to the screens, his windows and the volume is also said aloud as samples: two stock voices at
speech level over room hiss, through Whisper, the wake word and the dispatcher. They stand in
for a person; they do not show how his own accent and microphone fare. The microphone is deaf for
the whole run, whatever its switch says. Requests are dry runs: tool calls are recorded, not
carried out, except reads and what only draws inside the HUD. The settings file and the
conversation log stay untouched. The report is `exhaustive_report.json`.

A test session runs where nobody sees it, so it gives way: starting JAI.exe while one is
running ends it and starts him normally. Its tray tip says so, and a run cut short exits with a
failure code.

Time budgets are for the running app, not for its start: once per process the pipelines, the
routes and the read-only tools are gone through first without being counted (the first time
anything runs costs two to three times what it costs afterwards), and the time is taken from
the second pass on. Only the time is forgiven: a wrong result in that first pass fails the run
that follows, and the probes that were late in it are named in the log and in the report
(`first_pass_late`).

`JAI.exe --help` lists all options.

## Big words on the screen

"Show an alert that says dinner is ready", "put up a sign that says do not disturb", "put happy birthday on
the screen", "schreib Hallo auf den Bildschirm": the words as large as they fit in a window in the middle of
the screen you are using, an alert in the alert colour (`big_words.rs`). "Throw up a critical alert" asks what
it should say. It stays until "dismiss", "close the alert" or its own cross ("red alert" and "stand down" do just that); with a time in front ("in ten
minutes …") it comes up then.

## Your pictures by time

“Show the pictures from last week”, “my photos from last summer”, “the photos I took in August”, “my pictures from
Christmas”, “… from 2025”, “… of the last ten days” (“Fotos vom letzten Sommer”) open your own, the newest first,
out of the folders Pictures, Screenshots, Desktop and Downloads. The day is the one a phone wrote into the file's
name, else the file's own; a picture copied from a camera without its time counts for the day of the copy. “Show my
latest pictures” starts with the newest, and “… on the TV” shows them there. “Pictures of Christmas” without “my” is
the web's.

The same words for a time work with your music and your games: “What did I listen to last summer?”, “how long did I
play Minecraft in the last ten days?”

## Pictures and videos by what they show

"Set my wallpaper to a galaxy", "use a picture of the Alps as my wallpaper" or "stell mir einen Hintergrund
mit Bergen ein" looks through the free picture libraries (Openverse, Wikimedia Commons, Wikipedia, NASA) for
one that is wide and large enough, keeps it in `Pictures/Wallpapers` and puts it behind him; "another
wallpaper" takes the next one. "Make this my wallpaper" takes the picture you have open or selected.
"Show me the picture of the day" brings Wikipedia's, with what it shows; it can be the wallpaper as well.

"Play the video holiday", "play the movie Interstellar on my second screen" and "play the newest video in my
downloads" open a file of your own in your video player; if he finds none by that name he offers YouTube.
"Let's watch a movie" asks which one. "Open the newest file in my documents" and "show me the latest picture
in my downloads" go by the day a file was saved.
"Show me a video of a rocket launch" and "play some cat videos" go to YouTube at once.

## Reports again

"What reports do I have?" names them with their days, "bring up my report on black holes" and "show me the
report on VR again" put one back on the board.

## How he works, live

"Bring up your flow diagram of how you work" opens a window with his seven stages: ears, writing down,
fixed rules, the small model that picks a tool by examples, conversation, the tools, his voice. The way
your last sentence took is lit and a pulse runs along it; under it a strip shows what each part took, to
scale. The next sentence is drawn as it happens. "Why was that so slow?" and "how long did that take?" get
the same as a sentence. He keeps the last two sentences only (`how_i_work.rs`), and never what a friend
says in a call.

## What's in your food

"How many calories does a banana have?", "how much protein is in 200 grams of rice?", "wie viele Kalorien
hat ein Apfel?": the usual figures of 88 foods and drinks, kept in the program (`foods.rs`), for a piece of
ordinary size, for several, or by weight. "What are the nutrients in this?" looks what you hold up first.

## Samsung TV

J.A.I. can speak from a Samsung TV (2016 and later) in your home network while the PC stands somewhere
else (`tv.rs`). "Talk from the TV", "go over to the TV" or "sprich über den Fernseher": he wakes the TV
if it sleeps, opens a page of his in its browser, and from then on his voice comes out of the TV and
no longer out of the PC; his core and his words stand on its screen. "Come back to the PC" ends it, and
so does closing the page.

**The first time** the TV itself asks on its screen whether J.A.I. may work it; what it gives him for
your yes is sealed in the vault. To be woken from its sleep the TV needs its setting "Power on with
mobile" (Settings → General → Network → Expert settings). Its name and its button stand in the
connections, under Samsung TV.

**He works it** as its remote does: "turn the TV on", "turn the TV down", "set the TV to 15", "mute the
TV", "pause the TV", "next channel", "channel twelve", "set the TV volume to fifteen", "switch the TV to HDMI 2", "open YouTube on the TV" (also
Netflix, Prime Video, Disney Plus, Spotify, Apple TV, the ARD and ZDF Mediathek, Joyn, RTL+, DAZN and some
more), "press OK on the TV", "go back on the TV", "is the TV on?". "Forget my TV" ends the connection.
"Switch to ZDF" or "put RTL on" presses the channel's number; where a channel stands only your TV knows, so he
asks once ("Which number is ZDF on your TV, Sir?") and keeps it. "ZDF is channel 2 on my TV" tells him at once, "what
number is VOX on the TV?" asks him, and your phone's remote gets a key for every channel he knows.

**Your phone is its remote.** Under Control, TV the phone's page says whether the TV is on, which app is open
there and how loud it is, and one key turns it on or off. "Remote" has the arrows with OK, Back, Home, Source,
the volume, the channels and, behind "1 2 3", the figures of a channel; an arrow or a volume key that is held goes
on by itself. The line below writes into the field that is open on the TV, a search for example. "Apps" shows
which of the apps he knows are on your TV; a tap opens one. "Show" brings him, your music or your screen there.
The keys go to this PC and from here to the TV, so they work away from home, too. What you write goes to the TV
and is kept nowhere. A TV on a cable sleeps with another network card than the one it names: he learns it while
the TV is on, so the very first time it may have to be turned on by hand.

**With the TV's remote alone.** Once he was there, the TV's browser knows him: open it on the TV, choose his
page (it stands among the recent ones, or make it the start page) and press OK, and he comes, with no word to
the PC or the phone. While he is there, OK opens a line on the screen: write what you want, or hold the
remote's microphone button while the TV's keyboard is open and dictate it, if your TV can do that. "Listen
through the TV" asks the TV's browser for a microphone of its own (one plugged in at its USB port, say); a TV
warns of that page first, because its certificate is this PC's own.

**As an app of its own on the TV** (`tv_app.rs`). "Put yourself on my TV as an app", or on your phone's page
under Control, TV: he makes an app of himself and puts it among the TV's apps. One press opens it and he is
there; when you call him to the TV he opens it himself, a good deal quicker than its browser. The app is a
frame around his page (`assets/tv_app`): all it shows still comes from this PC, and when he starts anew, after
an update for example, he comes back into it by himself with what stood there: a window, your music, the
countdown. (Not after more than five minutes.) Two things a Samsung TV asks for first:
- Its developer mode, with this PC's address in it: on the TV Apps, then App Settings at the very bottom, 1 2
  3 4 5, "Developer mode" on, the address (his page shows it), and the TV off and on again.
- Two certificates by Samsung for your TV, which it makes for a sign-in with your Samsung account. You sign in
  on Samsung's own page; what that page shows afterwards you paste into his. He uses it once and keeps
  nothing of it. Samsung learns the TV's number, as it does from every maker of TV apps. The keys and the
  certificates lie in the vault and hold for a year. Then he asks for the sign-in again; the app stays.

**What stands on the PC, on the TV** (`tv_show.rs`). "Show my screen on the TV" (or "my second monitor",
"this window", "Discord"): a live film of it with the PC's sound, as large as the TV takes (1920 × 1080)
and a little under a second behind. "Show the news on the TV", "move the Earth to my TV": a view of his own he draws for
the TV itself, over its whole screen, in large type and without the keys nobody can press there; nothing of it
stands on the PC meanwhile. "Move it to my PC" brings it back. A list that is longer than the screen goes down by
itself, slowly, rests at its end and comes up again. What he only says, such as the weather, stands
there in large letters. "Show it on the TV" is what came up last: a window of his (within two minutes), or what he
has just told you, before a video that waits in the browser or the program in front. "Show my holiday pictures on the
TV", "show the pictures from yesterday on the TV": they take turns, and "next picture on the TV" turns to the next. "Put the timer on the TV", "show the time on the
TV", "put happy birthday on the TV". "Count down to New Year on the TV" shows the last minute in large
figures and he counts the last ten aloud, then the year and fireworks. "Take that off the TV" ends it. While he speaks, a film is quieter.
"Play my music on the TV" takes the party lyrics off it and leaves the sound; for a song you name they stay. While he
or your music sounds from there, "volume up", "quieter" and the volume keys on your phone's page mean the TV. A TV's player
holds its page up more and more the longer films run in it, so his page there begins anew between two of them, once
ten minutes of film are over and he has said his words.

**The party lyrics on the TV** (`gui_party_tv.rs`). "Move the party lyrics to my TV", "party lyrics on the TV",
"schieb die Party Lyrics auf den Fernseher": he draws them for the TV alone, 1920 × 1080 and 60 pictures a second,
and needs no window on the PC for it. The song's sound sets the film's clock and every picture is drawn for its own
moment, so a busy PC does not make them stutter there. "Move" closes their window here, "show" leaves it. "Bring
them back to my PC" or "move them to my second monitor" takes them home again. The film is encoded by the
graphics card (NVENC, VAAPI, AMF or Quick Sync), or by the processor where the card has no encoder.

**Your music on the TV** (`tv_player.rs`). "Play my music on the TV" needs no page of his there: he turns
the TV on if it sleeps and gives its own player for the home network (DLNA) an address of this PC's, from
which it fetches what your programs play, as from a radio station (`/tv/sound…`, for the key of this one
time alone). Songs change by themselves; you choose and pause them as always, and the TV follows a few
seconds later. No two makes take the same form of sound: he offers MP3, WAV, raw sound and a film without
pictures one after another, those the TV names first, and remembers which one played. Where his page stands
on the TV, the music sounds from there, a fifth of a second behind this PC, and nothing else changes: he stands in the middle and your widgets at
the sides. "Show the cover on the TV" puts the song there in large, its title beneath it, and the music widget
steps aside meanwhile; "hide the cover on the TV" brings him and the widget back, and the music plays on. If he comes to
the TV later, it moves there with him. "Take the music off the TV" ends it, and so does leaving it with the
TV's remote.

**Your guests** (`party_guests.rs`). "Let my guests in" puts a code on the TV (while he isn't there, on
this PC's screen; "show the party code on the TV" brings him there with it), for forty seconds each time
you ask for it, and while players gather for a quiz. Whoever scans it with a phone gets a page (`assets/party.html`, in English or
German) and can do three things: wish for a song, which goes to the end of Sonora's queue; write a line,
which stands on the TV for eight seconds; send a picture, which stands there for nine and is kept in your
Pictures, in "Party" and the day. While they type a song, up to six that match stand below, with band and
length: what Sonora's provider finds and what you have yourself (`music::offered`). A tap takes one, and so
does the Tab key; the first is what the key below takes, too. Files of yours without an artist are never
shown there. With Sonora closed they see your own songs alone. "Who wished for this song?", "what did my guests write?" and "close the
party page" are yours alone. The code holds a key for this evening: it ends with the page or after fourteen
hours, not with a new start of his, and opens nothing else of his. What a guest writes is shown, never carried
out. A phone sends one thing every four seconds; a picture arrives without the place it was taken at.
"Show the pictures my guests sent" puts the evening's folder on the TV, or on this PC's screen.

**A quiz for them** (`party_quiz.rs`). "Let's do a quiz" opens the page if it isn't open and a quiz with
it: whoever has the page taps "Join in". Twenty seconds after the last one joined (a minute for one alone)
he begins: ten questions, read out and shown on the TV with four answers and the time that is left; the
phones show the same four as keys, and the first tap counts. A right answer brings 100 points and up to
100 more for being quick; when everybody has answered nobody waits for the clock. After each question he
names who had it, in the end the winner. "Next question", "who's winning?" and "stop the quiz" are yours.
The questions are a list of his own in English and German ("let's do a quiz in German"); a test keeps every
one at four different answers. Guests' lines and pictures wait until it is over.

**Games without a screen** (`party_games.rs`). "Truth or dare", "never have I ever", "would you rather",
"who's most likely to?" and "pick one of us: Max, Anna or Tom", with "another one" for the next. Whose turn
it is he picks from the names you say, else from those the guests gave on their page: everybody once
before anybody twice, and nobody twice running.
With an address for the whole world (Worldwide phone), a guest needs none of your Wi-Fi; else the page
works in your home network alone, without encryption.

**Videos.** "Play Thunderstruck on the TV" looks the video up at YouTube and starts it in the TV's own
YouTube app, as a phone casts one. "Put this video on the TV" takes the one that plays in your browser
from the point where you are, and pauses it here. A video file of your own plays on his page: "play the
video holiday on the TV". Of Netflix and the others he can open the app, but not choose what plays.

**A word to those downstairs.** "Say on the TV that dinner is ready", "tell them downstairs that I'm
coming": he turns the TV on if it sleeps, says it there, shows it in large letters too, and gives the TV
back to the app that ran.

"Wish everyone downstairs a happy new year" works the same way.

**"I'm going downstairs":** he asks whether to come along, and on your yes he talks from the TV.

**If your TV opens no page by itself:** some models ignore the address he sends. Then he puts it on the
board: typed once into the TV's browser, it stands among the recent pages there. That address holds no key.
Only your TV gets in by it: when you asked him to come, or with OK, for which its browser keeps a pass he
gave it when he was there. Else the page stays dark.

**You talk to him down there** on your phone's page or app: what you say there he answers from the TV
while he is on it. With "Listen all the time" on the phone's page you lay the phone down and say his
name, as at the PC. The page sends what it hears to your PC over your home network; there it is thrown
away at once unless somebody calls him, and nothing of it is written down.

**What it shows and plays:** his core is your PC's own, 60 pictures a second, in your theme. A film of
your screen or a window begins within a second or two and runs a little under a second behind the PC. Where
the network or a busy PC holds it up for longer than that, it stops once, goes on with the newest and keeps a
little more in store from then on. Your music alone is no film: the sound itself goes there, a fifth of a
second behind the PC, so a song you skip changes there at once. Its sound he takes from the programs themselves, at their full
loudness, however quiet the mixer has them for your headset; his own voice is never in it, and your
headset goes on as it is.

**The page** (`assets/tv.html`) is served beside the phone page, on the same port and without
encryption, because the TV's browser warns of a certificate like this PC's. A key made for that one
evening opens it, and it is closed as soon as he comes back. What you write or dictate there he takes as
your order, from the TV's own address alone: whoever holds its remote can tell him something then. What stands on the TV (a film of your screen, your pictures and videos) goes over your home
network without encryption too, for as long as it stands there.

**A firewall on the PC** can keep the TV and your phone out. On Linux he reads ufw's rules, says so
and asks whether to let your home network in; the desktop then asks for your password. The same
button stands in the connections, under Mobile satellite.

## Files to your phone

"Send this to my phone" sends the clipboard, "send my last screenshot to my phone" or "send my newest
download to my phone" that file, "send these files to my phone" what is selected in the file manager, and
"send the folder Projects from my desktop to my phone" the folder as one zip (up to 2 GB). Without a place
he looks on the desktop, in Downloads, Documents, Pictures, Videos and Music. The phone page or the app
shows a card to fetch it.

## Workbench

Ten everyday tools with voice routes in English and German: spaced-repetition flashcards, a
maths/physics/chemistry formula sheet, molar masses and mole conversion, keyboard-shortcut
sheets for the program in front, screen time with a break coach, routines learned from what is
asked at the same time on several days, a thermal advisor with a fan-curve suggestion,
clipboard history (in memory only, secrets never kept), tiling program windows on a monitor,
and predictive command completion in the text console (Ctrl+K).

"Quiz me on the 7 times table" ("drill me on my times tables", "frag mich das 7er-Einmaleins
ab") or "ten mental maths questions" ("Kopfrechnen üben") is a drill said aloud (`drill.rs`): he
asks, you say the number ("42", "it's forty-two", "zweiundvierzig"), he says whether it was right
and asks the next; the score, the time and what to practise come at the end. While it runs a
number is your answer, "skip" passes a question, "again" repeats it and "stop" ends the drill; any
other sentence is an order as always. Ten questions unless you name a number (fifty at most), any
table up to 99, and two quiet minutes end it. "Quiz me on my flashcards" is still the deck.
"Quiz me on capitals" ("ask me twenty capitals", "frag mich Hauptstädte ab") does the same with
countries and their capitals, from his own table (`countries.rs`); "the capitals of Europe" and "ten
African capitals" keep to one continent. "Quiz me on the periodic table" (the elements by their
symbols), "… the capitals of the US states", "… the German states" and "… irregular verbs" (both past
forms: "went, gone") are asked the same way, from `school_facts.rs`.

"Song quiz" ("guess the song", "Liederraten") asks for your own songs (`song_quiz.rs`): he plays
twelve seconds of one through Sonora, begun at a line where its title is not sung, and you say
what it is. A point for the song, one more for the band; "is it by Metallica?" earns that one
alone. "Again" plays it once more, "a hint" tells the band, "skip" passes and "stop" ends it with
the score. The songs are those whose words you have had on screen, so ones you know, or those of
a playlist you name ("guess the song with my playlist Rock", "with 5 songs"), or one band's ("song
quiz with Iron Maiden": a point a song then). While he asks, none of his windows shows the title;
Sonora's own does.

"Remind me to take breaks" has him suggest standing up after about 50 minutes at the PC without
a break, and again after the next 50, never in a game, a call or a full-screen presentation;
"stop the break reminders" ends it, and on or off is kept across a restart. "Warn me after two
hours of Fortnite" or "limit YouTube to an hour a day" ("sag mir nach zwei Stunden Fortnite
Bescheid") counts the time that program or site is in front of him (by the program's name and
the window's title) and says once a day when today's time passes the limit, in a game too;
"what limits do I have?" lists them and "remove the Fortnite limit" takes one away.
"Block YouTube until eight" ("block TikTok for two hours", "block YouTube tomorrow from four to six", "keep me off YouTube until eight", "sperr
YouTube bis acht") goes further: until then the site's tab is closed as soon as it is in front, and a
program is minimised, never ended. "Block YouTube and TikTok while I do my homework" ("until I say so")
has no end but "unblock YouTube", and asked to open what is blocked he says until when. "What's
blocked?" lists it.

"Remind me to call Max when I'm back" ("erinnere mich, wenn ich zurück bin, Max anzurufen") is
kept, across a restart too, until he has been away (five minutes without input, the screen
locked or Away Mode) and is said once as soon as he is back at the PC. A reminder for a time
names it: "in 10 minutes", "at 6 pm", "tomorrow at 9", or a weekday ("on Monday at 9", "am
Montag um 7", "next Friday"), at 9 in the morning when no time is said, "Friday evening" at 7 pm.

**PDFs by word**, for the files selected in the file manager or the PDF open in front: "make a PDF of these
pictures", "merge these PDFs into one called Homework", "take pages 2 to 5 out of this PDF", "delete page 3 of this
PDF", "split this PDF", "rotate this PDF", "make this PDF smaller", "convert this PDF to text", "how many pages does
this PDF have?" ("mach aus diesen Bildern ein PDF", "füge die PDFs zusammen"). What he makes is a new file beside the
old one. It needs no other program and nothing leaves the PC.

**Pictures by word**, for the same pictures as below: "turn this picture to the left" ("… around", "… by 90 degrees"),
"mirror this photo", "flip it" upside down, "make this picture black and white" ("… brighter", "… darker", "… sharper",
"… more colourful"), "crop this picture to a square", "put these pictures side by side" ("… below each other", "make a
collage of these pictures"; "dreh das Bild nach links", "mach das Foto heller", "leg die Bilder nebeneinander"). Each
makes a new file beside the old one (`picture_edit.rs`), and so do two at once: "make this picture black and white and
brighter", "mirror it and make it darker". "Put my last two screenshots side by side" takes the newest ones. "What does this picture say?" and "copy the text from this
picture" read its words on this PC; "describe this picture" asks the small picture model the room camera uses.

**A picture's background by word**, for the picture open in front, those selected in the file manager or "my last
screenshot": "remove the background of this picture" ("cut me out of this picture", "stell das Bild frei") saves the
subject alone as a PNG, "make the background of this picture white" puts a colour behind it, "blur the background of
this picture" leaves only the subject sharp (`cut_out.rs`). The network is the one of a photo turned into 3D, runs on
the processor at the lowest priority, about ten seconds a picture, and wants 8 GB of free memory meanwhile (else he says so);
the picture itself stays as it is.

"Where is my mouse?" ("I can't find my cursor", "wo ist mein Mauszeiger?") draws brackets that close in on the pointer.

**"Make a QR code for my WiFi"** ("what's my WiFi password?", "zeig mir den WLAN-Code") shows the WiFi this PC is on,
or was on last, as a code that a phone's camera takes. It holds the password: he neither says nor notes it, friends in a
call can't ask for it, and the picture is deleted after ten minutes.

"Find duplicate files in my Downloads" ("find duplicate photos in my Pictures", "finde doppelte
Dateien in Downloads") compares the files of the same size by their SHA-256 and lists the groups
in a window of their own, the most space wasted first. Sir switches on the copies that are to
go; nothing is chosen for him, the last copy of a group always stays, and one key moves what he
chose to the Recycle Bin. Without a folder it looks in Downloads (Pictures for photos).

A drive that runs low (under 5 GB free, or under 10 % and under 20 GB) is named once a day with
what is left, and the disk map is offered.

Every block of a report on the board has a right-click menu (copy, pin, maximize, export to
Markdown or JSON, close), and new windows are placed so that they never open on each other or
on the core.

## Games

Beside a game J.A.I. gives way without going quiet. Behind a fullscreen game his board draws a few
frames a second at most and only the small orb moves, by itself; seen on another monitor he draws
at most 30. While a game runs, talk near the microphone, and in a Discord call he listens to, is
first heard by the small Whisper model on the processor (`stt.rs`, the scout), in standby too, where
the others are not loaded at all. A sentence is taken in once: whether it is English or German is told
from the same reading its words are written from, where it was read again for the other language
before (every third time in a talk that mixes both). Only what may be meant for him, a sentence with something like
his name in it or the answer to a question of his, goes to the large model on the graphics card, so
orders are understood as well as without a game. A plain order the small model heard clearly, in which
no name, title or number has to be told from another like it ("what time is it?", "pause", "cancel the
timer"), is carried out from that at once: the card stays with the game, and the answer comes sooner.
A document index waits while a game is on a screen.

Half an hour after your last order he gives the graphics card back and goes to rest. When people go
on talking near him (for a minute and a half, with no game running), his ears stay on the card until
they are done: on the processor each sentence would take eight threads for seconds.

Before anybody writes a sentence down, an ear that knows a single word listens to it (`name_ear.rs`):
his name. It takes about a fortieth of the work, and what surely holds no call of him is not written
down at all, nor is it asked whose voice it was. In talk that isn't for him that is about every second
sentence. In standby, too, he only listens for his name. While somebody is still speaking he looks into
the beginning of a sentence only when that ear thinks it may hold his name; else he waits for the
first pause (before, he looked into four beginnings of ten, now into one of twelve). That ear spares work and decides nothing:
where it is not sure he hears the sentence as before, and it is not asked at all after 20 seconds of
quiet, while he waits for an answer or you are talking with him, while he watches with the camera or
shows your words as you speak, or when you call him by another name than Jay. How low one of your
calls may come out it learns from your own calls on this PC, and it keeps their scores alone. What it
passed over stays in memory as sound for 25 seconds, so that "Jay, do that" still finds the words
before it. The net under it is Google's speech embedding (Apache-2.0, 1.3 MB, as in
[openWakeWord](https://github.com/dscripka/openWakeWord)); what it listens for was taught here, with
made-up voices.

The same ear goes along with everything that is being said, every part of it once: about a
twenty-fifth of one core while somebody speaks, nothing while it is quiet. Only where it finds his name
does the good ear read the few seconds around it, up to five times until the order is clear.

In a loud room (its quietest tenth of six seconds over −42 dB) the ear for speech and that ear hear the
sound without its music and noise as well: [GTCRN](https://github.com/Xiaobin-Rong/gtcrn) (MIT, half a megabyte,
a twenty-fifth of a core; `loud_room.rs`), with a seventh of the raw sound left in it. Where somebody talks whose
voice is not yours, [VoxLock](https://huggingface.co/arbazsiddiqui/voxlock) (Apache-2.0, 78 MB, fetched once) takes
your voice out of it as it goes on: about half a core, only while others talk, not beside a game, and not on a
processor that cannot keep up with it. After half an hour of talk without an order in it (a television's, perhaps)
it listens only where the small ear may have heard his name. A sentence that leads nowhere under music goes
through [DPDFNet](https://huggingface.co/Ceva-IP/DPDFNet) (CEVA, Apache-2.0, 14 MB, fetched once), which takes the
music away: a second or two for one sentence. For your sentences in a quiet room none of this runs.

"How are my frames?" ("wie viele FPS habe ich?") counts the game's pictures for two seconds and
tells the frame rate and the slowest hundredth. "Why is my game lagging?" ("warum ruckelt mein
Spiel?") adds what holds it back and what helps: the card's memory (and which program holds how much
of it), heat, the PC's memory, another program on the processor, the card or the processor
themselves, or a frame limit. "How did my game run?" tells the last session beside the ones before
it. The frames are read from the X server's Present events (`frames.rs`), so nothing is put into the
game; Windows shows them to administrators only, and there he only names what holds the game back.

"Does Elden Ring run on Linux?" ("läuft Fortnite unter Linux?") asks Steam for a Linux version,
ProtonDB for its players' verdict and Are We Anti-Cheat Yet for whether its anti-cheat allows Linux.
Only the game's name and its Steam number go out.

"Let's play chess" ("lass uns Schach spielen", "play chess against Ada as black") opens a board. Say
the move ("knight to f3", "pawn takes d5", "castle short", "Springer auf f3", "d2" when he asks which
piece), click it or drag the piece. "Give me a hint", "take my move back", "make it harder", "whose
move is it?" and "I resign" do what they say. While it is your turn a legal move needs no name in
front of it, for ten minutes after the last one. One game is kept, across a restart too.

- **Opponents.** NEW GAME lists eleven of them with their Elo, from Toby (250) to J.A.I. himself
  (2200), and "Two players" for a friend beside you. "Play chess against a 1500" picks the nearest.
  They differ in how far they look ahead, how much they misjudge a move and how often they overlook
  the answer to it. The numbers are estimates on chess.com's scale: the opponents were rated by games
  against each other, with Turing's Turochamp (rated on Lichess) at the lower end and a standard set
  of 24 test positions at the upper one. Beside a running game J.A.I. thinks a third of a second
  instead of one and a half, and plays a little weaker.
- **Arrows and squares.** Drag with the right mouse button for an arrow, right-click for a square;
  Shift, Ctrl and Alt give other colours. The same mark again removes it, a left click clears all.
- **Looking back.** The arrow keys, the keys under the moves or a click on a move show the board as it
  stood then. Under the moves stands the opening's name, from the first move that has one.
- **The review.** When a game is over, REVIEW ("review the game", "how did I play?", "zeig mir meine
  Fehler") has J.A.I.'s own engine judge every position, in about ten seconds for a long game. Each
  move gets a sign as on chess.com, from Brilliant to Blunder, by how much of its side's chances it gave
  away: up to 2 % is excellent, 5 % good, 10 % an inaccuracy, 20 % a mistake, more a blunder. Beside the
  board stand how accurately both sides played, a graph of White's chances (a click goes there), what
  the move cost and, as a green arrow, the better one. PLAY FROM HERE takes the game up again at the
  position shown. His judgement is that of a player of about 2200, not of Stockfish.
- **Puzzles.** PUZZLES ("give me a chess puzzle", "a harder puzzle", "gib mir ein Schachrätsel") puts a
  position from a real game on the board: find the best move, then the next. The other side's move opens
  it. There are 2,991 of them, the next one always near your own puzzle rating, which starts at 800 and
  moves as ratings do. HINT shows the piece, a second time the move, and leaves the rating as it is; a
  wrong move or SOLUTION costs some. Where it is mate, any mate counts. "What's my puzzle rating?" is
  answered aloud, and MY GAME ("back to my game") brings your own game back.
- **Openings.** "Teach me the Italian game" ("practise the Sicilian Defense with me", "show me the London
  system", "bring mir die Sizilianische Verteidigung bei") plays the most travelled line of it with you
  (`chess_openings.rs`, from the same book that names your games). First an arrow shows each of your moves,
  then you play the line from memory; a wrong move goes back and the arrow comes for it. ANOTHER LINE
  ("another line") is the next variation, AGAIN the same once more. A defence you play with Black, the rest
  with White, unless you say "as white". It touches neither your own game nor your record. "What's the idea of the
  Italian game?" ("explain the Sicilian Defence", "why do people play the London system?") tells you what both sides
  of eighteen well-known openings are after (`chess_ideas.rs`) and asks whether to teach it to you; "what should I play
  against e4?" (d4, c4, or one of those openings) and "which opening suits an attacking player?" ("a solid one", "a
  beginner") name some.
- **Clocks.** Under NEW GAME you choose one: 1, 3, 5, 10 or 30 minutes a side, 3 with 2 seconds a move or
  15 with 10. By voice: "play chess with five minutes", "a blitz game of chess". They run once both sides
  have moved and stand still while the board is closed. Whose time is up has lost; against a bare king it
  is a draw.
- **Moves made ahead.** While the other side thinks, make your next move: both squares turn red, and it is
  played the moment it is your turn, if it can be. A click takes it back.
- **Games from elsewhere.** Copy a game as text (PGN; chess.com and Lichess offer it under Share) and
  press Ctrl+V on the board, pick "A game you copied" under NEW GAME, or say "review the game I copied".
  Your own game waits meanwhile. COPY, or "copy the game", gives yours out in the same form.
- **Who stands better.** A bar beside the board shows it, always in the review and in a running game when
  LOOK says so. "Who is winning?" and "what opening is this?" are answered aloud.
- **Sounds.** Wood on wood for a move, a capture, castling, and a note for check, a new queen and the end,
  made by J.A.I. himself. LOOK turns them off, and so does "turn the sound effects off".
- **The look.** LOOK offers 24 boards: chess.com's in its own colours (Green, Brown, Blue, Walnut,
  Marble, Icy Sea, Newspaper and more) and J.A.I.'s black glass, or any two colours. There are eight
  sets of pieces, and switches for the squares' names, a piece's ways and the last move. By voice:
  "make the chess board blue", "use wooden chess pieces", "turn the board around".
- **Your record.** Every finished game against one of the opponents is counted from now on: "what's my
  chess record?", "how many chess games have I won against you?", "who won our last game?".
- **In depth.** IN DEPTH in LOOK, or "make the chess board 3D" ("mach das Schachbrett 3D"), puts a wooden
  board with turned men before you, seen from your side: the one "Rook B1" is played on
  (`concert_chess.rs`, `Deep`). You take a man where you see him, by his head as well, and he stays in the
  hand where you took him. The squares keep the colours of the board you chose. "Make the chess board
  flat" brings chess.com's back, which is what you start with.
- **How the pieces move.** At chess.com's speeds: MEDIUM (0.18 s), FAST (0.1 s), SLOW (0.5 s), DYNAMIC
  or not at all. A taken piece fades as the other arrives. With DYNAMIC it bursts, the marks grow and a
  king in check shivers. A move that would leave your king in check makes its square blink three times
  instead. When the game is over each king wears a sign, and paper falls if you won. By voice: "make the
  chess pieces move faster".
- **Pieces of your own.** chess.com's piece pictures belong to it, so they are not in here; "Clean" is
  drawn in that style. SETS OF MY OWN opens a folder for twelve pictures you have (`wk`, `wq`, `wr`,
  `wb`, `wn`, `wp` and the same with `b`, as PNG, JPEG, WebP or SVG): they stand on the board just as
  they are. Each folder beside it is another set.

The rules, the evaluation and the search are his own (`chess_engine.rs`), the pieces his own drawings
(`chess_look.rs`), the sounds and the review his own too (`game_sounds.rs`, `chess_review.rs`); nothing
is fetched and nothing leaves the PC. The openings' names (`assets/chess_openings.txt`) and the puzzles
(`assets/chess_puzzles.txt`) come from Lichess's collections of
[openings](https://github.com/lichess-org/chess-openings) and [puzzles](https://database.lichess.org/),
which are in the public domain (CC0).

### Target practice

“Start target practice” (“Starte die Zielübung”) opens a window full of nothing, until you shoot the
first target in its middle. Then twenty-four of them come up, one in every part of the window: eight
alone, eight in pairs, eight in threes that drift. Each shows in its ring how long it still stays.

Shoot with a pinch of your hand, moving or still, or with the mouse. A hit is worth 50 points, up to
75 more in the middle and up to 75 more when it was quick. Each hit in a row is worth a tenth more than
the last, up to twice as much. “What's my best score at target practice?” tells your best by hand and
with the mouse; they are kept apart.

With your hand it is also a lesson, for him. Once he has been
[shown your screens](#where-your-finger-points), every shot tells him where you meant to point, for
he knows where the target stood. The end of a round says how far off he read your finger in its first
third and in its last. The window is as large as your screen allows, so that he learns all of it.

## Everyday helpers

Small helpers with no model and no network, in English and German:

| Say | He does |
|---|---|
| "Flip a coin", "flip a coin three times", "roll a d20", "roll two dice", "würfle" | a coin or dice |
| "Choose between pizza and pasta", "choose for me: pizza or pasta", "who should start, Max or Tim?" | one of them, by chance |
| "Pick a number between 1 and 50", "choose between pizza and pasta" | a random pick |
| "What day is 100 days from now", "add six weeks to 2 February", "welcher Tag ist in 100 Tagen" | date sums |
| "What date is next Friday", "what day is the 3rd of March", "welcher Tag ist der 1.1.2027" | the weekday and the date of a day |
| "Restart Discord", "close and reopen Firefox" | a program of yours closed and opened again |
| "Close Word", "quit Firefox" | its windows are asked to close; if one stays open, perhaps asking whether to save, he asks before he ends it by force |
| "Force quit Firefox", "kill Discord", "close Word without saving" | asked to close, and ended if it won't |
| "Stop showing me the radar", "hide the weather" | what he shows of that name goes away |
| "Hide Discord", "hide this window" | the program is minimised |
| "Press space", "press control S", "press F11", "press down three times", "drück Strg S" | any key or shortcut, for the program in front |
| "Save the document", "print this page", "cut this", "redo", "reload" | the program's own keys for it |
| "Turn everything off", "mach alles aus" | he asks whether you mean the music, the screens or the PC |
| "Is the music off", "is the music still on" | what plays, or that nothing does |
| "Read my notifications", "what did that notification say" | the newest three of the last twelve hours, or the last one |
| "Reopen the last program I closed", "bring back the window I just closed" | the program you used last that no longer runs |
| "What's my uptime", "how long has my PC been on" | how long, and since when |
| "How much memory is Firefox using", "how much CPU is Discord using" | what that one program takes: its true share of the memory, and of the processor |
| "What did I just ask you", "was habe ich gerade gesagt" | the last thing he heard from you, word for word |
| "Type hello world", "type good morning and press enter", "tippe Hallo Welt ein" | these very words, typed into the window you are in; "type my address" types the snippet of that name |
| "What lists do I have", "make a list called Packing", "add milk and eggs to my grocery list", "is milk on my list", "how many things are on it", "take off the last one", "do I have a packing list" | lists of any name; the grocery list is the shopping list, a task list the to-do list, and with no name the checklist is meant |
| "What's on my shopping list", "read me the to-do list", "what did I note yesterday" | what is still open on it; that day's notes |
| "What did I just download", "was habe ich gerade heruntergeladen" | the newest file in your downloads and how old it is; he offers to open it |
| "When does the next bus leave", "wann fährt der nächste Bus" | the departures of the nearest stop where buses call (asks Transitous for them) |
| "Is night light on", "are the subtitles off", "is Bluetooth on" | he looks, and offers to switch on what is off |
| "How are you", "good night", "thank you", "I'm bored", "sing me a song", "how old are you", "who made you" | small talk, answered at once by himself; a rule, a protocol or anything you taught him goes first |
| "What's the capital of Canada", "what currency does Japan use", "is Sydney the capital of Australia" | 190 countries and the states and provinces of the USA, Canada, Germany, Austria and Australia, from a table of his own, without the internet |
| "What time is it in Tokyo", "what's the time difference between London and Tokyo", "convert 9 am CST to EST", "what time is it in New York when it's 8 pm here", "what's the time in UTC" | other places' clocks, side by side with yours or with each other |
| "What's the bitcoin price?", "how's the DAX doing?", "how much is a share of Nvidia?", "wie steht die VW Aktie?" | what it stands at now and how far it moved today (`prices.rs`): coins, gold, silver, platinum, oil, the big currencies and indices and any firm's share, from Yahoo Finance; also as a widget |
| "Who sings Hotel California" | the artist, out of your own music library; a song that is not in it is looked up |
| "What are the lyrics to Nightrider" | he offers to play it, with its words on |
| "Tell me a joke", "give me a riddle", "tell me a fun fact" | one from a hand-picked list, none twice before all were told; "another one" brings the next; your guess, or "I give up", ends the riddle |
| "What week is it", "welche Kalenderwoche haben wir" | the calendar week (ISO 8601) and its Monday and Sunday |
| "What day of the week is Halloween", "is the 24th of December a Thursday", "how long until midnight", "how many hours until New Year" | a feast is its next one; hours and minutes until a time |
| "Half of 250", "add 19 percent to 250", "what percentage is 30 of 120", "the average of 4, 8 and 15", "5 feet 11 in centimetres", "is 97 prime" | everyday sums, worked out exactly instead of guessed by the model |
| "What time is it in five hours", "what is 2 hours 45 minutes before 7 am", "how long is it from 9:40 to 13:15", "a film starts at 20:15 and runs 142 minutes, when does it end", "when do I have to leave to be there at 8 if it takes 45 minutes" | times of day, added up; two times without am or pm are the nearest pair |
| "How long does it take to drive 120 km at 80 km/h", "how fast is 90 km in 45 minutes", "how long does a 50 GB download take at 100 megabits" | a way, a speed and a time: two of them make the third |
| "What's another word for happy?", "what's the opposite of brave?", "what rhymes with time?", "what does ephemeral mean?", "was ist ein anderes Wort für schön?", "was reimt sich auf Haus?" | looked up in a dictionary (Datamuse, for German OpenThesaurus and Wiktionary; only the word is sent), the best four said, up to eight shown |
| "What is Schmetterling in French?", "was heißt although auf Deutsch?" | a single word comes out of Wiktionary, the first word of each sense; a sentence, or a word that stands in none, is his language model's |
| "Which is bigger, 9.9 or 9.11", "how many letters are in banana", "how many r's are in strawberry", "spell lemon backwards", "what comes after Q" | figures and letters, counted instead of guessed |
| "I have 50 euros and buy two games for 12.50 each, what's left", "a bus holds 52 people, how many buses do 180 people need" | the language model writes the sum, with the numbers of the story and no others; the calculator works it out and he tells both. A sum that leaves a number out, or that comes to something else than the model expected, is worked out a second time; where the doubt stays he says that he isn't certain, and answers as in any talk |
| "What are the factors of 12", "is 84 divisible by 7", "what is the remainder of 17 divided by 5", "prime factors of 84" | worked out |
| "Solve x squared minus 5x plus 6 equals 0", "what are the roots of x² - 4", "is x = 2 right for …" | equations of the first and second degree, with every step in a window |
| "The area of a circle with radius 5", "the hypotenuse of a triangle with sides 3 and 4", "the volume of a cylinder with radius 2 and height 5" | circles, triangles, rectangles, cubes, boxes, balls, cylinders and cones, with the sum behind it |
| "The greatest common divisor of 12 and 18", "simplify 12 over 18", "3/4 plus 1/6", "0.75 as a fraction", "the derivative of 3x² + 2x" | worked out exactly; fractions stay fractions |
| "What's my best subject", "what do I need in the next test to get 12 points in maths" | from the points he has been told ("I got 13 points in physics") |
| "Send Max my shopping list" | what is still open on it, as a WhatsApp message; he asks before it goes |
| "How do I get better at chess", "what should I cook tonight", "what do I do on a rainy Sunday" | advice from the language model, never an order to one of his tools |
| "When is Easter", "when does winter start", "when do the clocks change", "how many days does February have", "wann ist Muttertag" | the calendar's own days; moving feasts as they are kept in Germany |
| "Use the larger language model", "which language model are you using", "switch back to the small model" | the larger model on the graphics card, on or off, and who answers now (see "How he understands you") |
| "How long does it take to drive from Berlin to Munich", "how long is the drive to Hamburg" | the way by road and its time without traffic (asks OpenStreetMap and OSRM) |
| "255 in hex", "0xff in decimal", "37 in binary" | a programmer's calculator |
| "2026 in Roman numerals", "what is MMXXVI in numbers" | Roman numerals both ways, 1 to 3999 |
| "Subnet for 192.168.1.0/24" | network, broadcast, host range and count |
| "Base64 encode my clipboard", "sha256 of my clipboard", "pretty print the JSON in my clipboard", "make my clipboard uppercase", "sort the lines in my clipboard", "count the words in my clipboard" | the result back to the clipboard |
| "Make me a strong password (with 24 characters)" | 8 to 128 characters, to the clipboard only: never said, shown or logged |
| "Split 84 euros between 3 with 10 percent tip" | a bill split to the cent |
| "Which is cheaper, 750 g for 2.49 or 1 kg for 3.10?" | Compares up to six offers by unit price. Try "compare prices 6 x 330 ml for 3 or 2 litres for 3.20" for multipacks or "which is cheaper, two for five euros or three for seven euros?" |
| "Track the price of the RTX 5070 and tell me when it drops below 500 euros", "tell me when the Steam Deck costs less than 300 euros" | Watches Kleinanzeigen and Geizhals every now and then, leaves broken ones out, and says so once something is offered at that price or less. Without a price he asks for it. "What prices are you watching?" lists them, "has the price of the RTX 5070 dropped yet?" looks at once, "stop watching the price of the RTX 5070" ends it. |
| "I lent Max my charger", "who has my charger?", "Max gave it back" | A local lending list. Say "show my lending history" to include items already returned. |
| "Max lent me a book", "I borrowed a book from Max", "what do I need to return?", "I gave it back to Max" | Keeps incoming loans separate. He asks for the item if several could match. |
| "Finish together at 19:00, rice 20 minutes and vegetables 10 minutes" | Works back from the next local finish time. Say "set those start reminders" within ten minutes to add reminders. |
| "When is golden hour (tomorrow)", "moon phase tonight", "when is the next full moon" | at your home, worked out offline |
| "When should I go to bed if I have to get up at 6:30", "if I go to bed now, when should I get up" | bedtimes or alarm times in 90-minute cycles of sleep |

Golden hour is the sun from the horizon to six degrees up; the moon's phase is the mean synodic
month (right to about a day), and the next full or new moon is worked out to a few minutes. Sleep
is counted as six, five or four cycles of ninety minutes plus a quarter of an hour to fall
asleep; a bedtime with no am or pm is the evening. Days until a date and unit conversions stay
with the calculator, sunrise and sunset with the sun order. The clipboard is Klipper on KDE.

### What you tell him to remember

| Say | He does |
|---|---|
| "Remember that my bike lock code is 4711", "keep in mind that Max is allergic to nuts", "my favourite colour is yellow" | keeps it at once and says it back, so that you hear a word he took wrongly |
| "What's the code of my bike lock", "what is Max allergic to", "do you know where the spare key is" | the answer, in your own words |
| "What do you know about Max", "what do you know about me" | what he was told, four things at a time |
| "Remember that my bike lock code is 4712" | the new one takes the old one's place |
| "Forget the bike lock code" | it is gone; "undo that" brings it back |
| "What's my locker code", when you never told him | he says so and makes nothing up |

No model takes part in it (`facts.rs`): he answers only where a kept fact holds every word you ask
about, and leaves every other question to the rest of him. A birthday, a place you put something and
a thing you lent go to the lists that already keep them; "where is my bike?" is answered from there,
unless the camera has seen it since. What only passes ("tomorrow", "next week")
is no fact but an appointment or a reminder. The facts lie in his database on this PC, in plain text,
and only you can ask for them, never a friend in a call. German sentences, and longer ones, still
take the language model a few seconds.

## Reminders, habits and your day

- **Alarms.** "Wake me at 6:30 every weekday", "set an alarm for 7 on Saturday to call Max",
  "wake me tomorrow at quarter to 8 with playlist Morning", "wake me with Highway to Hell at seven", "weck mich jeden Werktag um halb sieben".
  A time may be said in words anywhere: "half past six", "seven fifteen", "viertel vor acht", "ten to midnight",
  "half an hour before eight", "ten minutes before 7:30",
  "shortly after midnight". Several days stand in one sentence: "on Monday and Wednesday at six", "montags
  und freitags", "Monday to Thursday", "every day except Sunday", "but only on weekdays".
  So may a date, a feast or your school days: "on January 3rd at 9", "on New Year's Day at 10", "on
  school days at 6:30". "Make sure I'm up by six" and "don't let me sleep past seven" set one, "I need
  to get up at ten" is offered. "Cancel my alarm for tomorrow" and "don't wake me tomorrow" leave out
  that day alone, and "move my alarm to 8" moves the next one. "Cancel the seven o'clock alarm" takes that one,
  "cancel all alarms except the one at eight" keeps that one, and where several can be meant he asks which.
  "Set alarms for 7, 8 and 9" sets three. With his app your iPhone rings with them (the guide's "iPhone app").
- **Right after it.** What he has just set may be changed by a word: "make it eight", "no, at ten",
  "an hour later", "make it Friday", "cancel it", "never mind". That goes for an alarm, a reminder, a
  timer, an appointment and an order put off, for two minutes and until you speak of something else;
  thanks end nothing. An hour without its half is the one nearer to the old one. "Undo that" brings back
  a cancelled or moved alarm, reminder or appointment as it stood. By name it works at any time: "move
  my reminder to call Max to five", "change the timer to fifteen minutes". The alarm, reminder or
  timer you only ask after counts as well: "when's my alarm?" and then "make it eight".
- **Any order, put right in a word** (`corrections.rs`). "No, Firefox", "I meant Hamburg", "Spanish
  instead", "not fifty, eighty", "the right one": his last order again with that one thing changed,
  within two minutes and as long as nothing else was said. He does it only where the new sentence is
  read, without the language model, as the same order with just that changed; else the model answers
  as before. "And Discord too", "the same for Firefox" goes on with something else, "make it 40" after
  "volume up", "a bit darker" after a brightness and "too far" after a scroll go on from there, "do that again" does it
  once more, and after "wrong one" he asks "Which one, Sir?". What would be left beside the right one
  (a window of his, a note, a lamp that was not meant) is taken back first; a program he opened stays
  open. Messages, the calendar and the PC's power are never put right this way. With "answer only to
  his name" on, his name belongs before it.
- **What an order lacks.** "Set a timer", "wake me up tomorrow", "remind me to call Max", "send Max a
  message", "take a note": he asks for the one thing that is missing ("For how long, Sir?"), and
  your next words within twenty seconds complete the order, with his name or without. "Never mind",
  a question or another order ends it.
- **What you must do.** "I have to call Max at three" or "I need to leave in twenty minutes" is offered
  as a reminder, "I need to get up at seven" as an alarm, and a yes sets it.
- **Appointments you tell him of.** "I have a dentist appointment on Friday at three" is offered for
  your calendar and entered on your yes. "Move the training to Friday at half past four", "delete
  the dentist appointment" and "add lunch with Max from one to half past two" read times in words, and
  the day may stand apart from the hour ("at three with Dr Mueller on Friday"). "Add gym to my
  calendar every Monday at six" is a series: every day, weekday, other week, month or year, at the
  same hour in summer and winter; it goes as a whole when he deletes it. "Push my meeting back
  by an hour" and "cancel my meeting with Lisa and reschedule it for Thursday" move one. Before he
  deletes one he names it with its day and hour; when several could be meant he names them and asks
  which. "Clear my calendar for Friday" and "cancel all my meetings tomorrow" are all of them: he
  says how many, names them and waits for your yes; "undo that" brings every one back. What repeats
  stays, and he never empties a whole calendar: without a day he asks for which. "Create an event
  called summer party" asks when.
- **Your day, told.** "What's my schedule tomorrow", "am I free at four", "am I busy this weekend",
  "what do I have between one and three pm", "when is my next meeting", "when is my dentist
  appointment": from your calendar and the timetable together, in one sentence.
- **An order for another day.** "Open Spotify tomorrow at eight", "on Friday at six play some jazz",
  "the day after tomorrow at eight, open Discord", "in two weeks at eight …" is
  carried out on that day and hour, also when he was started again in between. The time may come first,
  with a pause behind it ("in ten minutes, turn the music off", "until six, mute Discord") and with his
  name there ("at eight, Jay, lock the PC"). A time said roughly is that time ("in about ten minutes",
  "around eight", "an hour from now", "so um acht"), one with minutes keeps them ("in 1 hour 30
  minutes", "um 6 Uhr 45"), "a couple of minutes" are two and "a few" five
  (hours, days and weeks: three), and "on the first of January" or "on the first Monday of the month" is a
  date like "on January 1st": so it is for alarms, reminders and the calendar, too. "Shut down the PC
  tonight" and "in the evening, turn the volume down" lack their hour: he asks for it instead of doing it
  now, and at "later, turn the music off" or "in a bit" he asks when. "Every day at 7:30 open my calendar"
  becomes a rule on the protocols' page, in whatever order you say it ("every morning play music at
  seven", "mach jeden Abend um zehn die Musik aus", "mach abends um zehn …"; "um zehn abends" is only
  today's); at "lock the PC every night" he asks for the hour,
  and "every hour" he says he can't do that so often and asks whether to do it now. What a reminder, a
  message, a note or a search says about the PC's power never touches it ("remind me to lock the PC").
- **By the sun.** "Turn on night light at sunset", "do not disturb until sunrise", "remind me to water
  the plants when it gets dark": the next sunset or sunrise at your home, worked out on this PC.
  "How long is the day today?" tells how long the sun is up.
- **Reminders for a moment.** "When I leave the room, remind me to take my keys", "remind me to save when
  Blender closes", "remind me to install it when the download is finished": he says it when that
  happens, once. With "whenever" or "every time" it is each time ("list my rules" shows both).
  The words may stand in any order: "at six, remind me to stretch", "tell me in ten minutes to check
  the oven", "kannst du mich um sechs an die Wäsche erinnern?".
- **Every so often.** "Remind me every hour to drink water", "remind me every 20 minutes until six to
  look away from the screen", "erinnere mich alle zwei Stunden ans Lüften": he says it each time, to
  the end you name or until "cancel the water reminder". While nobody seems to be at the PC (half an
  hour without a key or the mouse, nothing playing, nobody before the camera) he keeps quiet and goes
  on when you are back. What comes every four hours or more, such as pills, he says all the same.
  "Every two days at six", "every other day" and "every two weeks on Friday" work too (at nine without
  a time), and "every month" is the first. "Every first Monday of the month", "every last Friday" and
  "on the last day of every month" are such days as well, and "every last Sunday in October" is one day
  a year. "Starting at six" or "ab sechs" is when it begins, "every hour at half past" the minute. A day
  beside it bounds it: "every hour tomorrow morning", "tomorrow from nine to five", "every 20 minutes
  this evening" (a whole day is nine until ten at night). "Make the water reminder every two hours"
  changes it, and "a daily reminder at six" is one, too. An end only you can see, "until he answers", is none to him: he goes on until you stop him, and says so.
- **The time itself.** "Tell me the time every hour", "sag mir jede halbe Stunde die Uhrzeit": he says
  it on the hour and the half hour, until "stop telling me the time".
- **Reminders and timers.** "Remind me at 3" is the next 3 o'clock by day: this afternoon, or
  tomorrow's; the night only if you say so ("at 3 am", "tonight at 1"). A day without a time is at
  nine ("tomorrow", "the day after tomorrow", "next week on Friday", "this weekend"), "in the
  evening" at seven, and a day counted ahead: "a week from Friday", "Freitag in einer Woche", "in a
  fortnight", "in two months". A day that belongs to the task stays there: "remind me tomorrow to book the
  tickets for next week". Timers take any length and a
  name: "an hour and a half", "one minute thirty", "ten minutes for the pasta". "Add two minutes to
  the timer" ("gib dem Timer noch zwei Minuten") makes one longer, also when it has rung. What rang in the last ten minutes comes back
  with "snooze", "five more minutes", "not now, in two hours" or "remind me again in an hour": without a time a timer gets
  five minutes, a reminder ten, and "later" is half an hour. Right after one is set, "when's that due?" tells its time.
  Without a day it rings the next time the clock shows that time; said between midnight and five, "tomorrow" is the day that comes. With a playlist the music fades
  in and the morning briefing follows. "Snooze" brings it back in nine minutes with its music and
  what it was for. "Turn off the alarm" ends the one that rings; said at any other time it cancels
  them all.
  What you say before it counts: "I have to call Max, remind me at five", "the pizza is in the
  oven, remind me in ten minutes", "I have a dentist appointment tomorrow at three, remind me an
  hour before" (or "the day before": at seven that evening). Dinner, a concert or a film "at
  eight" is in the evening. "Remind me an hour before my dentist appointment" takes its time from the
  calendar or the timetable, "a week before Max's birthday" and "two days before Christmas" ring at
  nine that morning. "Tell me when it's five" is a reminder too.
- **Recurring reminders.** "Every weekday at 7 remind me to take my vitamins", "remind me every
  Monday at 18:00 to put the bins out", "erinnere mich jeden Montag um 18 Uhr an die Mülltonne".
  Every day, weekdays, weekends, named weekdays, a day of the month ("every month on the 1st") or of
  the year ("every year on March 3rd"). "What are my recurring reminders" lists them;
  "cancel the Monday reminder" or "cancel the vitamins reminder" ends one. The time is a local
  clock time, so it survives the clock change.
- **Birthdays.** "Max's birthday is on March 3rd", "add my brother's birthday on April 20th", "it's my
  mother's birthday today" are kept; "when is Max's birthday" and "whose birthdays are coming up" tell
  them, and he notes one the evening before. "My birthday is on 3 May" keeps yours, for "how many
  days until my birthday"; that morning he congratulates you.
- **Silence for a while.** "Don't talk for an hour", "be quiet until six" switches his voice off for
  that long, and he writes instead.
- **Habits.** "Log that I worked out", "I drank water", "did I work out today", "show my streaks",
  "how long is my reading streak", "ich habe trainiert". After three logs a habit has a usual
  time; if it is still missing then, one gentle line a day (never in a game, a call or Away Mode).
- **Weather.** "What's the weather?", "will it rain tomorrow?", "how warm is it?", "how windy is it
  this weekend?", "do I need an umbrella?", "brauche ich morgen einen Regenschirm?" are answered
  from the forecast in one sentence, and so are "this week", "next week", a day by its date, the UV
  index, fog, clouds, storms and "should I wear shorts tomorrow?". "Will it rain in New York tomorrow?"
  takes that place's own forecast and its own day; while the Earth is up it flies there instead.
- **School.** "Do I have school tomorrow?", "when does school start on Monday?", "when is school
  over?", "what lesson do I have now?", "what do I have next?", "when is my next exam?", "habe ich
  morgen Schule?" are answered from WebUntis's timetable in one sentence. A cancelled lesson does
  not count; after the last one "what do I have next?" tells the next entry of the calendar. "Which
  lessons are cancelled?", "is anything cancelled tomorrow?", "do I have a substitute teacher?",
  "is maths cancelled on Monday?" and "fällt morgen was aus?" tell what differs from the timetable.
  One subject is told by "do I have sport tomorrow?", "when is my next maths lesson?", "what room is
  physics in?" and "who teaches English?", one lesson by "what do I have in the second period
  tomorrow?" (a cancelled one keeps its place); "how long do I still have school?" counts to the last
  bell. "How long until the holidays?", "when do the Easter holidays end?", "when does school start
  again?" and "when is my next day off?" come from the timetable's own holidays. "Wake me up an hour
  before school" ("set an alarm for school tomorrow": he asks how long before) counts back from the
  first lesson that takes place ("always wake me an hour before my first lesson" makes an alarm of it that does so every day: see the guide's
  "iPhone app"), and "remind me tomorrow after school to buy bread" waits until ten
  minutes after the last one ("before school": three quarters of an hour before the first).
- **Homework by word.** "I have maths homework for Monday, page 45", "add physics homework by
  Friday", "wir haben in Mathe Seite 45 auf" keep it on this PC, beside what WebUntis and
  itslearning announce: "what homework is left?" ("what's due tomorrow?") and the week ahead show both, "maths homework done"
  ticks it off, and at "I finished my homework" he offers to tick off all of it. Without a day it is due by the subject's next lesson. "Undo that" takes it back.
- **What today holds.** "What do I have to do today?" tells what still stands there: your calendar,
  school, reminders and the open items of your to-do list. With nothing there he offers to plan the day.
- **He sings.** "Sing me a song", "Sing me to sleep", "Sing a birthday song for Max", "Sing a song about my
  cat", "Sing these words: …", "Hum something"; then "Sing it again", "faster", "slower", "higher", "lower",
  "to another tune". The tune is composed here: stressed syllables on the beat, the tones of the chord where it
  counts, and the last line home on the keynote. He only sings his own songs and your words.
- **Where he parked.** "Remember where I parked", "I parked my bike on level 3" into the app (`src/parked.rs`): the phone's position of the last
  two and a half minutes and his own words. "Where did I park?" says how far and which way, a yes opens the phone's map.
- **Who owes whom.** "Max owes me 20 euros", "I paid Max back", "Who owes me money?" (`src/debts.rs`): one balance for each person.
- **Bedtime.** "When should I go to bed?" alone counts back from the next alarm within thirty hours.
- **Guess the place.** "Let's play guess the place": five of forty-two famous places from above (`src/place_game.rs`, drawn by
  `src/gui_place.rs`), without a name. A town, a land or the thing itself is a guess while one waits; the points fall with the distance.
  "Give me a hint" (200 points each), "I don't know".
- **Animal game.** "Guess my animal" (he asks, you say yes or no), "Think of an animal" or "Twenty questions" (you
  ask, he answers), "I give up" (`src/animal_game.rs`, one table, no language model).
- **A letter to your future self.** "Write a letter to my future self: … Open it in a year" (or on a date; a year where
  none is named), "Tell me in two years that …": a reminder of that day at ten (`src/future_self.rs`).
- **Interpreter.** "Be my interpreter for Spanish", "Interpret between German and Italian": whatever is said, in
  whatever voice, he says in the other language, until "Stop interpreting" or ten quiet minutes. Whisper has only
  those two languages to choose from meanwhile (`src/interpreter.rs`).
- **What a video says.** "What is this video about?", "What does he say about batteries in this video?", or with a
  link: from its subtitles, which yt-dlp fetches without the film (`src/video_words.rs`).
- **This day.** "What happened on this day?", "What happened on the 20th of July?", "Who was born on this day?":
  three of Wikipedia's list aloud, all of it on a card.
- **Counting reps.** "Count my squats", "count my push-ups", "zähl meine Liegestütze": the webcam reads how far you go down and up (or the
  arms), against how broad you stand there, and he counts aloud (`src/room_reps.rs`). Nine seconds without another one, or "stop counting", ends the
  set; "how many squats did I do this week?" adds them up.
- **Cooking along.** "Let's cook pancakes", "cook a risotto with me", "lass uns Kartoffelsuppe kochen": he takes a recipe from
  the BBC's open list of ten thousand (for a German dish, or one that is not in it, from a page of
  the web that marks its parts for machines), says what it needs and goes through it: "next step", "go back a step", "step 3",
  "what do I need?", "how much flour?", "stop cooking". A step with a time in it ends with "Shall I set a timer for 20 minutes?".
- **Rides.** "Plan me a ride of two hours", "plan a motorcycle tour of 100 km to the south", "plan mir eine Motorradtour": a round from home
  on small roads without motorways (`src/ride_planner.rs`, drawn by `src/gui_ride.rs`). Of three or four rounds the public Valhalla router
  makes, each towards another side, he takes the one with the most bends, the right length and little ridden twice, and says whether rain is
  likely. "Another ride", "send the ride to my phone" (a link for its map), "save the ride" (a GPX file in Documents/Rides).
- **The air.** "How's the air quality?", "How much pollen is there today?": the European index and what flies, as the widgets for them show it.
- **The sky tonight.** "Are there northern lights tonight?" gives the strongest hours of the night from NOAA's forecast against what it
  takes where you live; "Is the ISS visible tonight?" opens its passes. "Tell me when there are northern lights" has him
  look each evening and say so when they may be seen from home (off at first).
- **What to do next.** "What should I do next?" and "Anything important?" tell the one thing that presses
  most: what begins or falls due soon, an exam or homework of the next days, unread messages, cards to go
  over, the to-do list. Where he can help he asks, and a yes does it.
- **Links in an order.** "Play this on my TV https://…", "open …", "send … to my phone", "save … for later",
  "what is this video about …", or the link alone. A YouTube link goes to the TV's own app.
- **Flashcards about anything.** "Make flashcards about photosynthesis", "make me twenty flashcards on the French Revolution", "mach mir
  Karteikarten über die Zelle", "make flashcards from what I copied": out of Wikipedia's article or the copied text (`src/card_maker.rs`).
  Each card is a sentence of it with a gap; the language model only chooses the sentence and the word, so nothing on a card is made up.
  A photo in the app will do as well (Show him something, "Make flashcards of it"); a page of words and meanings becomes its pairs.
- **Plan my day.** Today's events, WebUntis lessons, due reminders and flashcards, with the free
  gaps until 21:00 filled by proposed blocks on a PLAN // TODAY card. "Accept the plan" turns the
  blocks still ahead into reminders.
- **Reading list.** "Save this page for later" keeps the page in front (a private window is
  refused); "what did I save", "open the first one", "remove that one", "clear my reading list".

## Developer orders

- **Standup.** "My standup", "what did I commit today / yesterday / this week": your commits
  (by `git config user.email`) across your projects folder, ~/Code, ~/Projects and the open VS
  Code project's neighbours, on a card, with one sentence of counts.
- **Git on the open project** (VS Code's last folder): "pull" (fast-forward only), "stash my
  changes", "switch to branch fix-login", "what changed since yesterday", "push" (asks first,
  never forced). git runs without a shell and never prompts.
- **Containers and ports.** "Which containers are running", "restart the postgres container"
  (asks first), "is port 5432 open". Docker, else Podman, on Linux and Windows.
- **Release and feed watcher.** "Tell me when ripgrep ships a new release", "watch this feed
  <address>", "what are you watching", "stop watching ripgrep". Checked every hour; each new item
  is said once and shown on a card.
