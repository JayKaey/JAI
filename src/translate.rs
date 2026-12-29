//! "Translate good morning into Japanese", "how do you say thank you in Spanish", "was heißt
//! Schmetterling auf Französisch" (Sir, 2026-11-22: "JAI translates anything into anything,
//! extremely fast"): one short request to the language model with nothing else in it (no
//! tools, no history, no prompt of his), the translation shown, said and put on the clipboard.

use crate::pattern::Regex;
use std::sync::LazyLock;

/// The language a word names, in English: "japanese", "Japanisch", "ins Englische" → its name.
pub fn language(word: &str) -> Option<&'static str> {
    const NAMES: &[(&str, &[&str])] = &[
        ("English", &["english", "englisch"]),
        ("German", &["german", "deutsch"]),
        ("French", &["french", "französisch", "franzoesisch"]),
        ("Spanish", &["spanish", "spanisch"]),
        ("Italian", &["italian", "italienisch"]),
        ("Portuguese", &["portuguese", "portugiesisch"]),
        ("Dutch", &["dutch", "niederländisch", "holländisch"]),
        ("Polish", &["polish", "polnisch"]),
        ("Russian", &["russian", "russisch"]),
        ("Ukrainian", &["ukrainian", "ukrainisch"]),
        ("Turkish", &["turkish", "türkisch", "tuerkisch"]),
        ("Greek", &["greek", "griechisch"]),
        ("Swedish", &["swedish", "schwedisch"]),
        ("Norwegian", &["norwegian", "norwegisch"]),
        ("Danish", &["danish", "dänisch"]),
        ("Finnish", &["finnish", "finnisch"]),
        ("Czech", &["czech", "tschechisch"]),
        ("Hungarian", &["hungarian", "ungarisch"]),
        ("Romanian", &["romanian", "rumänisch"]),
        ("Croatian", &["croatian", "kroatisch"]),
        ("Arabic", &["arabic", "arabisch"]),
        ("Hebrew", &["hebrew", "hebräisch"]),
        ("Persian", &["persian", "farsi", "persisch"]),
        ("Hindi", &["hindi"]),
        ("Chinese", &["chinese", "mandarin", "chinesisch"]),
        ("Japanese", &["japanese", "japanisch"]),
        ("Korean", &["korean", "koreanisch"]),
        ("Vietnamese", &["vietnamese", "vietnamesisch"]),
        ("Thai", &["thai", "thailändisch"]),
        ("Indonesian", &["indonesian", "indonesisch"]),
        ("Latin", &["latin", "latein", "lateinisch"]),
        ("Swahili", &["swahili", "suaheli"]),
        ("Irish", &["irish", "irisch"]),
        ("Esperanto", &["esperanto"]),
    ];
    let w = word.trim().to_lowercase();
    // ("ins Englische", "ins Spanische")
    let w = w.strip_suffix('e').filter(|s| s.ends_with("sch")).unwrap_or(&w);
    NAMES.iter().find(|(_, words)| words.contains(&w)).map(|(name, _)| *name)
}

/// (what to translate, into which language) when Sir asks for a translation of words he says;
/// "translate this" (his selection) and "the clipboard" are the selection's.
pub fn parse(text: &str) -> Option<(String, &'static str)> {
    static ASKED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r#"(?i)^(?:jai,?\s+|jay,?\s+)?(?:please\s+|can\s+you\s+|could\s+you\s+|bitte\s+)?(?:translate|übersetze?|uebersetze?)\s+["'„“]?(?P<a>.+?)["'“”]?\s+(?:into|in|to|auf|ins|nach)\s+(?P<to>[\p{L}]+)(?:\s+(?:please|for\s+me|bitte))?[.!?]?$"#,
            r#"|(?i)^(?:jai,?\s+|jay,?\s+)?(?:how\s+do\s+(?:you|i|we)\s+say|how\s+would\s+you\s+say|how\s+to\s+say|what(?:'s|\s+is)|what\s+does)\s+["'„“]?(?P<b>.+?)["'“”]?\s+(?:mean\s+)?in\s+(?P<to2>[\p{L}]+)[.!?]?$"#,
            r#"|(?i)^(?:jai,?\s+|jay,?\s+)?(?:was\s+heißt|was\s+heisst|was\s+bedeutet|wie\s+sagt\s+man)\s+["'„“]?(?P<c>.+?)["'“”]?\s+(?:auf|in)\s+(?P<to3>[\p{L}]+)[.!?]?$"#,
        ))
        .expect("valid translation regex")
    });
    const SELECTION: &[&str] = &[
        "this", "that", "it", "the selection", "the selected text", "what i selected", "what i copied", "my clipboard", "the clipboard", "das", "das hier", "die auswahl",
        "die zwischenablage", "den markierten text", "das markierte",
    ];
    let c = ASKED.captures(text.trim())?;
    let what = c.name("a").or(c.name("b")).or(c.name("c"))?.as_str().trim();
    let into = language(c.name("to").or(c.name("to2")).or(c.name("to3"))?.as_str())?;
    (!what.is_empty() && !SELECTION.contains(&what.to_lowercase().as_str())).then(|| (what.to_string(), into))
}

/// What everybody asks for first, in the languages asked for most: his small model wrote no word
/// of Japanese for "good morning" (2026-12-29).
pub fn known(words: &str, into: &str) -> Option<&'static str> {
    const PHRASES: [&[&str]; 15] = [
        &["hello", "hi", "hallo"], &["good morning", "guten morgen"], &["good night", "gute nacht"], &["goodbye", "good bye", "bye", "auf wiedersehen", "tschüss"], &["please", "bitte"],
        &["thank you", "thanks", "danke"], &["thank you very much", "thank you so much", "thanks a lot", "vielen dank", "danke schön"], &["yes", "ja"], &["no", "nein"],
        &["sorry", "im sorry", "i am sorry", "entschuldigung", "es tut mir leid"], &["how are you", "wie geht es dir", "wie gehts"], &["i love you", "ich liebe dich"], &["cheers", "prost"],
        &["happy birthday", "alles gute zum geburtstag"], &["happy new year", "frohes neues jahr"],
    ];
    const SAID: &[(&str, [&str; 15])] = &[
        ("German", ["Hallo", "Guten Morgen", "Gute Nacht", "Auf Wiedersehen", "Bitte", "Danke", "Vielen Dank", "Ja", "Nein", "Es tut mir leid", "Wie geht es dir?", "Ich liebe dich", "Prost", "Alles Gute zum Geburtstag", "Frohes neues Jahr"]),
        ("French", ["Bonjour", "Bonjour", "Bonne nuit", "Au revoir", "S'il vous plaît", "Merci", "Merci beaucoup", "Oui", "Non", "Désolé", "Comment vas-tu ?", "Je t'aime", "Santé", "Joyeux anniversaire", "Bonne année"]),
        ("Spanish", ["Hola", "Buenos días", "Buenas noches", "Adiós", "Por favor", "Gracias", "Muchas gracias", "Sí", "No", "Lo siento", "¿Cómo estás?", "Te amo", "Salud", "Feliz cumpleaños", "Feliz año nuevo"]),
        ("Italian", ["Ciao", "Buongiorno", "Buonanotte", "Arrivederci", "Per favore", "Grazie", "Grazie mille", "Sì", "No", "Mi dispiace", "Come stai?", "Ti amo", "Salute", "Buon compleanno", "Buon anno"]),
        ("Portuguese", ["Olá", "Bom dia", "Boa noite", "Adeus", "Por favor", "Obrigado", "Muito obrigado", "Sim", "Não", "Desculpa", "Como estás?", "Amo-te", "Saúde", "Feliz aniversário", "Feliz ano novo"]),
        ("Dutch", ["Hallo", "Goedemorgen", "Welterusten", "Tot ziens", "Alsjeblieft", "Dank je", "Heel erg bedankt", "Ja", "Nee", "Het spijt me", "Hoe gaat het?", "Ik hou van je", "Proost", "Gefeliciteerd met je verjaardag", "Gelukkig nieuwjaar"]),
        ("Swedish", ["Hej", "God morgon", "God natt", "Hej då", "Snälla", "Tack", "Tack så mycket", "Ja", "Nej", "Förlåt", "Hur mår du?", "Jag älskar dig", "Skål", "Grattis på födelsedagen", "Gott nytt år"]),
        ("Polish", ["Cześć", "Dzień dobry", "Dobranoc", "Do widzenia", "Proszę", "Dziękuję", "Dziękuję bardzo", "Tak", "Nie", "Przepraszam", "Jak się masz?", "Kocham cię", "Na zdrowie", "Wszystkiego najlepszego z okazji urodzin", "Szczęśliwego Nowego Roku"]),
        ("Turkish", ["Merhaba", "Günaydın", "İyi geceler", "Hoşça kal", "Lütfen", "Teşekkür ederim", "Çok teşekkür ederim", "Evet", "Hayır", "Özür dilerim", "Nasılsın?", "Seni seviyorum", "Şerefe", "Doğum günün kutlu olsun", "Mutlu yıllar"]),
        ("Russian", ["Привет (privyet)", "Доброе утро (dobroye utro)", "Спокойной ночи (spokoynoy nochi)", "До свидания (do svidaniya)", "Пожалуйста (pozhaluysta)", "Спасибо (spasibo)", "Большое спасибо (bolshoye spasibo)", "Да (da)", "Нет (nyet)", "Извините (izvinite)", "Как дела? (kak dela)", "Я тебя люблю (ya tebya lyublyu)", "За здоровье (za zdorovye)", "С днём рождения (s dnyom rozhdeniya)", "С Новым годом (s Novym godom)"]),
        ("Greek", ["Γεια σου (yia sou)", "Καλημέρα (kaliméra)", "Καληνύχτα (kaliníchta)", "Αντίο (adío)", "Παρακαλώ (parakaló)", "Ευχαριστώ (efcharistó)", "Ευχαριστώ πολύ (efcharistó polý)", "Ναι (ne)", "Όχι (óchi)", "Συγγνώμη (signómi)", "Τι κάνεις; (ti kánis)", "Σ' αγαπώ (s'agapó)", "Στην υγειά μας (stin yiá mas)", "Χρόνια πολλά (chrónia pollá)", "Καλή χρονιά (kalí chroniá)"]),
        ("Arabic", ["مرحبا (marhaban)", "صباح الخير (sabah al-khayr)", "تصبح على خير (tusbih ala khayr)", "مع السلامة (ma'a as-salama)", "من فضلك (min fadlak)", "شكرا (shukran)", "شكرا جزيلا (shukran jazilan)", "نعم (na'am)", "لا (la)", "آسف (asif)", "كيف حالك؟ (kayfa haluk)", "أحبك (uhibbuk)", "في صحتك (fi sihhatik)", "عيد ميلاد سعيد (eid milad sa'id)", "سنة جديدة سعيدة (sana jadida sa'ida)"]),
        ("Chinese", ["你好 (nǐ hǎo)", "早上好 (zǎoshang hǎo)", "晚安 (wǎn'ān)", "再见 (zàijiàn)", "请 (qǐng)", "谢谢 (xièxie)", "非常感谢 (fēicháng gǎnxiè)", "是 (shì)", "不 (bù)", "对不起 (duìbuqǐ)", "你好吗？ (nǐ hǎo ma)", "我爱你 (wǒ ài nǐ)", "干杯 (gānbēi)", "生日快乐 (shēngrì kuàilè)", "新年快乐 (xīnnián kuàilè)"]),
        ("Japanese", ["こんにちは (konnichiwa)", "おはようございます (ohayō gozaimasu)", "おやすみなさい (oyasuminasai)", "さようなら (sayōnara)", "お願いします (onegaishimasu)", "ありがとう (arigatō)", "ありがとうございます (arigatō gozaimasu)", "はい (hai)", "いいえ (iie)", "ごめんなさい (gomen nasai)", "お元気ですか (ogenki desu ka)", "愛してる (aishiteru)", "乾杯 (kanpai)", "お誕生日おめでとう (otanjōbi omedetō)", "明けましておめでとう (akemashite omedetō)"]),
        ("Korean", ["안녕하세요 (annyeonghaseyo)", "좋은 아침이에요 (joeun achimieyo)", "안녕히 주무세요 (annyeonghi jumuseyo)", "안녕히 가세요 (annyeonghi gaseyo)", "부탁합니다 (butakhamnida)", "감사합니다 (gamsahamnida)", "정말 감사합니다 (jeongmal gamsahamnida)", "네 (ne)", "아니요 (aniyo)", "죄송합니다 (joesonghamnida)", "어떻게 지내세요? (eotteoke jinaeseyo)", "사랑해요 (saranghaeyo)", "건배 (geonbae)", "생일 축하합니다 (saengil chukahamnida)", "새해 복 많이 받으세요 (saehae bok mani badeuseyo)"]),
    ];
    let words = words.to_lowercase().replace(['\'', '’'], "");
    let words = words.trim_matches(|c: char| !c.is_alphanumeric());
    let at = PHRASES.iter().position(|ways| ways.contains(&words))?;
    SAID.iter().find(|(language, _)| *language == into).map(|(_, said)| said[at])
}

/// What the model is told: the translation alone, and how it sounds when its script is not ours.
pub fn instruction(into: &str) -> String {
    format!("Translate the text into {into}. Reply with the translation only: no quotes, no notes. If {into} is not written in Latin letters, add how it is pronounced in Latin letters in round brackets after it.")
}

/// (shown, said) for a translation the model gave: "Japanese: おはよう (ohayō)" shown, its
/// sound said.
pub fn reply(into: &str, translation: &str) -> (String, String) {
    let t = translation.trim().trim_matches(['"', '“', '”', '„']).trim();
    let sound = t.rsplit_once('(').filter(|_| t.ends_with(')') && !t.is_ascii()).map(|(_, s)| s.trim_end_matches(')').trim()).unwrap_or(t);
    (format!("{into}: {t}"), format!("In {into}: {sound}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_everybody_asks_for_is_known_by_heart() {
        assert_eq!(known("Good morning", "Japanese"), Some("おはようございます (ohayō gozaimasu)"));
        assert_eq!(known("I'm sorry", "Spanish"), Some("Lo siento"));
        assert_eq!(known("danke", "Korean"), Some("감사합니다 (gamsahamnida)"));
        assert_eq!((known("the station", "French"), known("hello", "Thai")), (None, None));
        assert_eq!(reply("Greek", known("yes", "Greek").unwrap()).1, "In Greek: ne");
    }

    /// Sir's ways of asking for a translation, in English and German, into any language; his
    /// selection, a question about the weather and a sum stay theirs.
    #[test]
    fn any_words_into_any_language() {
        for (text, what, into) in [
            ("Translate good morning into Japanese", "good morning", "Japanese"),
            ("translate 'where is the station' to French please", "where is the station", "French"),
            ("How do you say thank you in Spanish?", "thank you", "Spanish"),
            ("What's butterfly in Italian", "butterfly", "Italian"),
            ("What does merci beaucoup mean in English?", "merci beaucoup", "English"),
            ("Was heißt Schmetterling auf Französisch?", "Schmetterling", "French"),
            ("Übersetze Guten Morgen ins Englische", "Guten Morgen", "English"),
            ("Jay, wie sagt man danke auf Japanisch", "danke", "Japanese"),
        ] {
            assert_eq!(parse(text), Some((what.to_string(), into)), "{text}");
        }
        for text in ["Translate this into Spanish", "translate my clipboard to German", "What's the weather in Berlin?", "What is 5 euros in dollars?", "translate the page", "Übersetze das hier auf Englisch"] {
            assert_eq!(parse(text), None, "{text}");
        }
        assert_eq!(reply("Japanese", "おはようございます (ohayō gozaimasu)"), ("Japanese: おはようございます (ohayō gozaimasu)".into(), "In Japanese: ohayō gozaimasu".into()));
        assert_eq!(reply("French", "\"Merci (beaucoup)\""), ("French: Merci (beaucoup)".into(), "In French: Merci (beaucoup)".into()));
    }
}
