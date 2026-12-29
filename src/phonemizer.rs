//! Bilingual (British RP English + German) grapheme-to-phoneme conversion for Kokoro.
//!
//! Kokoro's voice identity lives entirely in its style vector; the pronunciation comes from the
//! IPA it is given. So one voice (the Fable/George blend) speaks German correctly when German
//! words arrive as German IPA: every phrase is split into English and German runs
//! (`language_runs`: umlauts, German function words, school/gym/calendar vocabulary, German
//! morphology, whole German sentences), each run is phonemised with its own eSpeak-NG voice
//! (`en-gb-x-rp` / `de`) and mapped into Kokoro's shared symbol table (`postprocess_en` /
//! `postprocess_de`), and the runs are joined into one IPA string for the same voice.
//! A whole sentence of another language he knows (`TONGUES`, a row each) is read by that
//! language's eSpeak voice, and his English can wear another accent (`ACCENTS`).
//!
//! Backends, fastest/best first:
//! 1. `libespeak-ng` loaded in-process (≈1 ms per clause instead of ≈100 ms per spawned
//!    `espeak-ng.exe`), punctuation preserved for Kokoro's prosody;
//! 2. the `espeak-ng` CLI;
//! 3. a small built-in lexicon + spelling rules (last resort, English rules only).

use crate::pattern::Regex;
use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::LazyLock;
use tracing::{info, warn};

const VOICE: &str = "en-gb-x-rp";
const GERMAN_VOICE: &str = "de";
const ESPEAK_CHARS_UTF8: c_int = 1;
/// IPA with '^' tying multi-letter phonemes ("a^ɪ"): bit 7 plus the tie in bits 8-23.
const ESPEAK_TIED_IPA: c_int = 0x02 | 0x80 | ('^' as c_int) << 8;
const AUDIO_OUTPUT_SYNCHRONOUS: c_int = 0x02;
const ESPEAK_INITIALIZE_DONT_EXIT: c_int = 0x8000;

type FnInitialize = unsafe extern "C" fn(c_int, c_int, *const c_char, c_int) -> c_int;
type FnSetVoiceByName = unsafe extern "C" fn(*const c_char) -> c_int;
type FnTextToPhonemes = unsafe extern "C" fn(*mut *const c_void, c_int, c_int) -> *const c_char;

/// The language of a run of words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En,
    De,
    Fr,
    Es,
    It,
    Pt,
    Nl,
}

/// Another language he can say: eSpeak's voice for it, what Sir calls it, the accented letters
/// it writes and its commonest words (none of them in `ENGLISH`). A language he is to learn is
/// one more row, if the voice model says its sounds: Whisper, reading five sentences of each
/// back on 2026-12-11, got every Spanish, Italian and Portuguese word, one French word in
/// twenty-three wrong and one Dutch word in twelve (Polish, Swedish and Turkish one in four
/// and worse, so they have no row).
struct Tongue {
    lang: Lang,
    espeak: &'static str,
    names: &'static [&'static str],
    letters: &'static str,
    words: &'static [&'static str],
}

const TONGUES: &[Tongue] = &[
    Tongue {
        lang: Lang::Fr,
        // (The library knows it by its file's name; only the command line takes "fr-fr" too.)
        espeak: "fr",
        names: &["french", "französisch", "franzoesisch", "français"],
        letters: "éèêëàâçîïôûùœ",
        words: &[
            "je", "tu", "il", "elle", "nous", "vous", "ils", "elles", "le", "la", "les", "un", "une", "des", "du", "de", "et", "ou", "où", "est", "sont", "suis", "êtes",
            "ai", "avez", "avons", "ont", "sera", "serai", "être", "avoir", "que", "qui", "quoi", "ne", "pas", "ce", "cette", "ces", "mon", "ma", "mes", "ton", "votre",
            "vos", "notre", "nos", "leur", "dans", "sur", "sous", "avec", "sans", "chez", "très", "bien", "merci", "bonjour", "bonsoir", "oui", "aujourd", "hui",
            "demain", "mais", "donc", "si", "au", "aux", "qu", "en", "se", "sa", "ses", "fait", "faire", "peux", "peut", "voulez", "veux", "dois", "ici", "aussi",
            "encore", "déjà", "toujours", "jamais", "rien", "quel", "quelle", "pourquoi", "quand", "monsieur", "madame", "voilà", "alors", "puis", "après", "avant",
            "pendant", "depuis", "entre", "vers", "cela", "ça", "désolé", "prochain", "beaucoup", "salut", "nuit", "bonne", "jour",
        ],
    },
    Tongue {
        lang: Lang::Es,
        espeak: "es",
        names: &["spanish", "spanisch", "español", "espanol"],
        letters: "áéíóúñ¿¡",
        words: &[
            "el", "la", "los", "las", "un", "una", "unos", "unas", "de", "del", "al", "y", "que", "qué", "en", "es", "soy", "eres", "está", "están", "estoy", "estará",
            "ser", "estar", "han", "hemos", "sí", "si", "se", "su", "sus", "mi", "mis", "tu", "tus", "lo", "le", "les", "nos", "te", "yo", "tú", "él", "ella", "usted",
            "ustedes", "nosotros", "ellos", "con", "por", "para", "pero", "porque", "como", "cómo", "cuando", "cuándo", "donde", "dónde", "muy", "más", "menos",
            "también", "ya", "hoy", "mañana", "ayer", "ahora", "aquí", "allí", "este", "esta", "esto", "ese", "esa", "eso", "todo", "toda", "nada", "algo", "bien",
            "gracias", "hola", "buenos", "buenas", "días", "tardes", "noches", "señor", "señora", "quiere", "quiero", "puede", "puedo", "tiene", "tengo", "hace",
            "hacer", "va", "voy", "vamos", "sobre", "entre", "hasta", "desde", "durante", "siento", "próximo", "mucho", "muchas", "adiós",
        ],
    },
    Tongue {
        lang: Lang::It,
        espeak: "it",
        names: &["italian", "italienisch", "italiano"],
        letters: "àèéìòù",
        words: &[
            "il", "lo", "la", "gli", "le", "un", "uno", "una", "di", "del", "della", "dello", "dei", "degli", "delle", "al", "alla", "allo", "ai", "agli", "alle",
            "dal", "dalla", "nel", "nella", "nei", "sul", "sulla", "è", "ed", "che", "chi", "cosa", "non", "sì", "si", "se", "sono", "sei", "siamo", "siete", "ho",
            "hai", "abbiamo", "avete", "hanno", "sarà", "essere", "avere", "io", "tu", "lui", "lei", "noi", "voi", "loro", "mi", "ti", "ci", "vi", "mio", "mia", "tuo",
            "tua", "suo", "sua", "nostro", "vostro", "questo", "questa", "quello", "quella", "con", "senza", "per", "tra", "fra", "su", "da", "ma", "anche", "ancora",
            "già", "sempre", "mai", "molto", "poco", "più", "meno", "bene", "grazie", "ciao", "buongiorno", "buonasera", "buonanotte", "signore", "signora", "oggi",
            "domani", "ieri", "ora", "adesso", "qui", "qua", "quando", "perché", "vuole", "voglio", "posso", "può", "devo", "fa", "fare", "vado", "andiamo", "tutto",
            "tutti", "niente", "qualcosa", "dispiace", "prego", "prossimo", "mille", "arrivederci",
        ],
    },
    Tongue {
        lang: Lang::Pt,
        espeak: "pt-br",
        names: &["portuguese", "portugiesisch", "português", "portugues"],
        letters: "ãõáéíóúâêôçà",
        words: &[
            "os", "um", "uma", "uns", "umas", "de", "da", "dos", "das", "na", "nos", "nas", "ao", "à", "aos", "às", "pelo", "pela", "em", "é", "ou", "que", "quê",
            "não", "sim", "se", "são", "sou", "está", "estão", "estou", "estará", "ser", "estar", "tem", "têm", "tenho", "temos", "há", "eu", "tu", "ele", "ela",
            "você", "vocês", "nós", "eles", "elas", "te", "lhe", "meu", "minha", "seu", "sua", "nosso", "nossa", "este", "esta", "isto", "esse", "essa", "isso",
            "aquele", "com", "sem", "por", "para", "mas", "porque", "como", "quando", "onde", "muito", "mais", "menos", "também", "já", "hoje", "amanhã", "ontem",
            "agora", "aqui", "ali", "lá", "tudo", "nada", "algo", "bem", "obrigado", "obrigada", "olá", "oi", "bom", "boa", "dia", "tarde", "noite", "senhor",
            "senhora", "quer", "quero", "pode", "posso", "faz", "fazer", "vai", "vou", "vamos", "sobre", "entre", "até", "desde", "durante", "lamento", "desculpe",
            "próximo", "tchau",
        ],
    },
    Tongue {
        lang: Lang::Nl,
        espeak: "nl",
        names: &["dutch", "niederländisch", "niederlaendisch", "holländisch", "nederlands"],
        letters: "",
        words: &[
            "de", "het", "een", "en", "ik", "je", "jij", "hij", "zij", "ze", "wij", "jullie", "zijn", "ben", "bent", "waren", "heb", "hebt", "heeft", "hebben",
            "wordt", "worden", "kan", "kunt", "kunnen", "wil", "wilt", "willen", "moet", "moeten", "zal", "zult", "zullen", "mag", "niet", "geen", "wel", "ook", "nog",
            "al", "maar", "dus", "dat", "dit", "deze", "wat", "waar", "wanneer", "waarom", "hoe", "van", "voor", "naar", "op", "om", "aan", "uit", "bij", "onder",
            "tussen", "te", "er", "daar", "nu", "dan", "toen", "vandaag", "gisteren", "vanavond", "altijd", "nooit", "misschien", "heel", "erg", "veel", "meer",
            "goed", "goede", "goedemorgen", "goedenavond", "goedemiddag", "dank", "bedankt", "alstublieft", "alsjeblieft", "meneer", "mevrouw", "mijn", "jouw", "uw",
            "haar", "ons", "onze", "hun", "mij", "jou", "spijt", "volgende", "uur", "dag", "doei",
        ],
    },
];

/// Words that make a phrase English whatever else stands in it (none is a word of `TONGUES`).
const ENGLISH: &[&str] = &[
    "the", "and", "you", "your", "this", "that", "with", "for", "from", "are", "it", "its", "have", "will", "would", "can", "not", "now", "what", "which", "there",
    "please", "playing", "opening", "by", "my", "to", "at", "be", "been", "were", "does", "did", "done", "yes", "okay", "ok", "right", "away", "sure", "certainly",
    "course", "good", "morning", "evening", "night", "thank", "thanks", "sorry", "she", "they", "them", "their", "our", "us", "but", "if", "when", "then", "than",
    "all", "any", "one", "two", "three", "new", "just", "also", "very", "well", "how", "why", "who", "where", "about", "up", "out", "off", "down", "after", "before",
    "should", "could", "may", "might", "must", "shall", "get", "got", "like", "say", "says", "said", "see", "take", "going", "his", "him", "means", "hello",
    "called", "here", "afraid", "indeed", "absolutely", "nothing", "something",
    // (The languages' own names: "In Spanish: gracias" names Spanish in English.)
    "english", "german", "french", "spanish", "italian", "portuguese", "dutch",
];

/// His accents in English: what Sir calls each (its name first), and eSpeak's voices for it,
/// best first. The first is his own.
const ACCENTS: [(&[&str], &[&str]); 3] = [
    (&["british", "britisch", "english", "englisch", "normal"], &[VOICE, "en-gb", "en"]),
    (&["american", "amerikanisch"], &["en-us"]),
    (&["scottish", "schottisch", "scots"], &["en-gb-scotland"]),
];
/// The accent he speaks English in (a place in `ACCENTS`).
static ACCENT: AtomicU8 = AtomicU8::new(0);
/// The language Sir's last request named, and when: it holds for the reply to it (a minute),
/// not for what he says of his own accord afterwards.
static ASKED: std::sync::Mutex<Option<(Lang, std::time::Instant)>> = std::sync::Mutex::new(None);

fn asked() -> Lang {
    (*ASKED.lock().unwrap_or_else(|e| e.into_inner())).filter(|(_, at)| at.elapsed().as_secs() < 60).map_or(Lang::En, |(lang, _)| lang)
}

/// The accent a word names ("American", "schottischem"): its place in `ACCENTS`.
fn accent_named(word: &str) -> Option<usize> {
    let word = word.trim().to_lowercase();
    ACCENTS.iter().position(|(names, _)| names.iter().any(|name| word.starts_with(name)))
}

/// Sets the accent of his English by a word for it, and returns its name; `None` for a word
/// that names no accent of his.
pub fn set_accent(word: &str) -> Option<&'static str> {
    let at = accent_named(word)?;
    ACCENT.store(at as u8, Ordering::Relaxed);
    Some(ACCENTS[at].0[0])
}

/// What makes the same words sound different: his accent and the language Sir asked for (a
/// rendered clause is kept under it).
pub fn manner() -> String {
    format!("{}/{:?}", ACCENTS[ACCENT.load(Ordering::Relaxed) as usize].0[0], asked())
}

/// What direct English synthesis reads: the line, a German name in it spelt as an English voice says it. None: a
/// custom accent, another language or a German phrase, which are eSpeak's.
/// (One "Berlin" gave a whole headline to the other voice, in the middle of the news: Sir, 2026-12-29.)
pub(crate) fn plain_english(text: &str) -> Option<String> {
    (ACCENT.load(Ordering::Relaxed) == 0 && asked() == Lang::En && sentence_language(text) == Lang::En &&
        language_runs(text).iter().all(|(language, run)| *language == Lang::En || run.split_whitespace().count() < 4))
    .then(|| english_spelling(text))
}

/// The language a request asks an answer in ("say good morning in French", "was heißt danke auf
/// Italienisch"): its name after "in", "auf" and the like, or before "for" and "word".
fn language_named(request: &str) -> Lang {
    let words = words_of(request);
    let named = |word: &str| [(Lang::De, &["german", "deutsch", "deutsche"][..])].into_iter().chain(TONGUES.iter().map(|t| (t.lang, t.names))).find(|(_, names)| names.contains(&word)).map(|(lang, _)| lang);
    (0..words.len())
        .find_map(|i| {
            let before = i > 0 && ["in", "into", "to", "auf", "ins", "speak", "sprich"].contains(&words[i - 1].as_str());
            let after = words.get(i + 1).is_some_and(|next| ["for", "word", "translation"].contains(&next.as_str()));
            named(&words[i]).filter(|_| before || after)
        })
        .unwrap_or(Lang::En)
}

/// Notes the language Sir's request names, for the reply to it: single words and what stands
/// in quotation marks are then said in that language.
pub fn asked_for(request: &str) {
    // (Not under test: what one test's request names is not another test's.)
    if !cfg!(test) {
        *ASKED.lock().unwrap_or_else(|e| e.into_inner()) = Some((language_named(request), std::time::Instant::now()));
    }
}

/// The eSpeak voice a run is read with: its number (what `CURRENT` holds: his three accents,
/// German, then the rows of `TONGUES`) and its names, best first.
type Espeak = (u8, &'static [&'static str]);
const RP: Espeak = (0, ACCENTS[0].1);
const GERMAN: u8 = ACCENTS.len() as u8;

fn espeak_voice(lang: Lang) -> Espeak {
    match lang {
        Lang::En => {
            let accent = ACCENT.load(Ordering::Relaxed);
            (accent, ACCENTS[accent as usize].1)
        }
        Lang::De => (GERMAN, &[GERMAN_VOICE]),
        other => TONGUES.iter().position(|t| t.lang == other).map_or(RP, |at| (GERMAN + 1 + at as u8, std::slice::from_ref(&TONGUES[at].espeak))),
    }
}

/// eSpeak is one library with one voice loaded for the whole process, whoever calls it: the
/// lock around a reading, the voice it has loaded, and the voices it turned out not to have.
static ESPEAK: std::sync::Mutex<()> = std::sync::Mutex::new(());
static CURRENT: AtomicU8 = AtomicU8::new(0);
static MISSING: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

struct EspeakLib {
    _lib: libloading::Library,
    set_voice: FnSetVoiceByName,
    text_to_phonemes: FnTextToPhonemes,
}

impl EspeakLib {
    fn load(path: &Path, data_dir: Option<&Path>) -> Result<Self, String> {
        // SAFETY: loading a well-known C library; symbols are checked before use and the
        // library handle lives as long as the function pointers (stored together).
        unsafe {
            // Resolve the DLL's own dependencies from its install folder.
            #[cfg(windows)]
            let lib: libloading::Library = libloading::os::windows::Library::load_with_flags(
                path,
                libloading::os::windows::LOAD_WITH_ALTERED_SEARCH_PATH,
            )
            .map_err(|e| e.to_string())?
            .into();
            #[cfg(not(windows))]
            let lib = libloading::Library::new(path).map_err(|e| e.to_string())?;
            let init: FnInitialize = *lib.get::<FnInitialize>(b"espeak_Initialize\0").map_err(|e| e.to_string())?;
            let set_voice: FnSetVoiceByName =
                *lib.get::<FnSetVoiceByName>(b"espeak_SetVoiceByName\0").map_err(|e| e.to_string())?;
            let text_to_phonemes: FnTextToPhonemes =
                *lib.get::<FnTextToPhonemes>(b"espeak_TextToPhonemes\0").map_err(|e| e.to_string())?;

            let data = data_dir.and_then(|d| CString::new(d.to_string_lossy().as_bytes()).ok());
            let _reading = ESPEAK.lock().unwrap_or_else(|e| e.into_inner());
            let rate = init(
                AUDIO_OUTPUT_SYNCHRONOUS,
                0,
                data.as_ref().map_or(std::ptr::null(), |d| d.as_ptr()),
                ESPEAK_INITIALIZE_DONT_EXIT,
            );
            if rate <= 0 {
                return Err(format!("espeak_Initialize failed ({rate})"));
            }
            let voice_ok = [VOICE, "en-gb", "en"].iter().any(|v| {
                CString::new(*v).map(|c| set_voice(c.as_ptr()) == 0).unwrap_or(false)
            });
            if !voice_ok {
                return Err("no English voice found in espeak-ng-data".into());
            }
            CURRENT.store(RP.0, Ordering::Release);
            Ok(Self { _lib: lib, set_voice, text_to_phonemes })
        }
    }

    /// Loads `voice` (only when it changes: switching reloads a dictionary). False when it is
    /// not installed: eSpeak then keeps the voice it had, and the run is read as his own
    /// English.
    fn select(&self, (number, names): Espeak) -> bool {
        if MISSING.load(Ordering::Acquire) & 1 << number != 0 {
            return false;
        }
        if CURRENT.load(Ordering::Acquire) == number {
            return true;
        }
        // SAFETY: the function pointer belongs to the library held by `self`.
        let ok = names.iter().any(|v| CString::new(*v).map(|c| unsafe { (self.set_voice)(c.as_ptr()) } == 0).unwrap_or(false));
        if ok {
            CURRENT.store(number, Ordering::Release);
        } else {
            warn!("[TTS] eSpeak-NG has no voice \"{}\"; its words are read with English rules.", names[0]);
            MISSING.fetch_or(1 << number, Ordering::Release);
        }
        ok
    }

    fn phonemize(&self, text: &str) -> String {
        let Ok(c_text) = CString::new(text.replace('\0', " ")) else {
            return String::new();
        };
        let mut ptr: *const c_void = c_text.as_ptr() as *const c_void;
        let mut out = String::new();
        // SAFETY: `ptr` points into `c_text` (alive for the loop); espeak advances it and sets
        // it to NULL at the end. The returned buffer is copied immediately.
        unsafe {
            let mut guard = 0;
            while !ptr.is_null() && guard < 64 {
                guard += 1;
                let res = (self.text_to_phonemes)(&mut ptr, ESPEAK_CHARS_UTF8, ESPEAK_TIED_IPA);
                if res.is_null() {
                    break;
                }
                let chunk = CStr::from_ptr(res).to_string_lossy();
                let chunk = chunk.trim();
                if !chunk.is_empty() {
                    if !out.is_empty() {
                        out.push(' ');
                    }
                    out.push_str(chunk);
                }
            }
        }
        out
    }
}

enum Backend {
    Library(EspeakLib),
    Cli(PathBuf),
    Rules,
}

pub struct Phonemizer {
    backend: Backend,
}

impl Phonemizer {
    pub fn new(override_path: Option<&str>) -> Self {
        let mut libs: Vec<PathBuf> = Vec::new();
        let mut clis: Vec<PathBuf> = Vec::new();
        let lib_name = if cfg!(windows) { "libespeak-ng.dll" } else { "libespeak-ng.so.1" };
        let cli_name = if cfg!(windows) { "espeak-ng.exe" } else { "espeak-ng" };
        if let Some(p) = override_path.map(PathBuf::from) {
            if p.is_dir() {
                libs.push(p.join(lib_name));
                clis.push(p.join(cli_name));
            } else {
                libs.push(p);
            }
        }
        // The copy shipped with JAI, then system installs. Absolute, because the Windows
        // loader resolves the library's own dependencies relative to its full path.
        let bundled = std::path::absolute(Path::new("runtime").join("espeak-ng")).unwrap_or_default();
        if bundled.is_dir() {
            libs.push(bundled.join(lib_name));
            clis.push(bundled.join(cli_name));
        }
        if cfg!(windows) {
            for var in ["ProgramFiles", "ProgramFiles(x86)"] {
                if let Ok(base) = std::env::var(var) {
                    let dir = PathBuf::from(base).join("eSpeak NG");
                    libs.push(dir.join("libespeak-ng.dll"));
                    clis.push(dir.join("espeak-ng.exe"));
                }
            }
        } else {
            for lib in [
                "libespeak-ng.so.1",
                "libespeak-ng.so",
                "/usr/lib/x86_64-linux-gnu/libespeak-ng.so.1",
                "/usr/lib/aarch64-linux-gnu/libespeak-ng.so.1",
                "/usr/lib/libespeak-ng.so.1",
            ] {
                libs.push(PathBuf::from(lib));
            }
        }
        if let Some(cli) = crate::apps::which("espeak-ng") {
            clis.push(cli);
        }

        for lib in &libs {
            let is_bare_name = lib.components().count() == 1;
            if !is_bare_name && !lib.exists() {
                continue;
            }
            // On Windows espeak needs the directory containing `espeak-ng-data`.
            let data_dir = lib.parent().filter(|d| d.join("espeak-ng-data").is_dir());
            match EspeakLib::load(lib, data_dir) {
                Ok(l) => {
                    info!("[TTS] eSpeak-NG library loaded in-process: {}", lib.display());
                    return Self { backend: Backend::Library(l) };
                }
                Err(e) => tracing::debug!("[TTS] eSpeak-NG library {} unusable: {e}", lib.display()),
            }
        }
        if let Some(cli) = clis.into_iter().find(|c| c.exists()) {
            warn!("[TTS] Using the eSpeak-NG CLI ({}); adds ≈100 ms per clause.", cli.display());
            return Self { backend: Backend::Cli(cli) };
        }
        warn!(
            "[TTS] eSpeak-NG not found — using the basic built-in phonemizer (lower quality). Install eSpeak NG ({}).",
            if cfg!(windows) { "https://github.com/espeak-ng/espeak-ng/releases" } else { "sudo pacman -S espeak-ng" }
        );
        Self { backend: Backend::Rules }
    }

    pub fn backend_name(&self) -> &'static str {
        match self.backend {
            Backend::Library(_) => "espeak-ng (library)",
            Backend::Cli(_) => "espeak-ng (cli)",
            Backend::Rules => "built-in rules",
        }
    }

    /// IPA for a (normalised) sentence in English, German or both, with punctuation kept as
    /// prosody markers: every English and German run in its own language's pronunciation,
    /// all for the same Kokoro voice. A sentence of another language he knows (`TONGUES`) is
    /// said in that one.
    pub fn phonemize(&self, text: &str) -> String {
        self.phonemize_as(text, asked())
    }

    /// `phonemize` for the reply to a request that named the language `asked` (English: none).
    fn phonemize_as(&self, text: &str, asked: Lang) -> String {
        let phrases = split_phrases(text);
        // A whole German (French, …) sentence stays in its language across its commas.
        let whole = sentence_language(text);
        let mut out = String::new();
        for (phrase, punct) in phrases {
            let mut ipa = String::new();
            if !phrase.trim().is_empty() {
                // (His "Sir" is English in every language: read as German it is "Sier".)
                let sir = phrase.trim().eq_ignore_ascii_case("sir");
                let runs = if whole != Lang::En && !sir {
                    vec![(whole, phrase.clone())]
                } else if asked != Lang::En && !sir && !looks_english(&phrase) {
                    vec![(asked, phrase.clone())]
                } else {
                    quoted(&phrase, asked)
                };
                for (lang, run) in runs {
                    let part = self.phonemize_run(&run, lang);
                    if part.is_empty() {
                        continue;
                    }
                    if !ipa.is_empty() {
                        ipa.push(' ');
                    }
                    ipa.push_str(&part);
                }
            }
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(&ipa);
            out.push_str(&punct);
        }
        tidy(&out)
    }

    /// Each of a sentence's words said alone, in the sentence's language: what `prosody::find`
    /// looks for among the sentence's phonemes.
    pub fn words(&self, words: &[String], sentence: &str) -> Vec<String> {
        let lang = sentence_language(sentence);
        words.iter().map(|word| self.phonemize_run(word, lang)).collect()
    }

    /// One single-language run, mapped into Kokoro's symbols.
    fn phonemize_run(&self, text: &str, lang: Lang) -> String {
        self.read(text, espeak_voice(lang))
    }

    /// `text` read by one of eSpeak's voices, in Kokoro's symbols.
    fn read(&self, text: &str, voice: Espeak) -> String {
        match &self.backend {
            Backend::Library(lib) => {
                let _reading = ESPEAK.lock().unwrap_or_else(|e| e.into_inner());
                let voice = if lib.select(voice) {
                    voice
                } else {
                    lib.select(RP);
                    RP
                };
                postprocess(&lib.phonemize(text), voice.0)
            }
            Backend::Cli(cli) => match cli_phonemize(cli, text, voice.1[0]) {
                Some(raw) => postprocess(raw.trim_end_matches(['.', '!', '?']), voice.0),
                None => rules_en(text),
            },
            Backend::Rules => rules_en(text),
        }
    }
}

/// eSpeak's phonemes in Kokoro's symbols, by the voice that read them.
fn postprocess(ipa: &str, voice: u8) -> String {
    match voice {
        0 => postprocess_en(ipa),
        GERMAN => postprocess_de(ipa),
        accent if accent < GERMAN => postprocess_accent(ipa, accent == 2),
        _ => postprocess_tongue(ipa),
    }
}

// ---------------------------------------------------------------------------------------------
// Language runs
// ---------------------------------------------------------------------------------------------

/// Unambiguous German function words (none of them is an English word).
const GERMAN_STRONG: &[&str] = &[
    "und", "ich", "du", "nicht", "ist", "ein", "eine", "einen", "einem", "einer", "eines", "zu", "mit", "für", "fuer", "auf", "dem", "des", "sind", "bist",
    "habe", "haben", "hast", "wird", "werden", "wurde", "kannst", "können", "koennen", "muss", "musst", "müssen", "soll", "sollst", "bitte", "danke",
    "heute", "morgen", "gestern", "übermorgen", "jetzt", "noch", "schon", "auch", "aber", "oder", "wenn", "dass", "wie", "warum", "wer", "wo", "mein",
    "meine", "meinen", "meinem", "dein", "deine", "deinen", "uhr", "sehr", "nur", "doch", "nein", "hier", "dann", "sie", "wir", "ihr", "es",
    "viel", "keine", "kein", "mich", "dich", "mir", "sich", "uns", "euch", "sein", "seine", "ihre", "unser", "über", "ueber", "schön", "gerade",
    "immer", "nie", "etwas", "nichts", "alles", "vom", "zum", "zur", "beim", "aus", "bei", "nach", "vor", "seit", "ohne", "gegen",
    "durch", "wieder", "mehr", "weniger", "ganz", "gibt", "geht", "mache", "machen", "gehen", "kommen", "sagen", "der", "das", "diese",
    "dieser", "dieses", "nächste", "nächsten", "naechste", "welche", "welcher", "hallo", "tschüss", "guten", "abend", "nacht", "woche",
    "bereit", "liegt", "neben", "rechts", "eingeschaltet", "ausgeschaltet",
];
/// German words that are also English (they count only beside unambiguous German).
const GERMAN_WEAK: &[&str] = &[
    "die", "was", "will", "so", "also", "in", "am", "an", "man", "war", "bin", "den", "um", "da", "ja", "hand", "kind", "rat", "hat", "gut", "bald", "ins",
    "dir", "mach",
];
/// German content words JAI says inside English sentences (school, gym, calendar, people, devices).
const GERMAN_TERMS: &[&str] = &[
    "mathematik", "mathe", "geschichte", "klausur", "klausuren", "probeklausur", "klassenarbeit", "hausaufgaben", "hausaufgabe", "stundenplan",
    "vertretung", "vertretungsplan", "freistunde", "entfall", "ausfall", "unterricht", "leistungskurs", "grundkurs", "lk", "gk", "physik", "chemie",
    "biologie", "erdkunde", "geographie", "informatik", "kunst", "musik", "deutsch", "englisch", "französisch", "franzoesisch", "spanisch", "latein",
    "ethik", "politik", "wirtschaft", "philosophie", "pädagogik", "sozialkunde", "beine", "arme", "brust", "rücken", "schultern", "bauch",
    "herr", "frau", "straße", "strasse", "termin", "termine", "zahnarzt", "arzt", "schule", "lehrer", "lehrerin", "klasse", "raum", "kalender",
    "geburtstag", "abitur", "abi", "stunde", "stunden", "minuten", "mittagspause", "sporthalle", "turnhalle",
    "systeme", "maus", "tastatur", "schreibtisch", "kamera", "schalter", "wohnzimmer",
];

fn word_key(word: &str) -> String {
    word.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase()
}

fn has_umlaut(word: &str) -> bool {
    word.chars().any(|c| matches!(c, 'ä' | 'ö' | 'ü' | 'Ä' | 'Ö' | 'Ü' | 'ß'))
}

/// A word that is German inside an English sentence: umlauts, JAI's German vocabulary
/// (compounds included: "Deutschprobeklausur"), unambiguous function words, German noun
/// morphology ("Vertretung", "Gesundheit") and German names ("Schmidt", "Schneider").
fn is_german_word(word: &str) -> bool {
    let key = word_key(word);
    if key.chars().count() < 2 || key.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    if has_umlaut(&key) {
        return true;
    }
    let bare = word.trim_matches(|c: char| !c.is_alphanumeric());
    // "MIT", "DER": an acronym, not a German word (the school's "LK" / "GK" are listed terms).
    if bare.chars().count() >= 2 && bare.chars().all(|c| !c.is_alphabetic() || c.is_uppercase()) {
        return matches!(key.as_str(), "lk" | "gk");
    }
    if GERMAN_TERMS.contains(&key.as_str()) || GERMAN_STRONG.contains(&key.as_str()) || crate::pronunciation_lexicon::is_german_term(&key) {
        return true;
    }
    let capital = bare.chars().next().is_some_and(char::is_uppercase);
    let compound = ["klausur", "arbeit", "unterricht", "stunde", "plan", "kurs", "termin", "schule", "lehrer", "straße", "strasse", "platz"].iter().any(|tail| key.len() > tail.len() + 3 && key.ends_with(tail));
    let morphology = capital && key.chars().count() >= 7 && ["ung", "heit", "keit", "schaft"].iter().any(|s| key.ends_with(s));
    let name = capital && (key.starts_with("sch") && key.chars().nth(3).is_some_and(|c| "lmnrw".contains(c)) || key.ends_with("mann") && key.len() > 5);
    // German towns by their endings ("Musterheim", "Offenbach", "Tübingen", "Neudorf").
    let town = capital && key.chars().count() >= 7 && ["heim", "bach", "ingen", "hausen", "dorf", "burg", "stadt", "furt"].iter().any(|s| key.ends_with(s));
    (compound && capital) || morphology || name || town
}

/// A whole German sentence (or reply): at least two unambiguous German words, or one with
/// enough ambiguous ones around it that they make up most of the sentence.
pub fn sentence_is_german(text: &str) -> bool {
    let words: Vec<String> = text.split_whitespace().map(word_key).filter(|w| !w.is_empty()).collect();
    if words.is_empty() {
        return false;
    }
    // (An umlaut counts for the share, not as a German word: "Herr Müller and Jürgen Schröder live in
    // München" is an English sentence with German names.)
    let strong = words.iter().filter(|w| GERMAN_STRONG.contains(&w.as_str())).count();
    let weak = words.iter().filter(|w| GERMAN_WEAK.contains(&w.as_str()) || has_umlaut(w) && !GERMAN_STRONG.contains(&w.as_str())).count();
    let terms = words.iter().filter(|w| GERMAN_TERMS.contains(&w.as_str())).count();
    let share = (strong + weak + terms) as f32 / words.len() as f32;
    (strong >= 2 && share >= 0.3) || (strong >= 1 && share >= 0.5 && words.len() >= 3)
}

/// A sentence's words in small letters; what an apostrophe or a hyphen joins counts singly
/// ("n'est", "voulez-vous").
fn words_of(text: &str) -> Vec<String> {
    text.split(|c: char| c.is_whitespace() || matches!(c, '\'' | '’' | '-')).map(word_key).filter(|w| !w.is_empty()).collect()
}

/// A phrase with an English word in it (his "I" too, which no other language writes large).
pub(crate) fn looks_english(text: &str) -> bool {
    text.split(|c: char| c.is_whitespace() || matches!(c, '\'' | '’' | '-')).any(|w| w.trim_matches(|c: char| !c.is_alphanumeric()) == "I" || ENGLISH.contains(&word_key(w).as_str()))
}

/// The language of a whole sentence: German, or another he knows when it holds no English
/// word and two of that language's commonest words, which with its accented words make up a
/// third of the sentence (or it is such words alone, a greeting: "Bonsoir, Sir."); else English.
pub fn sentence_language(text: &str) -> Lang {
    if sentence_is_german(text) {
        return Lang::De;
    }
    if looks_english(text) {
        return Lang::En;
    }
    let words = words_of(text);
    let said = words.iter().filter(|w| *w != "sir").count();
    TONGUES
        .iter()
        .filter_map(|t| {
            let common: Vec<&String> = words.iter().filter(|w| t.words.contains(&w.as_str())).collect();
            let accented = words.iter().filter(|w| !t.words.contains(&w.as_str()) && w.chars().any(|c| t.letters.contains(c))).count();
            // (A short word alone is too often a name or an abbreviation: "Ben", "OS".)
            let alone = common.len() == said && common.iter().any(|w| w.chars().count() >= 4);
            (common.len() >= 2 && (common.len() + accented) * 10 >= words.len() * 3 || alone).then_some((common.len() * 2 + accented, t.lang))
        })
        .max_by_key(|(weight, _)| *weight)
        .map_or(Lang::En, |(_, lang)| lang)
}

/// The phrase's runs; with a language asked for, what stands in quotation marks is said in it.
/// shortcut: single quotation marks are apostrophes too and are not read; upgrade if the model
/// is seen to quote with them.
fn quoted(phrase: &str, asked: Lang) -> Vec<(Lang, String)> {
    const MARKS: [char; 6] = ['"', '“', '”', '„', '«', '»'];
    if asked == Lang::En || !phrase.contains(MARKS) {
        return language_runs(phrase);
    }
    phrase.split(MARKS).enumerate().filter(|(_, part)| !part.trim().is_empty()).flat_map(|(i, part)| if i % 2 == 1 { vec![(asked, part.trim().to_string())] } else { language_runs(part) }).collect()
}

/// The phrase as runs of consecutive English and German words.
pub fn language_runs(phrase: &str) -> Vec<(Lang, String)> {
    let words: Vec<&str> = phrase.split_whitespace().collect();
    let mut tags: Vec<Lang> = words.iter().map(|w| if is_german_word(w) { Lang::De } else { Lang::En }).collect();
    // "LK Mathematik", "Herr Müller", "um 16 Uhr": a number or an acronym between German words
    // belongs to them.
    for i in 0..words.len() {
        let numeric = words[i].chars().all(|c| c.is_ascii_digit() || matches!(c, ':' | '.' | ','));
        let between = i > 0 && tags[i - 1] == Lang::De && tags.get(i + 1) == Some(&Lang::De);
        let before_german = tags.get(i + 1) == Some(&Lang::De) && words[i].chars().all(|c| c.is_ascii_uppercase()) && words[i].len() <= 3;
        if tags[i] == Lang::En && ((numeric && between) || before_german) {
            tags[i] = Lang::De;
        }
    }
    let mut runs: Vec<(Lang, String)> = Vec::new();
    for (word, lang) in words.iter().zip(tags) {
        match runs.last_mut() {
            Some((last, text)) if *last == lang => {
                text.push(' ');
                text.push_str(word);
            }
            _ => runs.push((lang, word.to_string())),
        }
    }
    runs
}

/// German words for the English-only fallbacks: spelled the way an English voice says them
/// ("Müller" → "Mueller", "Schmidt" → "Shmidt").
fn english_spelling(text: &str) -> String {
    text.split_whitespace()
        .map(|word| {
            let lower = word.to_lowercase();
            let sch = lower.ends_with("sch") || lower.starts_with("sch") && lower.chars().nth(3).is_some_and(|c| "lmnrwt".contains(c));
            if !has_umlaut(word) && !sch {
                return word.to_string();
            }
            let mut out = String::with_capacity(word.len() + 4);
            for c in word.chars() {
                match c {
                    'ä' => out.push_str("eh"),
                    'Ä' => out.push_str("Eh"),
                    'ö' => out.push_str("er"),
                    'Ö' => out.push_str("Er"),
                    'ü' => out.push_str("ue"),
                    'Ü' => out.push_str("Ue"),
                    'ß' => out.push_str("ss"),
                    other => out.push(other),
                }
            }
            out.replace("Sch", "Sh").replace("sch", "sh")
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Splits on prosodic punctuation (keeping it), but not inside numbers ("3.5", "12:30", "1,000").
fn split_phrases(text: &str) -> Vec<(String, String)> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut cur = String::new();
    for (i, &c) in chars.iter().enumerate() {
        let is_punct = matches!(c, ',' | '.' | '!' | '?' | ';' | ':' | '—' | '…');
        let in_number = matches!(c, '.' | ',' | ':')
            && i > 0
            && chars[i - 1].is_ascii_digit()
            && chars.get(i + 1).is_some_and(|n| n.is_ascii_digit());
        if is_punct && !in_number {
            out.push((cur.trim().to_string(), c.to_string()));
            cur.clear();
        } else {
            cur.push(c);
        }
    }
    if !cur.trim().is_empty() {
        out.push((cur.trim().to_string(), String::new()));
    }
    out
}

fn cli_phonemize(cli: &Path, text: &str, voice: &str) -> Option<String> {
    let mut args: Vec<String> = Vec::new();
    // A bundled CLI must read its own data, not that of a (possibly removed) system install.
    if let Some(dir) = cli.parent().filter(|d| d.join("espeak-ng-data").is_dir()) {
        args.push(format!("--path={}", dir.display()));
    }
    args.extend(["-q".into(), "--ipa".into(), "--tie=^".into(), "-v".into(), voice.into(), text.into()]);
    let out = crate::shell::run_helper_blocking(cli, &args, std::time::Duration::from_secs(10)).ok()?;
    if !out.success() {
        return None;
    }
    let lines: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    if lines.is_empty() {
        return None;
    }
    let end = text.trim().chars().last().filter(|c| matches!(c, '.' | '!' | '?')).unwrap_or('.');
    Some(format!("{}{end}", lines.join(", ")))
}

static LANG_SWITCH: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\([a-z]{2,3}(-[a-z0-9]+)*\)").expect("regex"));
static Z_JOIN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#" z([;:,.!?—…" ]|$)"#).expect("regex"));
static SPACES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").expect("regex"));
static SPACE_BEFORE_PUNCT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+([,.!?;:—…])").expect("regex"));

static SYLLABIC: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(\S)\x{329}").expect("regex"));

/// eSpeak's multi-letter phonemes and the single letters Kokoro v1.0 learned for them (misaki).
/// The affricate ts (the eighth) is not English, where "its" stays two sounds; the last two are
/// for his other accents and languages alone (the American "go", the Italian "zero").
const MERGED: [(char, char, char); 10] =
    [('e', 'ɪ', 'A'), ('a', 'ɪ', 'I'), ('a', 'ʊ', 'W'), ('ɔ', 'ɪ', 'Y'), ('ə', 'ʊ', 'Q'), ('t', 'ʃ', 'ʧ'), ('d', 'ʒ', 'ʤ'), ('t', 's', 'ʦ'), ('o', 'ʊ', 'O'), ('d', 'z', 'ʣ')];

/// Multi-letter phonemes joined by `tie` as their single letters.
fn merge(ipa: &str, tie: &str, letters: &[(char, char, char)]) -> String {
    letters.iter().fold(ipa.to_string(), |s, (a, b, one)| s.replace(&format!("{a}{tie}{b}"), &one.to_string()))
}

/// Kokoro v0.19's two-letter spellings back from v1.0's single letters.
pub fn unmerge(ipa: &str) -> String {
    let mut out = String::with_capacity(ipa.len() + 8);
    for c in ipa.chars() {
        match MERGED.iter().find(|m| m.2 == c) {
            Some((a, b, _)) => out.extend([*a, *b]),
            None => out.push(match c { 'ᵊ' => 'ə', 'T' => 'ɾ', _ => c }),
        }
    }
    out
}

/// The built-in rules spell diphthongs untied.
fn rules_en(text: &str) -> String {
    postprocess_en(&merge(&rules_phonemize(&english_spelling(text)), "", &MERGED[..7]))
}

/// English runs into misaki's British notation, the one Kokoro v1.0 was trained on (its eSpeak
/// fallback): tied diphthongs and affricates as single letters, RP's "air" as ɛː, syllabic
/// consonants with ᵊ, glottal stops and flaps as t and T.
fn postprocess_en(ipa: &str) -> String {
    let s = LANG_SWITCH.replace_all(ipa, "");
    let s = s.replace("e^ə", "ɛː").replace("ʔˌn\u{329}", "ʔn").replace("ʔn\u{329}", "ʔn").replace("ə^l", "ᵊl");
    let s = merge(&s, "^", &MERGED[..7]).replace("ʲo", "jo").replace("ʲə", "jə").replace('ɚ', "əɹ").replace("iə", "ɪə");
    let s: String = SYLLABIC
        .replace_all(&s, "ᵊ$1")
        .chars()
        .filter_map(|c| match c {
            '^' | 'ʲ' | '\u{303}' | '\u{329}' => None,
            'e' => Some('A'),
            'r' => Some('ɹ'),
            'x' | 'ç' => Some('k'),
            'ɐ' => Some('ə'),
            'ɬ' => Some('l'),
            'g' => Some('ɡ'),
            'o' => Some('ɔ'),
            'ɾ' => Some('T'),
            'ʔ' => Some('t'),
            _ => Some(c),
        })
        .collect();
    let s = Z_JOIN.replace_all(&s, "z$1");
    tidy(&s)
}

/// English in another accent of his: eSpeak's voice for the accent, in the letters the model
/// knows from its American speakers (the r kept after a vowel, "go" as O, a flapped t as T).
/// A Scot's r is the tongue-tip one.
fn postprocess_accent(ipa: &str, scottish: bool) -> String {
    let s = LANG_SWITCH.replace_all(ipa, "").replace("a:", "aː").replace("ə^l", "ᵊl");
    let s = merge(&merge(&s, "^", &MERGED[..7]), "^", &MERGED[8..9]);
    let s = if scottish { s.replace("ɜɹ", "əɹ").replace('ɜ', "əɹ").replace('ʉ', "u") } else { s.replace('ɚ', "əɹ").replace("ɜː", "ɜɹ").replace('ː', "").replace("ɹɹ", "ɹ") };
    let s: String = SYLLABIC
        .replace_all(&s, "ᵊ$1")
        .chars()
        .filter_map(|c| match c {
            '^' | 'ʲ' | '\u{303}' | '\u{329}' => None,
            'r' => Some(if scottish { 'ɾ' } else { 'ɹ' }),
            'ɐ' => Some('ə'),
            'ɬ' | 'ɫ' => Some('l'),
            'g' => Some('ɡ'),
            'ɾ' => Some('T'),
            'ʔ' => Some('t'),
            _ => Some(c),
        })
        .collect();
    tidy(&Z_JOIN.replace_all(&s, "z$1"))
}

/// Another language's phonemes (`TONGUES`): tied sounds as the model's single letters, the
/// rest as eSpeak writes them, which is how the model learned those languages.
fn postprocess_tongue(ipa: &str) -> String {
    tidy(&merge(&LANG_SWITCH.replace_all(ipa, ""), "^", &MERGED).replace(['^', '-'], ""))
}

/// German runs into Kokoro's shared symbol table, in the sounds the model says well in his
/// voice. Measured on 2026-12-11 with Whisper reading twelve sentences back: with the uvular ʁ
/// and the vowel ɐ, which the model hardly met in training, one word in nine came back wrong;
/// with these, one in a hundred. The r before a vowel is the tongue-tip r of stage German and
/// after one the glide ə ("für", "Herr"); the ending "-er" is the open ʌ and a word's last "-e"
/// a plain e, which his British ə is not (it made "bitte" a "bitter"). "ach"/"ich" (x, ç) are
/// kept, ʏ (absent from the table) is its nearest vowel y, and non-syllabic marks are dropped.
fn postprocess_de(ipa: &str) -> String {
    let s = merge(&LANG_SWITCH.replace_all(ipa, ""), "^", &MERGED[..8]);
    let chars: Vec<char> = s.chars().filter(|c| !matches!(c, '^' | '\u{32F}' | '\u{361}' | '\u{35C}')).collect();
    let vowel = |c: Option<&char>| c.is_some_and(|c| "aeiouyɑɐɛɜɪɔøœʊəɒæAIWYQ".contains(*c));
    let s: String = chars
        .iter()
        .enumerate()
        .map(|(i, &c)| match c {
            // eSpeak's German r: after a vowel and not before one ("Herr", "Berlin") it is a
            // glide, anywhere else the tap.
            'r' | 'ɾ' if (i > 0 && (vowel(chars.get(i - 1)) || chars[i - 1] == 'ː')) && !vowel(chars.get(i + 1)) && chars.get(i + 1).is_none_or(|n| !matches!(n, 'ˈ' | 'ˌ')) => 'ə',
            'r' | 'ɾ' => 'ɾ',
            'ɜ' => 'ʌ',
            // (eSpeak writes that glide itself in "Hamburg".)
            'ɐ' => 'ə',
            'ə' if chars.get(i + 1).is_none_or(|n| n.is_whitespace() || n.is_ascii_punctuation()) => 'e',
            'ʏ' => 'y',
            'ʲ' => 'j',
            'ɬ' => 'l',
            'g' => 'ɡ',
            _ => c,
        })
        .collect();
    tidy(&s)
}

/// Single spaces, none before punctuation.
fn tidy(ipa: &str) -> String {
    let s = SPACE_BEFORE_PUNCT.replace_all(ipa, "$1");
    SPACES.replace_all(s.trim(), " ").into_owned()
}

// ---------------------------------------------------------------------------------------------
// Built-in fallback (only used without eSpeak-NG): small RP lexicon + spelling rules.
// ---------------------------------------------------------------------------------------------

static LEXICON: LazyLock<HashMap<&'static str, &'static str>> = LazyLock::new(|| {
    HashMap::from([
        ("jai", "dʒˈɑːvɪs"), ("sir", "sˈɜː"), ("yes", "jˈɛs"), ("no", "nˈəʊ"), ("hello", "həlˈəʊ"),
        ("good", "ɡˈʊd"), ("morning", "mˈɔːnɪŋ"), ("afternoon", "ˌɑːftənˈuːn"), ("evening", "ˈiːvnɪŋ"),
        ("day", "dˈeɪ"), ("night", "nˈaɪt"), ("now", "nˈaʊ"), ("right", "ɹˈaɪt"), ("away", "əwˈeɪ"),
        ("certainly", "sˈɜːtənli"), ("course", "kˈɔːs"), ("indeed", "ɪndˈiːd"), ("very", "vˈɛɹi"),
        ("well", "wˈɛl"), ("thank", "θˈæŋk"), ("you", "jˈuː"), ("your", "jˈɔː"), ("i", "ˈaɪ"),
        ("am", "æm"), ("are", "ɑː"), ("is", "ɪz"), ("was", "wɒz"), ("be", "bˈiː"), ("have", "hˈæv"),
        ("has", "hˈæz"), ("do", "dˈuː"), ("done", "dˈʌn"), ("will", "wˈɪl"), ("shall", "ʃˈæl"),
        ("would", "wˈʊd"), ("should", "ʃˈʊd"), ("can", "kˈæn"), ("could", "kˈʊd"), ("the", "ðə"),
        ("a", "ə"), ("an", "æn"), ("to", "tə"), ("of", "ɒv"), ("in", "ɪn"), ("on", "ɒn"), ("at", "æt"),
        ("for", "fɔː"), ("with", "wɪð"), ("from", "fɹɒm"), ("it", "ˈɪt"), ("its", "ɪts"), ("and", "ænd"),
        ("or", "ɔː"), ("but", "bʌt"), ("not", "nˈɒt"), ("this", "ðˈɪs"), ("that", "ðˈæt"), ("there", "ðˈɛə"),
        ("here", "hˈɪə"), ("what", "wˈɒt"), ("how", "hˈaʊ"), ("my", "mˈaɪ"), ("me", "mˈiː"), ("we", "wˈiː"),
        ("all", "ˈɔːl"), ("one", "wˈʌn"), ("two", "tˈuː"), ("three", "θɹˈiː"), ("four", "fˈɔː"), ("five", "fˈaɪv"),
        ("six", "sˈɪks"), ("seven", "sˈɛvən"), ("eight", "ˈeɪt"), ("nine", "nˈaɪn"), ("ten", "tˈɛn"),
        ("zero", "zˈɪəɹəʊ"), ("percent", "pəsˈɛnt"), ("degrees", "dɪɡɹˈiːz"), ("open", "ˈəʊpən"),
        ("opening", "ˈəʊpənɪŋ"), ("close", "klˈəʊz"), ("closing", "klˈəʊzɪŋ"), ("system", "sˈɪstəm"),
        ("systems", "sˈɪstəmz"), ("online", "ˌɒnlˈaɪn"), ("ready", "ɹˈɛdi"), ("service", "sˈɜːvɪs"),
        ("volume", "vˈɒljuːm"), ("spotify", "spˈɒtɪfaɪ"), ("discord", "dˈɪskɔːd"), ("browser", "bɹˈaʊzə"),
        ("please", "plˈiːz"), ("memory", "mˈɛməɹi"), ("time", "tˈaɪm"), ("today", "tədˈeɪ"),
    ])
});

fn rules_phonemize(text: &str) -> String {
    let mut out = String::new();
    for (phrase, punct) in split_phrases(text) {
        let words: Vec<String> = phrase
            .split_whitespace()
            .map(|w| w.chars().filter(|c| c.is_alphanumeric() || *c == '\'').collect::<String>().to_lowercase())
            .filter(|w| !w.is_empty())
            .map(|w| {
                LEXICON
                    .get(w.as_str())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| spell_word(&w))
            })
            .collect();
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&words.join(" "));
        out.push_str(&punct);
    }
    out
}

fn spell_word(word: &str) -> String {
    if let Ok(n) = word.parse::<u64>() {
        return n
            .to_string()
            .chars()
            .filter_map(|d| {
                let name = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine"]
                    [d.to_digit(10)? as usize];
                LEXICON.get(name).map(|s| s.to_string())
            })
            .collect::<Vec<_>>()
            .join(" ");
    }
    let chars: Vec<char> = word.chars().collect();
    let n = chars.len();
    let mut ipa = String::new();
    if n >= 3 {
        ipa.push('ˈ');
    }
    let mut i = 0;
    while i < n {
        let rest: String = chars[i..].iter().collect();
        let digraphs: [(&str, &str); 22] = [
            ("tion", "ʃən"), ("sion", "ʒən"), ("igh", "aɪ"), ("tch", "tʃ"), ("dge", "dʒ"), ("ch", "tʃ"),
            ("sh", "ʃ"), ("th", "θ"), ("ph", "f"), ("qu", "kw"), ("ng", "ŋ"), ("ck", "k"), ("wh", "w"),
            ("ee", "iː"), ("ea", "iː"), ("oo", "uː"), ("ou", "aʊ"), ("ow", "aʊ"), ("ai", "eɪ"), ("ay", "eɪ"),
            ("oa", "əʊ"), ("ar", "ɑː"),
        ];
        if let Some((pat, rep)) = digraphs.iter().find(|(p, _)| rest.starts_with(p)) {
            ipa.push_str(rep);
            i += pat.chars().count();
            continue;
        }
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        let magic_e = i + 2 == n - 1 && chars[n - 1] == 'e' && next.is_some_and(|x| !"aeiou".contains(x));
        match c {
            'a' => ipa.push_str(if magic_e { "eɪ" } else { "æ" }),
            'e' if i + 1 == n && n > 3 => {}
            'e' => ipa.push('ɛ'),
            'i' => ipa.push_str(if magic_e { "aɪ" } else { "ɪ" }),
            'o' => ipa.push_str(if magic_e { "əʊ" } else { "ɒ" }),
            'u' => ipa.push_str(if magic_e { "juː" } else { "ʌ" }),
            'y' => ipa.push(if i == 0 { 'j' } else { 'i' }),
            'c' => ipa.push(if matches!(next, Some('e' | 'i' | 'y')) { 's' } else { 'k' }),
            'g' => ipa.push('ɡ'),
            'j' => ipa.push_str("dʒ"),
            'q' => ipa.push('k'),
            'x' => ipa.push_str("ks"),
            'r' => {
                if i == 0 || matches!(next, Some('a' | 'e' | 'i' | 'o' | 'u' | 'y')) {
                    ipa.push('ɹ');
                }
            }
            c if c.is_ascii_alphabetic() => ipa.push(c),
            _ => {}
        }
        i += 1;
    }
    ipa
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_phrases_but_not_numbers() {
        let p = split_phrases("Right away, Sir. It is 3.5 degrees at 12:30!");
        assert_eq!(p[0], ("Right away".to_string(), ",".to_string()));
        assert_eq!(p[1], ("Sir".to_string(), ".".to_string()));
        assert_eq!(p[2], ("It is 3.5 degrees at 12:30".to_string(), "!".to_string()));
    }

    #[test]
    fn postprocess_matches_kokoro_conventions() {
        // misaki's notation for v1.0: tied diphthongs and affricates as one letter each.
        assert_eq!(postprocess_en("ɹˈa^ɪt ɐwˈe^ɪ , sˈɜː ."), "ɹˈIt əwˈA, sˈɜː.");
        assert_eq!(postprocess_en("ˈɔːl sˈɪstəmz ɑːɹ ˌɒnlˈa^ɪn ."), "ˈɔːl sˈɪstəmz ɑːɹ ˌɒnlˈIn.");
        assert_eq!(postprocess_en("ɪt z ɡʊd"), "ɪtz ɡʊd");
        assert_eq!(postprocess_en("(en)həlˈə^ʊ"), "həlˈQ");
        assert_eq!(postprocess_en("d^ʒˈɑːvɪs t^ʃˈe^ə"), "ʤˈɑːvɪs ʧˈɛː");
        assert_eq!(postprocess_en("bˈʌʔn\u{329} bˈɒtə^l kˈɔːtʃɪp"), "bˈʌtn bˈɒtᵊl kˈɔːtʃɪp", "untied t+ʃ stays two sounds");
        assert_eq!(rules_en("Right away"), "ɹˈIt əwˈA");
        // v0.19 hears its old spellings.
        assert_eq!(unmerge("ɹˈIt əwˈA, ʤˈɑːvɪs bˈɒtᵊl"), "ɹˈaɪt əwˈeɪ, dʒˈɑːvɪs bˈɒtəl");
        // German in the sounds the model says well: the tapped r, "ach" and "ich", and ʏ as y.
        assert_eq!(postprocess_de("rˈʏkən bˈax ɪç t^sˈa^ɪt"), "ɾˈykən bˈax ɪç ʦˈIt");
        // The r after a vowel is a glide ("Herr", "Nürnberg"), "-er" is open, and only a word's
        // last "-e" is the plain e ("Straße", "Ehre": never the "ge-" of "gesehen").
        assert_eq!(postprocess_de("(de)ʃtɾˈɑːsə"), "ʃtɾˈɑːse");
        assert_eq!(postprocess_de("hˈɛɾ mˈylɜ nˈyɾnbɛɾk ˈeːɾə"), "hˈɛə mˈylʌ nˈyənbɛək ˈeːɾe");
        assert_eq!(postprocess_de("bˈɪtə bˈɪtɜ, ɡəzˈeːən hˈambʊ^ɐk"), "bˈɪte bˈɪtʌ, ɡəzˈeːən hˈambʊək");
    }

    #[test]
    fn german_words_and_sentences_are_found() {
        let runs = language_runs("Your WebUntis shows LK Mathematik and Geschichte");
        assert_eq!(runs, vec![(Lang::En, "Your WebUntis shows".into()), (Lang::De, "LK Mathematik".into()), (Lang::En, "and".into()), (Lang::De, "Geschichte".into())]);
        let runs = language_runs("Today is Arme with Herr Müller at 16 Uhr");
        assert!(runs.contains(&(Lang::De, "Arme".into())) && runs.contains(&(Lang::De, "Herr Müller".into())), "{runs:?}");
        assert_eq!(language_runs("Your Deutschprobeklausur is on Friday")[1], (Lang::De, "Deutschprobeklausur".into()));
        // English words that look German stay English.
        for english in ["The kitchen timer is set", "Pause the music in the gym", "He has a hat and a bald spot", "MIT and DER are acronyms", "Your school schedule in Germany is musical"] {
            assert!(language_runs(english).iter().all(|(l, _)| *l == Lang::En), "{english}: {:?}", language_runs(english));
        }
        assert!(sentence_is_german("Ich habe nicht viel Zeit für dich."));
        assert!(sentence_is_german("Morgen um 16 Uhr hast du Mathe."));
        assert!(!sentence_is_german("You have Mathematik and Geschichte tomorrow."));
        assert!(!sentence_is_german("I will die on that hill, man."));
    }

    #[test]
    fn german_device_replies_stay_in_one_language() {
        for text in ["Alle Systeme sind bereit.", "Die Maus liegt rechts neben der Tastatur.", "Die Kamera ist eingeschaltet.", "Das Licht ist aus."] {
            assert_eq!(sentence_language(text), Lang::De, "{text}");
        }
        for text in ["Your mouse is next to the keyboard.", "The camera is on.", "I found two links.", "The batteries will die soon."] {
            assert_eq!(sentence_language(text), Lang::En, "{text}");
            assert_eq!(language_runs(text), vec![(Lang::En, text.to_owned())]);
        }
    }

    #[test]
    fn english_only_fallbacks_respell_german() {
        assert_eq!(english_spelling("Frau Schmidt aus Köln"), "Frau Shmidt aus Kerln");
        assert_eq!(english_spelling("school schedule"), "school schedule");
    }

    #[test]
    fn fallback_rules_produce_ipa() {
        let ipa = rules_phonemize("Opening Spotify now, Sir.");
        assert!(ipa.contains("spˈɒtɪfaɪ") && ipa.ends_with('.'), "{ipa}");
    }

    /// One library for every test, one test at a time: libespeak-ng is not thread-safe.
    fn shared() -> std::sync::MutexGuard<'static, Phonemizer> {
        static P: LazyLock<std::sync::Mutex<Phonemizer>> = LazyLock::new(|| std::sync::Mutex::new(Phonemizer::new(None)));
        P.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The real pipeline, as `tts` runs a clause: the lexicon (and units), then the phonemizer.
    fn said(text: &str) -> (String, String) {
        let spoken = crate::tts::normalize_for_speech(text);
        let ipa = shared().phonemize(&spoken);
        (spoken, ipa)
    }

    #[test]
    fn probe_bank_prints() {
        for s in PROBES {
            let (spoken, ipa) = said(s);
            println!("{s}\n   => {spoken}\n   => {ipa}");
        }
    }

    /// What is said (after the lexicon) and the sounds that must be in it, as Kokoro's symbols write them
    /// (A = eɪ, I = aɪ, W = aʊ, Q = əʊ, ʤ = dʒ).
    const CHECKED: &[(&str, &str, &[&str])] = &[
        ("It is 42 degrees.", "It is 42 degrees.", &["fˈɔːtɪ tˈuː"]),
        ("That is 3.5 meters.", "That is 3.5 meters.", &["θɹˈiː pYnt fˈIv"]),
        ("It is -5 degrees.", "It is -5 degrees.", &["mˈInəs fˈIv"]),
        ("The 21st of May.", "The 21st of May.", &["twˈɛntɪ fˈɜːst"]),
        ("In 1999 and 2026.", "In nineteen ninety-nine and twenty twenty-six.", &["nˈIntiːn nˈIntɪnˈIn", "twˈɛntɪ twˈɛntɪsˈɪks"]),
        ("From 1990 to 2000 and in 2005.", "From nineteen ninety to two thousand and in two thousand and five.", &[]),
        ("At 15:30 sharp.", "At half past three P M sharp.", &["pˈiː ˈɛm"]),
        ("At 7:05 sharp.", "At seven oh five eh M sharp.", &["ˈQ fˈIv ˈA ˈɛm"]),
        ("At 3 p.m. sharp.", "At three P M sharp.", &["θɹˈiː pˈiː ˈɛm ʃˈɑːp"]),
        ("Meet at 3:30 pm or 12 am.", "Meet at half past three P M or midnight.", &[]),
        ("On 21.11.2026 we meet.", "On the 21st of November twenty twenty-six we meet.", &["nQvˈɛmbə twˈɛntɪ twˈɛntɪsˈɪks"]),
        ("On Nov 21 we meet.", "On November 21st we meet.", &["nQvˈɛmbə twˈɛntɪ fˈɜːst"]),
        ("On Nov 21st at 7 a.m. sharp.", "On November 21st at seven eh M sharp.", &[]),
        ("Wait 3-5 minutes.", "Wait 3 to 5 minutes.", &[]),
        ("It is 5 km away.", "It is 5 kilometres away.", &["kˈɪləmˌiːtəz"]),
        ("It is 20°C outside.", "It is 20 degrees Celsius outside.", &["sˈɛlsɪəs"]),
        ("He drove 120 km/h.", "He drove 120 kilometres per hour.", &[]),
        ("It costs €5.", "It costs 5 ewros.", &["fˈIv jˈuːɹQz"]),
        ("It costs $3.50 or £2 or 1 dollar.", "It costs 3 dollars and 50 cents or 2 pounds or 1 dollar.", &["fˈɪftɪ sˈɛnts"]),
        ("That is 19,99 € and 30 EUR.", "That is 19 ewros and 99 cents and 30 ewros.", &[]),
        ("Running at 60 fps.", "Running at 60 F P S.", &["ˈɛf pˈiː ˈɛs"]),
        ("A 3 GHz chip.", "A 3 gigahertz chip.", &[]),
        ("You have 5 GB left.", "You have 5 gigabytes left.", &[]),
        ("A 1920x1080 screen at 5 MB/s and 10 Mbps.", "A nineteen twenty by ten eighty screen at 5 megabytes per second and 10 megabits per second.", &[]),
        ("JAI is ready.", "Jay is ready.", &["ʤˈA ɪz"]),
        ("The CPU and GPU and RAM.", "The C P U and G P U and Ram.", &[]),
        ("The AI reads a URL via an API.", "The AI reads a U R L via an eh P I.", &["ən ˈA pˈiː ˈI"]),
        ("The LED is on.", "The L E D is on.", &["ˈɛl ˈiː dˈiː"]),
        ("He is a Ph.D. student.", "He is a P H D student.", &[]),
        ("For example, e.g. this, i.e. that, etc.", "For example, for example this, that is that, et cetera", &[]),
        ("Dr. Smith and Mr. Jones, Alice vs. Bob.", "Doctor Smith and Mister Jones, Alice versus Bob.", &[]),
        // German names inside English sentences: the names German, every English word English.
        ("Herr Müller and Jürgen Schröder live on Hauptstraße.", "Herr Müller and Jürgen Schröder liv on Hauptstraße.", &["hˈɛə mˈylʌ ænd", "jˈyɾɡən", "ʃɾˈøːdʌ", "lˈɪv", "hˈWptstɾˌɑːse"]),
        ("She flew to München and Köln and Düsseldorf.", "She flew to München and Köln and Düsseldorf.", &["ʃiː flˈuː", "mˈynçən ænd kˈœln ænd dˈysəldˌɔəf"]),
        ("Nürnberg, Stuttgart and Würzburg.", "Nürnberg, Stuttgart and Würzburg.", &["nˈyɾnbɛək,", "ʃtˈʊtɡaət ænd vˈyɾʦbʊək"]),
        ("Frau Meyer from Hamburg met Wolfgang and Hans in Berlin.", "Frau Meyer from Hamburg met Wolfgang and Hans in Berlin.", &["fɹɒm hˈambʊək mˈɛt", "bɛəlˈiːn"]),
        ("Meet at the Marktplatz in Darmstadt.", "Meet at the Marktplatz in Darmstadt.", &["mˈaəktplaʦ", "dˈaəmstat"]),
        ("The Straße is long.", "The Straße is long.", &["ðə ʃtɾˈɑːse ɪz lˈɒŋ"]),
        // English hard words and heteronyms.
        ("I read the book yesterday.", "I red the book yesterday.", &["ɹˈɛd"]),
        ("Did you read it yesterday?", "Did you read it yesterday?", &["ɹˈiːd"]),
        ("I have read the book.", "I have red the book.", &[]),
        ("Is it live?", "Is it lyve?", &["lˈIv"]),
        ("He took the lead.", "He took the lead.", &["lˈiːd"]),
        ("Lead pipes are old.", "Led pipes are old.", &["lˈɛd"]),
        ("Close the door.", "Cloze the door.", &["klˈQz"]),
        ("He is close to me.", "He is close to me.", &["klˈQs"]),
        ("Please record it and close the window.", "Please rekord it and cloze the window.", &["ɹɪkˈɔːd"]),
        ("Set a record.", "Set a record.", &["ɹˈɛkɔːd"]),
        ("Wind the clock.", "Wined the clock.", &["wˈInd"]),
        ("It is Wednesday.", "It is Wednesday.", &["wˈɛnzdA"]),
        ("The colonel agreed.", "The colonel agreed.", &["kˈɜːnᵊl"]),
        ("On the quay.", "On the quay.", &["kˈiː"]),
        ("An epitome of style.", "An epitome of style.", &["ɪpˈɪtəmɪ"]),
        ("Worcestershire sauce.", "Worcestershire sauce.", &["wˈʊstəʃə"]),
    ];

    /// The probe bank: each sentence through the lexicon and the phonemizer, as `tts` runs a clause.
    #[test]
    fn the_probe_bank_is_said_right() {
        for (text, spoken, sounds) in CHECKED {
            let (said_text, ipa) = said(text);
            println!("{text}\n   => {said_text}\n   => {ipa}");
            if shared().backend_name() != "espeak-ng (library)" {
                continue;
            }
            assert_eq!(&said_text, spoken, "{text}");
            for sound in *sounds {
                assert!(ipa.contains(sound), "{text}: {ipa} lacks {sound}");
            }
        }
        // An English sentence with German names stays English; a German one stays German.
        assert!(!sentence_is_german("Herr Müller and Jürgen Schröder live in München."));
        assert!(!sentence_is_german("She flew to München and Köln and Düsseldorf."));
        assert!(sentence_is_german("Schöne Grüße aus Köln."));
        let runs = language_runs("Herr Müller and Jürgen Schröder live in München");
        assert_eq!(runs.iter().filter(|(l, _)| *l == Lang::En).map(|(_, t)| t.as_str()).collect::<Vec<_>>(), ["and", "live in"], "{runs:?}");
        for english in ["I will read the Wednesday quay report", "Colonel Worcestershire records a Hamburger", "The School schedule is a Hamburger"] {
            assert!(language_runs(english).iter().all(|(l, _)| *l == Lang::En), "{english}");
        }
    }

    const PROBES: &[&str] = &[
        "It is 42 degrees.", "That is 3.5 meters.", "We have 1,250,000 users.", "The 21st of May.", "In 1999 and 2026.", "About 85% done.", "It is -5 degrees.",
        "At 15:30 sharp.", "At 7:05 sharp.", "At 3 pm sharp.", "At 3 p.m. sharp.", "at 15h", "It is half past three.",
        "On 21.11.2026 we meet.", "On Nov 21 we meet.", "On 21 November 2026 we meet.",
        "It is 5 km away.", "It is 20°C outside.", "He drove 120 km/h.", "It costs €5.", "It costs $3.50.", "You have 5 GB left.", "Running at 60 fps.", "A 3 GHz chip.",
        "JAI is ready.", "The CPU and GPU and RAM.", "A USB stick on the PC.", "The AI reads a URL via an API.", "For example, e.g. this, i.e. that, etc.", "Dr. Smith and Mr. Jones, Alice vs. Bob.",
        "Herr Müller and Jürgen Schröder live on Hauptstraße.", "She flew to München and Köln and Düsseldorf.", "Nürnberg, Stuttgart and Würzburg.", "Meet Jürgen in Nürnberg.", "The Straße is long.",
        "I read the book yesterday.", "I will read the book.", "I have read the book.", "Is it live?", "He took the lead.", "Lead the way.", "Set a record.", "Record a video.", "It is Wednesday.", "The colonel agreed.",
        "It costs $3.50 or £2 or 1 dollar.", "That is 19,99 € and 30 EUR.", "Meet at 3:30 pm or 12 am.", "A 1920x1080 screen at 5 MB/s and 10 Mbps.", "Wait 3-5 minutes.", "From 1990 to 2000 and in 2005.",
        "Yesterday I read the news.", "Did you read it yesterday?", "Close the door.", "Please record it and close the window.", "Lead pipes are old.", "Frau Meyer from Hamburg met Wolfgang and Hans in Berlin.",
        "Meet at the Marktplatz in Darmstadt.", "Call an API from the AI.", "The LED is on.", "He is a Ph.D. student.", "On Nov 21st at 7 a.m. sharp.",
        "On the quay.", "An epitome of style.", "Worcestershire sauce.", "The wind is strong.", "Wind the clock.", "Tear in the paper.", "Close the door.", "He is close to me.",
    ];

    #[test]
    fn espeak_backend_if_installed() {
        let p = shared();
        let ipa = p.phonemize("Right away, Sir. Opening Spotify now.");
        assert!(!ipa.is_empty());
        assert!(ipa.contains(',') && ipa.ends_with('.'), "punctuation kept: {ipa}");
        println!("[{}] {ipa}", p.backend_name());
        if matches!(p.backend, Backend::Library(_)) {
            // One string, two languages: the German words carry German sounds (ç, x).
            let mixed = p.phonemize("Your WebUntis shows LK Mathematik and Geschichte, Sir.");
            assert!(mixed.contains("ɡəʃˈɪçte") && mixed.contains("atematˈiːk") && mixed.contains("ˌɛlkˈɑː") && mixed.ends_with('.'), "{mixed}");
            assert!(mixed.contains("ʃˈQz") || mixed.contains("ʃQz"), "English stays English: {mixed}");
            let hello = p.phonemize("Good evening, Sir. All systems are online.");
            assert!(hello.replace('ˈ', "").contains("ɒnlIn") && !hello.contains(['^', 'e']) && !hello.contains("aɪ"), "{hello}");
            let german = p.phonemize("Ich habe nicht viel Zeit, morgen um acht.");
            assert!(german.contains("ɪç") && german.contains("ˈaxt"), "{german}");
            // In a German sentence "Sir" stays the English word, and a word he leans on is
            // found as the sentence's language says it.
            let evening = p.phonemize("Guten Abend, Sir. Ich habe heute nicht viel Zeit.");
            assert!(evening.contains("sˌɜː") && !evening.contains("zˈiː"), "{evening}");
            let (line, strong) = ("Ich mache das sofort und nicht später, Sir.", ["sofort".to_string()]);
            let (said, alone) = (p.phonemize(line), p.words(&strong, line));
            assert!(crate::prosody::find(&said.chars().collect::<Vec<_>>(), &alone[0].chars().collect::<Vec<_>>(), 0).is_some(), "{alone:?} in {said}");
            // Switching back to English after German.
            assert_eq!(p.phonemize("Right away, Sir."), p.phonemize("Right away, Sir."));
            assert!(!p.phonemize("Right away, Sir.").contains('ʁ'));
        }
    }

    #[test]
    fn a_sentence_of_another_language_is_found() {
        let lines: &[(Lang, &[&str])] = &[
            (Lang::Fr, &["Bonjour, Monsieur. Le dîner sera prêt dans une demi-heure.", "Je suis désolé, le colis n'arrivera pas aujourd'hui.", "Voulez-vous que j'éteigne la lumière du salon ?", "Il fera sec toute la journée, mais ce soir il fera froid.", "Merci beaucoup, Sir."]),
            (Lang::Es, &["Buenas tardes, señor. La cena estará lista en media hora.", "Lo siento, el paquete no llegará hoy.", "¿Quiere que apague la luz del salón?", "El próximo tren a Madrid sale en diez minutos.", "Muchas gracias, Sir."]),
            (Lang::It, &["Buonasera, signore. La cena sarà pronta tra mezz'ora.", "Mi dispiace, il pacco non arriverà oggi.", "Il prossimo treno per Roma parte tra dieci minuti.", "Grazie mille, Sir."]),
            (Lang::Pt, &["Boa tarde, senhor. O jantar estará pronto em meia hora.", "Lamento, a encomenda não chegará hoje.", "Quer que eu apague a luz da sala?", "Muito obrigado, Sir."]),
            (Lang::Nl, &["Goedenavond, meneer. Het eten is over een half uur klaar.", "Het spijt me, het pakket komt vandaag niet meer aan.", "Wilt u dat ik het licht in de woonkamer uitdoe?", "Dank u wel, Sir."]),
            (Lang::De, &["Guten Abend, Sir. Ich habe heute nicht viel Zeit.", "Ich mache das sofort und nicht später, Sir."]),
            // A greeting alone.
            (Lang::Fr, &["Bonsoir, Sir.", "Merci."]),
            (Lang::Es, &["Gracias, Sir.", "Hola, Sir."]),
            (Lang::It, &["Ciao!", "Buongiorno, Sir."]),
            // English with foreign names and titles in it stays English.
            (Lang::En, &["Ben, Sir.", "OS", "Yes, Sir.", "Sir.", "Now playing De La Soul, Sir.", "La La Land is on at eight, Sir.", "Playing La Bamba.", "Los Angeles", "Certainly, Sir.", "Opening Spotify.", "Paused.", "Done, Sir.", "El Paso is in Texas.", "Viva la Vida by Coldplay.", "Tour de France", "Cirque du Soleil", "The café is open.", "I met Ben van Dijk.", "Volume 40 percent.", "Lights off."]),
        ];
        for (lang, sentences) in lines {
            for sentence in *sentences {
                assert_eq!(sentence_language(sentence), *lang, "{sentence}");
            }
        }
        // None of the two thousand orders Sir might say (English and German) is taken for
        // another language, and no row's word is one that makes a phrase English.
        fn sentences(value: &serde_json::Value, out: &mut Vec<String>) {
            match value {
                serde_json::Value::String(s) => out.push(s.clone()),
                serde_json::Value::Array(a) => a.iter().for_each(|v| sentences(v, out)),
                serde_json::Value::Object(o) => o.values().for_each(|v| sentences(v, out)),
                _ => {}
            }
        }
        let mut orders = Vec::new();
        for file in [include_str!("../tests/fixtures/phrasings_a.json"), include_str!("../tests/fixtures/phrasings_b.json"), include_str!("../tests/fixtures/phrasings_c.json"), include_str!("../tests/fixtures/phrasings_d.json")] {
            sentences(&serde_json::from_str(file).expect("corpus"), &mut orders);
        }
        assert!(orders.len() > 1500, "{}", orders.len());
        for order in &orders {
            assert!(matches!(sentence_language(order), Lang::En | Lang::De), "{order}");
        }
        for tongue in TONGUES {
            assert!(!tongue.words.iter().any(|w| ENGLISH.contains(w)), "{:?}", tongue.lang);
        }
    }

    #[test]
    fn a_request_names_the_language_and_an_accent_is_named_by_a_word() {
        for (request, lang) in [
            ("say good morning in French", Lang::Fr),
            ("What is thank you in Spanish?", Lang::Es),
            ("what's the Italian word for butterfly", Lang::It),
            ("was heißt danke auf Niederländisch", Lang::Nl),
            ("translate that into Portuguese", Lang::Pt),
            ("sag das bitte auf Deutsch", Lang::De),
            ("Is the French Open on today?", Lang::En),
            ("play some Spanish guitar music", Lang::En),
            ("what's the weather", Lang::En),
        ] {
            assert_eq!(language_named(request), lang, "{request}");
        }
        assert_eq!([accent_named("American"), accent_named("schottischem"), accent_named("British"), accent_named("normal"), accent_named("French")], [Some(1), Some(2), Some(0), Some(0), None]);
        // An American keeps the r and flaps the t; a Scot rolls the r.
        assert_eq!(postprocess_accent("ðə wˈɔːɾɚɹ ɪz hˈɑːɾɚɹ ɪnðə kˈɑː^ɹ pˈɑː^ɹk", false), "ðə wˈɔTəɹ ɪz hˈɑTəɹ ɪnðə kˈɑɹ pˈɑɹk");
        assert_eq!(postprocess_accent("ɡˌo^ʊ hˈo^ʊm lˈɪɾə^l bˈɜːd", false), "ɡˌO hˈOm lˈɪTᵊl bˈɜɹd");
        assert_eq!(postprocess_accent("ðə wˈɔːtəɹ ɪz hˈɒtəɹ ɪnðə kˈaːr pˈaːrk", true), "ðə wˈɔːtəɹ ɪz hˈɒtəɹ ɪnðə kˈaːɾ pˈaːɾk");
        // Another language keeps eSpeak's sounds, its tied ones as single letters.
        assert_eq!(postprocess_tongue("ɡrˈat^sje mˈille d^zˈɛro"), "ɡrˈaʦje mˈille ʣˈɛro");
        assert_eq!(postprocess_tongue("lə- dinˈe səʁˈa pʁˈɛ"), "lə dinˈe səʁˈa pʁˈɛ");
    }

    #[test]
    fn other_languages_and_accents_are_read_by_their_own_voices() {
        let p = shared();
        if !matches!(p.backend, Backend::Library(_)) {
            return;
        }
        // A whole sentence of another language, with his English "Sir".
        let french = p.phonemize("Bonjour, Sir. Le dîner sera prêt dans une demi-heure.");
        assert!(french.contains("dinˈe səʁˈa pʁˈɛ") && french.contains("sˌɜː") && !french.contains(['^', '-']), "{french}");
        // A request that named the language: a word alone and what stands in quotation marks.
        let butterfly = p.phonemize_as("Mariposa, Sir.", Lang::Es);
        assert!(butterfly.contains("aɾipˈosa") && butterfly.contains("sˌɜː"), "{butterfly}");
        let quoted = p.phonemize_as("In Italian it is \"grazie mille\", Sir.", Lang::It);
        assert!(quoted.contains("ɡrˈaʦje mˈille") && quoted.contains("ɪtˈæl"), "{quoted}");
        // As his translations are worded: the language's name in English, the words in theirs.
        let translated = p.phonemize_as("In Spanish: mariposa, Sir.", Lang::Es);
        assert!(translated.contains("spˈænɪʃ") && translated.contains("aɾipˈosa") && translated.contains("sˌɜː"), "{translated}");
        let german = p.phonemize_as("In German: Schmetterling, Sir.", Lang::De);
        assert!(german.contains("ʤˈɜːmən") && german.contains("ʃmˈɛt"), "{german}");
        // The same word with no language asked for is English, as ever; a greeting is not.
        assert!(p.phonemize("Mariposa, Sir.").contains("æɹɪp") && p.phonemize("Gracias, Sir.").contains("ɡɾˈaθjas"));
        // His accents: the same sentence, an American's and a Scot's sounds.
        let line = "The water is hotter in the car park.";
        let (own, american, scottish) = (p.read(line, RP), p.read(line, (1, ACCENTS[1].1)), p.read(line, (2, ACCENTS[2].1)));
        assert!(own.contains("wˈɔːtə") && american.contains("wˈɔTəɹ") && american.contains("pˈɑɹk") && scottish.contains("pˈaːɾk"), "{own} | {american} | {scottish}");
        // Back in his own English afterwards.
        assert_eq!(p.read(line, RP), own);
    }
}
