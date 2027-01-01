use super::*;
use crate::{
    conditions,
    kit_notes::{self, When},
};
use eframe::egui::pos2;
use tracks::{Besides, Tracker};
use vision::{Body, PERSON};

#[test]
fn a_camera_he_no_longer_has_is_taken_out_by_word() {
    for (said, which) in [
        ("remove the other camera from my room camera", "other"),
        ("remove the tapo camera", "tapo"),
        ("forget the tapo", "tapo"),
        ("delete the second camera", "other"),
        ("take out the old camera", "other"),
        ("i dont have the tapo any more", "tapo"),
        ("i dont have the other camera anymore", "other"),
        ("remove the webcam from the room camera", "webcam"),
        ("entferne die tapo kamera", "tapo"),
        ("nimm die andere kamera aus der raumkamera", "other"),
        ("die andere kamera habe ich nicht mehr", "other"),
        ("ich habe die tapo nicht mehr", "tapo"),
    ] {
        assert_eq!(command(said), Some(json!({ "action": "remove_camera", "target": which })), "{said}");
    }
    for other in ["remove the camera", "forget what you saw", "delete the photo from my camera", "i dont have a camera", "close the camera", "remove the box"] {
        assert_ne!(command(other).map(|args| args["action"].clone()), Some(json!("remove_camera")), "{other}");
    }
}

#[test]
fn room_camera_voice_orders_and_mishearings_are_distinct_from_public_webcams_and_feeds() {
    for (words, action, target) in [
        ("Jay, open room camera.", "setup", ""),
        ("Start watching", "watch", ""),
        ("Take a photo", "photo", ""),
        ("Can you take a picture of me?", "photo", ""),
        ("Take a selfie in ten seconds.", "photo", ""),
        ("Take another photo with the webcam", "photo", ""),
        ("Take my picture, please.", "photo", ""),
        ("Mach ein Foto von mir", "photo", ""),
        ("Mach mal ein Selfie in fünf Sekunden", "photo", ""),
        ("Fotografier mich mal", "photo", ""),
        ("Let's play rock, paper, scissors!", "game", ""),
        ("Jay, do you want to play a round of rock paper scissors with me?", "game", ""),
        ("Rock, paper, scissors", "game", ""),
        ("Spielen wir Schere, Stein, Papier?", "game", ""),
        ("Lass uns noch eine Runde Schere Stein Papier spielen", "game", ""),
        ("Watch the room", "watch", ""),
        ("You can observe me again", "watch", ""),
        ("Beobachte das Zimmer", "watch", ""),
        ("Beobachte mich wieder", "watch", ""),
        ("Show the Tapo camera", "preview", ""),
        ("Show me what you see", "preview", ""),
        ("Show both cameras", "preview", ""),
        ("Show me my camera feed", "preview", ""),
        ("Jay, show me where my mouse is.", "locate", "mouse"),
        ("Show me my keyboard on camera", "locate", "keyboard"),
        ("Put a red box around my gaming mouse", "locate", "mouse"),
        ("Zeig mir, wo meine Maus ist", "locate", "mouse"),
        ("Track my mouse live", "follow", "mouse"),
        ("Verfolge meine Computermaus", "follow", "mouse"),
        ("Stop tracking the mouse", "manual", "mouse"),
        ("Where did you last see my phone?", "recall", "phone"),
        ("Where did you last see my mouse?", "recall", "mouse"),
        ("Wo hast du mein Handy zuletzt gesehen?", "recall", "phone"),
        ("Forget object locations", "clear_locations", ""),
        ("Forget what you saw", "forget", ""),
        ("Hide the camera preview", "hide", ""),
        ("What can you see?", "describe", ""),
        ("Was siehst du gerade?", "describe", ""),
        ("Follow me", "follow", "me"),
        ("Track person two", "follow", "person 2"),
        ("Folge mir", "follow", "me"),
        ("Look left", "aim", "left"),
        ("Turn the camera right", "aim", "right"),
        ("Schau nach unten", "aim", "down"),
        ("Find my bottle with the camera", "find", "bottle"),
        ("Find my bottle with your camera", "find", "bottle"),
        ("Search for my bottle with your camera", "find", "bottle"),
        ("Use your camera to find my bottle", "find", "bottle"),
        ("Such meine Flasche mit der Kamera", "find", "bottle"),
        ("Find my keys", "recall", "key"),
        ("Help me find my keys", "recall", "key"),
        ("Look for my glasses", "recall", "glasses"),
        ("Finde meine Flasche", "recall", "bottle"),
        ("Such nach meiner Flasche", "recall", "bottle"),
        ("Hilf mir, meine Schlüssel zu finden", "recall", "key"),
        ("Is my bottle still on the desk?", "recall", "bottle"),
        ("Steht meine Flasche auf dem Tisch?", "recall", "bottle"),
        ("Is my phone on the bed?", "recall", "phone"),
        ("Tell me where my bottle is", "recall", "bottle"),
        ("Kannst du mein Handy sehen?", "recall", "phone"),
        ("Stop following me", "manual", ""),
        ("Stop watching", "stop", ""),
        ("Jay, stop watching me.", "stop", ""),
        ("Don't observe me anymore", "stop", ""),
        ("Jay, do not observe me any more.", "stop", ""),
        ("Give me some privacy", "stop", ""),
        ("Hör auf mich zu beobachten", "stop", ""),
        ("Beobachte mich nicht mehr", "stop", ""),
        // (Said in any way: "no" is taken off the front like "well" and "okay".)
        ("No longer observe me.", "stop", ""),
        ("Jay, you don't need to watch me any longer", "stop", ""),
        ("I no longer want you to observe me", "stop", ""),
        ("I want you to stop looking at me", "stop", ""),
        ("Quit spying on me", "stop", ""),
        ("Don't watch me while I sleep", "stop", ""),
        ("Ich will nicht, dass du mich beobachtest", "stop", ""),
        ("Du brauchst mir nicht mehr zuzuschauen", "stop", ""),
        ("Schau mich nicht an", "stop", ""),
        // His hand, and what is in it.
        ("How many fingers am I holding up?", "fingers", ""),
        ("Jay, how many fingers am I holding up right now?", "fingers", ""),
        ("How many fingers do you see?", "fingers", ""),
        ("Wie viele Finger halte ich hoch?", "fingers", ""),
        ("What do I have in my hand?", "holding", ""),
        ("What am I holding up?", "holding", ""),
        ("Can you tell me what I'm holding in my hand?", "holding", ""),
        ("Was habe ich in der Hand?", "holding", ""),
        ("Was halte ich gerade hoch?", "holding", ""),
        // What he does, and who is there.
        ("What am I doing?", "look", ""),
        ("Was mache ich gerade?", "look", ""),
        ("What am I wearing?", "look", ""),
        ("Am I wearing glasses?", "look", ""),
        ("Am I smiling?", "look", ""),
        ("Do I look tired today?", "look", ""),
        ("Trage ich eine Mütze?", "look", ""),
        ("How do I look?", "look", ""),
        ("Am I alone?", "people", ""),
        ("Is anyone behind me?", "people", ""),
        ("Is there someone behind me?", "people", ""),
        ("Keep watching me at all times", "watch", ""),
        ("Can you see me?", "people", ""),
        ("Can you see my phone?", "recall", "phone"),
        ("Can you see what I'm doing?", "look", ""),
        ("Can you see how many fingers I'm holding up?", "fingers", ""),
        ("Is my door open?", "look", "room"),
        ("Did I leave the door open?", "look", "room"),
        ("Ist meine Tür zu?", "look", "room"),
        ("What's behind me?", "look", "room"),
        ("Show me where my blanket is.", "look", "room"),
        ("Show me my jacket.", "look", "room"),
        ("Zeig mir meine Jacke.", "look", "room"),
        ("Where's my charger?", "look", "room"),
        ("Wo ist meine Jacke?", "look", "room"),
        ("Did anybody come in while I was gone?", "history", "visitors"),
        ("I want you to watch me", "watch", ""),
        ("Turn on the camera", "watch", ""),
        ("I don't want you to watch me", "stop", ""),
        ("Turn off my camera", "stop", ""),
        ("Am I wearing my headset?", "people", ""),
        ("Ist jemand in meinem Zimmer?", "people", ""),
        // How he sits.
        ("Am I slouching?", "people", ""),
        ("How's my posture?", "people", ""),
        ("Check my posture", "people", ""),
        ("Sitze ich gerade?", "people", ""),
        ("I'm sitting up straight.", "upright", ""),
        ("I'm not slouching!", "upright", ""),
        // What he remembers.
        ("When did I leave my room?", "history", "left"),
        ("How long was I away?", "history", "away"),
        ("How long have I been sitting?", "history", "sitting"),
        ("Was anyone in my room while I was gone?", "history", "visitors"),
        ("War jemand in meinem Zimmer?", "history", "visitors"),
        ("What did I show you?", "history", "shown"),
        ("What was I holding?", "history", "shown"),
        ("What was I holding in my hand just now?", "history", "shown"),
        ("Was hatte ich in der Hand?", "history", "shown"),
        // Through the camera.
        ("What's on my camera?", "look", ""),
        ("Who is in front of the camera?", "look", ""),
        ("Was sieht die Kamera?", "look", ""),
        // Hands, faces, and other programs.
        ("Turn on gestures", "gestures", ""),
        ("Turn off hand control", "gestures", ""),
        ("Control my computer with hand gestures", "gestures", ""),
        ("Lass mich den PC mit der Hand steuern", "gestures", ""),
        ("Schalte die Gestensteuerung aus", "gestures", ""),
        ("I want to control my PC with hand gestures", "gestures", ""),
        ("I don't want to control my PC with my hand anymore", "gestures", ""),
        ("Gesten an", "gestures", ""),
        ("What gestures do you know?", "gesture_list", ""),
        ("Welche Gesten gibt es?", "gesture_list", ""),
        ("How do your gestures work?", "gesture_list", ""),
        ("Show me my gestures", "gesture_list", ""),
        ("Edit my gestures", "gesture_list", ""),
        ("I want to customize my hand gestures", "gesture_list", ""),
        ("Can I change the gestures?", "gesture_list", ""),
        ("Bearbeite meine Gesten", "gesture_list", ""),
        ("Zeig mir meine Gesten", "gesture_list", ""),
        // How well he sees it.
        ("Do you see my hand?", "hand", ""),
        ("Can you see my hands?", "hand", ""),
        ("Jay, how well do you see my hand?", "hand", ""),
        ("Why are you not detecting my hands?", "hand", ""),
        ("JAI, you don't see my hands.", "hand", ""),
        ("Warum erkennst du meine Hände nicht?", "hand", ""),
        ("Why don't you see my hand?", "hand", ""),
        ("Why don't my gestures work?", "hand", ""),
        ("The hand control isn't working", "hand", ""),
        ("Why is the hand control so laggy?", "hand", ""),
        ("Siehst du meine Hand?", "hand", ""),
        ("Warum funktioniert die Handsteuerung nicht?", "hand", ""),
        ("Meine Gesten gehen nicht", "hand", ""),
        ("Can you see what's in my hand?", "holding", ""),
        ("Let me show you a new gesture", "teach_gesture", ""),
        ("Learn a new gesture", "teach_gesture", ""),
        ("I want to add a gesture", "teach_gesture", ""),
        ("New gesture", "teach_gesture", ""),
        ("Ich zeig dir eine neue Geste", "teach_gesture", ""),
        ("Neue Geste", "teach_gesture", ""),
        ("Let me make my own gesture", "teach_gesture", ""),
        ("I want to create my own gesture", "teach_gesture", ""),
        ("I want to be able to create my own gesture", "teach_gesture", ""),
        ("Make a gesture", "teach_gesture", ""),
        ("Can I make a custom gesture?", "teach_gesture", ""),
        ("Ich will eine eigene Geste erstellen", "teach_gesture", ""),
        ("Lass mich eine eigene Geste machen", "teach_gesture", ""),
        ("Calibrate my hand", "calibrate", ""),
        ("Can you calibrate the hand gestures?", "calibrate", ""),
        ("Learn where my screens are", "calibrate", ""),
        ("Let me show you where my monitors are", "calibrate", ""),
        ("Kalibriere meine Hand", "calibrate", ""),
        ("Kalibrier die Gestensteuerung", "calibrate", ""),
        ("Lerne, wo meine Bildschirme sind", "calibrate", ""),
        ("Forget where my screens are", "uncalibrate", ""),
        ("Vergiss die Kalibrierung der Kamera", "uncalibrate", ""),
        ("Open your camera", "preview", ""),
        ("Show me my room camera", "preview", ""),
        ("Show me my keyboard", "locate", "keyboard"),
        ("Zeig mir meine Brille", "locate", "glasses"),
        ("Remember my face", "learn", "me"),
        ("Person one is me", "learn", "me"),
        ("Merk dir mein Gesicht", "learn", "me"),
        ("Remember this person as Max", "learn", "max"),
        ("This is my friend Max, remember his face", "learn", "max"),
        ("Remember my friend Max's face", "learn", "max"),
        ("Don't pause my videos when I leave the room", "videos", ""),
        ("Forget my face", "unlearn", "me"),
        ("Forget Max's face", "unlearn", "max"),
        ("Share my camera with Discord", "share", ""),
        ("Teile meine Kamera mit Discord", "share", ""),
        // On and off, however he puts it.
        ("Jay, activate room camera", "watch", ""),
        ("Activate the room camera", "watch", ""),
        ("Switch on the camera please", "watch", ""),
        ("Camera on", "watch", ""),
        ("Turn my webcam back on", "watch", ""),
        ("Schalte die Kamera wieder ein", "watch", ""),
        ("Aktiviere die Raumkamera", "watch", ""),
        ("Activate my room camera and show it to me", "watch", ""),
        ("Turn on the camera and show me what you see", "watch", ""),
        ("Schalte die Kamera ein und zeig sie mir", "watch", ""),
        ("Stop the camera", "stop", ""),
        ("Could you stop the camera?", "stop", ""),
        ("Shut off the camera", "stop", ""),
        ("Camera off", "stop", ""),
        ("Disable the room camera", "stop", ""),
        ("Schalte die Kamera aus", "stop", ""),
        ("Kamera ausschalten", "stop", ""),
        ("Start watching my room", "watch", ""),
        ("Watch my room while I'm gone", "watch", ""),
        ("Keep an eye on my room", "watch", ""),
        ("Can you keep an eye on the room while I'm at school?", "watch", ""),
        ("I want you to watch me from now on", "watch", ""),
        ("Keep watching me until I tell you to stop", "watch", ""),
        ("Fang an, mich zu beobachten", "watch", ""),
        ("Behalte mein Zimmer im Auge, während ich weg bin", "watch", ""),
        ("Du kannst mich wieder beobachten", "watch", ""),
        ("Can you not watch me for a bit?", "stop", ""),
        ("Could you please not look at me right now?", "stop", ""),
        ("How many fingers is this?", "fingers", ""),
        ("Did somebody come into my room while I was at school?", "history", "visitors"),
        ("Turn the camera a bit to the left", "aim", "left"),
        ("Follow me around", "follow", "me"),
        ("This is my friend Max, remember him", "learn", "max"),
    ] {
        let (tool, args) = crate::phrasings::route(words).unwrap_or_else(|| panic!("{words} not routed"));
        assert_eq!(tool, TOOL, "{words} {args}");
        assert_eq!(args["action"], action, "{words} {args}");
        assert_eq!(args["target"].as_str().unwrap_or(""), target, "{words}");
    }
    for (words, on) in [
        ("Turn on gestures", true),
        ("Turn off hand control", false),
        ("Schalte die Gestensteuerung aus", false),
        ("Schalte die Gesten wieder ein", true),
        ("I want to control my PC with hand gestures", true),
        ("I don't want to control my PC with my hand anymore", false),
        ("Don't pause my videos when I leave the room", false),
        ("Stop pausing my video when I leave", false),
        ("Pausiere meine Videos nicht, wenn ich rausgehe", false),
        ("Pause my video whenever I leave the room", true),
    ] {
        assert_eq!(crate::phrasings::route(words).unwrap().1["on"], on, "{words}");
    }
    for text in [
        "stop watching ripgrep",
        "show me my keyboard shortcuts",
        "show me my phone",
        "the person of the year is me",
        "that's me",
        "calibrate my 3d printer",
        "calibrate the colours of my monitors",
        "show me where my monitors are",
        "how do i calibrate a camera",
        "show me the webcams in berlin",
        "can i start watching",
        "don't start watching",
        "what are you watching",
        "play watch me",
        "find files",
        "find my phone",
        "show me where my mouse pointer is",
        "track my mouse cursor",
        "don't track my mouse",
        "show me where my mouse is and start playing music",
        "where is my keyboard driver",
        "look up the weather",
        // Fingers and hands that are not before the camera.
        "how many fingers do humans have",
        "how many fingers does a sloth have",
        "what should i do with my hands",
        "what hand beats a flush in poker",
        "what stocks am i holding",
        "what do i have on my calendar",
        "what am i supposed to do",
        "what is the best camera to buy",
        "is my camera on",
        "who is behind the company",
        "can you see my screen",
        "is the window maximised",
        "is the door in minecraft made of iron",
        "ist die tür zu hause abgeschlossen",
        "pause the video",
        "pause the video when it is over",
        "this is my friend max remember his voice",
        "did anyone call while i was gone",
        // (With nothing held up, and no question of the kind before it.)
        "what is this",
        "was ist das",
        "read this",
        "and now",
        "again",
        "how long was the war",
        "when did i leave a comment",
        "remember my password",
        "remember my friend is vegetarian",
        "remember my friend likes pizza",
        "forget the milk",
        // The camera, a gesture and a look that are none of his.
        "who invented the camera",
        "what is a webcam",
        "what did i write about the camera",
        "read my notes about the camera",
        "what does the red light on my camera mean",
        "that was a nice gesture",
        "it's an empty gesture",
        "das war eine nette geste",
        "turn off mouse gestures",
        "what hand gestures are rude in japan",
        "what a nice new gesture",
        "show me how to add a gesture on my touchpad",
        "when i make dinner play some music",
        "when i show you a picture open spotify",
        "when i hold a meeting mute my microphone",
        "when i move to the right open spotify",
        "when i swipe left on my phone nothing happens",
        "when i swipe left on my touchpad go back",
        "when i point at the door open spotify",
        "when i point left go back",
        "when i draw a card open spotify",
        "when i do this quest open spotify",
        "if i give up open spotify",
        "if i give you the ok shut down my pc",
        "wenn ich dir das okay gebe öffne spotify",
        "when i make peace with my brother play some music",
        "when i make a fist it hurts",
        "wenn ich mache was ich will",
        "why did you stop watching me",
        "don't worry, you can watch it",
        "don't stop watching me",
        "stop watching youtube",
        "i don't want to watch this any more",
        "ich will nicht mehr zuschauen",
        "share my screen",
        "was machst du gerade",
        "turn on the camera light",
        "put the camera on discord",
        "keep an eye on the download",
        "watch me play minecraft",
        "monitor my cpu",
        "did anyone win while i was playing",
        "change the sign to open",
        "how do you play rock paper scissors",
        "who invented rock paper scissors",
        "find my phone",
        "look for my file",
        "find my mouse pointer",
        "find the report",
        "is my keyboard on",
        "look for a new keyboard",
        "help me find a gift",
    ] {
        assert!(command(&crate::intents::normalize_phrase(text)).is_none(), "{text}: {:?}", command(&crate::intents::normalize_phrase(text)));
    }
    // Something is held up: then these are about it. And a short word asks the last one again.
    let heard = |text: &str| crate::intents::normalize_phrase(text);
    for text in ["What's this?", "JAI, what is this?", "What is that?", "Look at this!", "Look what I have here", "Hey JAI, look at this, what is it?", "Do you know what this is?", "Was ist das hier?", "Schau mal, was ist das?", "Guess what this is"] {
        assert!(words::points_out(&heard(text)) && !words::reads_out(&heard(text)), "{text}");
    }
    for text in ["What does this say?", "Can you read this for me?", "What's written on it?", "Was steht hier drauf?", "Lies mir das bitte vor"] {
        assert!(words::reads_out(&heard(text)) && !words::points_out(&heard(text)), "{text}");
    }
    for text in ["And now?", "What about now?", "And this?", "How about this one?", "Try again", "Und jetzt?", "And how many now?"] {
        assert!(words::once_more(&heard(text)), "{text}");
    }
    for text in ["What is this song?", "Look at this website and summarise it for me please", "What is it like in Japan?", "Now play some music", "Read this article"] {
        assert!(!words::points_out(&heard(text)) && !words::reads_out(&heard(text)) && !words::once_more(&heard(text)), "{text}");
    }
    assert!(is_stop("Jay, stop watching!") && is_stop("Stop watching me.") && is_stop("Don't observe me anymore."));
    // (Without his name before it, what players shout at each other is none of his orders.)
    for text in ["stop watching a download", "Look away!", "Close your eyes", "Give me some privacy", "Don't watch me, watch the door!"] {
        assert!(!is_stop(text), "{text}");
    }
    for action in ["watch", "preview", "follow", "find", "aim", "locate", "clear_locations", "forget", "learn", "unlearn", "gestures", "teach_gesture", "videos", "share"] {
        let args = json!({"action":action,"target":"me"});
        assert!(!crate::tools::only_looks(TOOL, &args), "{action}");
        assert!(crate::ask_first::question("watch", TOOL, &args).is_some(), "{action}");
    }
    for action in ["describe", "status", "setup", "recall", "fingers", "holding", "look", "people", "history", "gesture_list"] {
        assert!(crate::tools::only_looks(TOOL, &json!({"action":action})), "{action}");
    }
    assert!(crate::smart_home::guarded());
    assert!(crate::kit::acts_for_whoever_speaks(TOOL));
    assert_eq!(crate::hud_dock::id_prefix_for("the room camera"), Some(TOOL));
}

/// What his hands do and what comes of it, in his own words.
#[test]
fn he_says_how_well_he_sees_a_hand() {
    let (near, far, edge) = (Some((0.15, false)), Some((0.02, false)), Some((0.15, true)));
    assert_eq!(sight(&[near; 4], true, false, None), "Yes, Sir, I see your hand.");
    assert_eq!(sight(&[near, None, None, near], true, false, None), "I see your hand only now and then, Sir.");
    assert_eq!(sight(&[None; 4], true, false, None), "I see you, Sir, but no hand.");
    assert_eq!(sight(&[None; 4], false, false, None), "I see nobody there, Sir.");
    assert_eq!(sight(&[None; 4], false, true, None), "It's too dark to see anything, Sir.");
    assert!(sight(&[far; 4], true, false, None).ends_with("very small in the picture."));
    assert!(sight(&[near, edge], true, false, None).ends_with("at the edge of the picture."));
    assert_eq!(sight(&[near], true, false, Some((95.6, 29.7, 9.))), "Yes, Sir, I see your hand. When it last steered I had it in 96 of 100 pictures, and 30 came a second.");
    assert!(sight(&[near], true, false, Some((70., 14., 12.))).ends_with("and 14 came a second. The light is dim for the camera."));
    assert!(sight(&[near], true, false, Some((70., 14., 60.))).ends_with("and 14 came a second. The PC was busy."));
}

#[test]
fn sir_says_a_gesture_and_what_it_does() {
    let one = |hand, way| vec![Step::new(hand, way)];
    let both = |hand, way| vec![Step { other: Some(hand), ..Step::new(hand, way) }];
    let still = |signs: &[Sign]| signs.iter().map(|sign| Step::new(*sign, Way::Still)).collect::<Vec<_>>();
    use Sign::*;
    for (said, steps, does) in [
        ("When I make a fist, open Spotify", still(&[Fist]), Deed::Order("open spotify".into())),
        ("Open Spotify when I make a fist", still(&[Fist]), Deed::Order("open spotify".into())),
        ("Whenever I give a thumbs up, start my playlist", still(&[ThumbUp]), Deed::Order("start my playlist".into())),
        ("Play my playlist when I give a thumbs up", still(&[ThumbUp]), Deed::Order("play my playlist".into())),
        ("When I show two fists, mute my PC", both(Fist, Way::Still), Deed::Order("mute my pc".into())),
        ("When I swipe left with two fingers, skip this song", one(Two, Way::Left), Deed::Order("skip this song".into())),
        ("When I move my hand up, turn the volume up", one(Palm, Way::Up), Deed::Order("turn the volume up".into())),
        ("When I make a fist and then open my hand, lock the PC", still(&[Fist, Palm]), Deed::Order("lock the pc".into())),
        ("When I swipe left and then right, take a screenshot", vec![Step::new(Palm, Way::Left), Step::new(Palm, Way::Right)], Deed::Order("take a screenshot".into())),
        ("When I pinch with my middle finger, right click", still(&[PinchMiddle]), Deed::RightClick),
        ("When I point up, turn the volume up", still(&[Point]), Deed::Order("turn the volume up".into())),
        ("Wenn ich nach oben zeige, mach die Musik lauter", still(&[Point]), Deed::Order("mach die musik lauter".into())),
        ("When I move two fingers, scroll", one(Two, Way::Free), Deed::Scroll),
        ("When I swipe up, scroll", one(Palm, Way::Up), Deed::Page),
        ("When I swipe left, move the window out of the way", one(Palm, Way::Left), Deed::Aside),
        ("Wenn ich nach rechts wische, schieb das Fenster weg", one(Palm, Way::Right), Deed::Aside),
        ("When I make the rock sign, do nothing", still(&[Rock]), Deed::Nothing),
        ("Wenn ich eine Faust mache, öffne Spotify", still(&[Fist]), Deed::Order("öffne spotify".into())),
        ("Öffne Spotify, wenn ich eine Faust mache", still(&[Fist]), Deed::Order("öffne spotify".into())),
        ("Wenn ich nach links wische, nächstes Lied", one(Palm, Way::Left), Deed::Next),
        ("When I make my sign one, open Spotify", still(&[Own1]), Deed::Order("open spotify".into())),
        ("When I move my sign 2 to the left, skip this song", one(Own2, Way::Left), Deed::Order("skip this song".into())),
        ("Wenn ich mit zwei Fingern nach oben wische, mach die Musik lauter", one(Two, Way::Up), Deed::Order("mach die musik lauter".into())),
        ("Change the fist gesture to pause the music", still(&[Fist]), Deed::Order("pause the music".into())),
        ("Change the thumbs up gesture to open Spotify", still(&[ThumbUp]), Deed::Order("open spotify".into())),
        ("Change the swipe left gesture to take a screenshot", one(Palm, Way::Left), Deed::Order("take a screenshot".into())),
    ] {
        let (tool, args) = crate::phrasings::route(said).unwrap_or_else(|| panic!("{said} not routed"));
        assert_eq!((tool.as_str(), &args["action"]), (TOOL, &json!("teach_gesture")), "{said}: {args}");
        let (read, rest) = words::gesture(args["gesture"].as_str().unwrap_or("")).unwrap_or_else(|| panic!("{said}: {args}"));
        assert_eq!((read.clone(), rest), (steps, ""), "{said}");
        assert_eq!(words::deed(args["order"].as_str().unwrap(), Some(&read[read.len() - 1].way)), Some(does), "{said}");
    }
    // What he answers to "What shall it do, Sir?" is for the one he has just shown.
    let asked = json!({ "orders": [format!("when {NEW}, {{}}")], "tool": TOOL });
    for (answer, order) in [("Open Spotify.", "open spotify"), ("Pause the music", "pause the music"), ("It should take a screenshot", "take a screenshot"), ("Mute", "mute"), ("Right click", "right click"), ("Open Discord and play music", "open discord and play music"), ("Öffne Spotify", "öffne spotify")] {
        let whole = crate::missing::completed(&asked, answer).unwrap_or_else(|| panic!("{answer} completes nothing"));
        let (tool, args) = crate::phrasings::route(&whole).unwrap_or_else(|| panic!("{whole} not routed"));
        assert_eq!((tool.as_str(), &args), (TOOL, &json!({ "action": "teach_gesture", "gesture": NEW, "order": order })), "{answer}");
    }
    for other in ["What time is it?", "Hmm.", "Never mind", "I like pizza"] {
        assert_eq!(crate::missing::completed(&asked, other), None, "{other}");
    }
    // His own hand for something his gestures do, and a new one for an order of his.
    for (said, order) in [("Let me show you my right click", "right click"), ("Learn how I right click", "right click"), ("Ich zeig dir meinen Rechtsklick", "rechtsklick"), ("Make a gesture that opens Discord", "open discord"), ("I want to make my own gesture for opening Spotify", "open spotify"), ("Create a gesture that takes a screenshot", "take a screenshot"), ("Make me a new hand gesture to pause the music", "pause the music")] {
        let (tool, args) = crate::phrasings::route(said).unwrap_or_else(|| panic!("{said} not routed"));
        assert_eq!((tool.as_str(), &args), (TOOL, &json!({ "action": "teach_gesture", "order": order })), "{said}");
    }
    assert!(!crate::phrasings::route("Make me a sign that says welcome").is_some_and(|(tool, _)| tool == TOOL));
    // Without a word for it he shows it.
    for said in ["When I do this, open Spotify", "Open Spotify when I do this", "When I draw a heart in the air, open Spotify", "When I draw the letter Z, open Spotify", "Wenn ich das hier mache, öffne Spotify", "Wenn ich ein Herz zeichne, öffne Spotify"] {
        let (tool, args) = crate::phrasings::route(said).unwrap_or_else(|| panic!("{said} not routed"));
        assert_eq!((tool.as_str(), &args["action"], &args["gesture"]), (TOOL, &json!("teach_gesture"), &json!(null)), "{said}: {args}");
        assert!(args["order"].as_str().unwrap().ends_with("spotify"), "{said}: {args}");
    }
    // The open hand alone takes hold of the PC, and what goes along with a hand needs one that moves.
    assert!(words::gesture("i raise my open hand").is_none());
    // (He is told so: the order itself is not carried out.)
    for said in ["Pause the music when I hold up my hand", "When I show you my hand, pause the music", "Pause the music when I hold up my open hand", "Wenn ich die Hand hebe, pausiere die Musik"] {
        let (tool, args) = crate::phrasings::route(said).unwrap_or_else(|| panic!("{said} not routed"));
        assert_eq!((tool.as_str(), &args["action"]), (TOOL, &json!("teach_gesture")), "{said}: {args}");
        assert_eq!(words::takes_hold(args["gesture"].as_str().unwrap()), Some(""), "{said}: {args}");
    }
    assert_eq!(words::deed("scroll", Some(&Way::Still)), None);
    assert_eq!(begins(), "raise your open hand");
}

#[test]
fn room_camera_protocols_round_trip_and_compose_with_conditions() {
    for e in Event::ALL {
        let line = When::Sees(e).line();
        assert_eq!(kit_notes::when_of(&line), Some(When::Sees(e)), "{line}");
        let rule = kit_notes::rule_command(&format!("whenever {} then pause the music", line.to_lowercase())).unwrap();
        assert_eq!(rule["when"], json!({"kind":"sees","event":e}));
        assert_eq!(rule["then"], "pause the music");
    }
    assert_eq!(kit_notes::when_of("wenn ich mein Headset abnehme"), Some(When::Sees(Event::TakeOff)));
    assert_eq!(kit_notes::when_of("I get up from my chair"), Some(When::Sees(Event::Stand)));
    assert_eq!(kit_notes::when_of("I take my head set off"), Some(When::Sees(Event::TakeOff)));
    assert_eq!(kit_notes::when_of("I leave the room without my headset"), Some(When::Sees(Event::Leave(Some(false)))));
    assert_eq!(kit_notes::when_of("I leave the room with my headset on"), Some(When::Sees(Event::Leave(Some(true)))));
    assert_eq!(kit_notes::when_of("I give a thumbs up"), Some(When::Sees(Event::Sign(Sign::ThumbUp))));
    assert_eq!(kit_notes::when_of("someone enters my room"), Some(When::Sees(Event::Visitor)));
    assert_eq!(kit_notes::when_of("wenn jemand in mein Zimmer kommt"), Some(When::Sees(Event::Visitor)));
    assert!(Event::Leave(None).accepts(Event::Leave(Some(true))));
    assert!(!Event::Leave(Some(false)).accepts(Event::Leave(None)));
    assert!(!Event::Sign(Sign::ThumbUp).accepts(Event::Sign(Sign::ThumbDown)));
    for (said, event, then) in [
        ("whenever someone enters my room, pause the music", Event::Visitor, "pause the music"),
        ("tell me when someone comes into my room", Event::Visitor, "tell me"),
        ("let me know if anyone comes in", Event::Visitor, "tell me"),
        ("sag mir bescheid wenn jemand in mein zimmer kommt", Event::Visitor, "tell me"),
        // The order first, and the short words for coming and going.
        ("Pause the music when I leave the room", Event::Leave(None), "pause the music"),
        ("Mach die Musik aus, wenn ich das Zimmer verlasse", Event::Leave(None), "mach die musik aus"),
        ("Lock the PC when I leave", Event::Leave(None), "lock the pc"),
        ("When I leave, pause the music", Event::Leave(None), "pause the music"),
        ("When I come back, play some music", Event::Return, "play some music"),
        ("Lower the volume whenever someone comes in", Event::Visitor, "lower the volume"),
        // How he sits.
        ("Tell me when I slouch", Event::Slouch, "tell me"),
        ("Tell me when I'm slouching", Event::Slouch, "tell me"),
        ("Whenever I slouch, dim the lights", Event::Slouch, "dim the lights"),
        ("Whenever I slouch, say sit up straight", Event::Slouch, "say sit up straight"),
        ("Say well done when I stand up", Event::Stand, "say well done"),
        ("Tell me to sit up straight when I slouch", Event::Slouch, "tell me"),
        ("Remind me to sit up straight when I'm slouching", Event::Slouch, "tell me"),
        ("Remind me to sit up straight", Event::Slouch, "tell me"),
        ("Watch my posture", Event::Slouch, "tell me"),
        ("Achte auf meine Haltung", Event::Slouch, "tell me"),
        ("Sag mir Bescheid, wenn ich krumm sitze", Event::Slouch, "tell me"),
    ] {
        let rule = crate::phrasings::route(said).unwrap_or_else(|| panic!("{said}")).1;
        assert_eq!((&rule["when"], &rule["then"]), (&json!({"kind":"sees","event":event}), &json!(then)), "{said}: {rule}");
    }
    // A program that is left, a question, a reminder for once and the way home are no such rule.
    for said in ["when i leave discord mute the music", "do you know when i leave the room", "what do you do when i leave the room", "remind me to call max when im back", "play some music when i come back from school", "when i come back from school play some music"] {
        assert!(kit_notes::rule_command(said).is_none_or(|rule| rule["when"]["kind"] != "sees"), "{said}: {:?}", kit_notes::rule_command(said));
    }
    assert!(kit_notes::rule_command("when i stand up i feel tall").is_none());
    for said in ["watch my back", "tell me when i am late", "remind me to sit down with max"] {
        assert!(kit_notes::rule_command(said).is_none(), "{said}: {:?}", kit_notes::rule_command(said));
    }
    for said in ["stop watching my posture", "stop telling me when im slouching", "dont remind me to sit up straight any more", "hör auf auf meine haltung zu achten", "hör auf meine haltung zu achten"] {
        assert_eq!(kit_notes::rule_command(said), Some(json!({"action": "remove", "about": "whenever I slouch"})), "{said}");
    }
    let p = conditions::protocol_of("Whenever I stand up from my chair, only if my headset is on and music is playing, pause the music, turn off the desk lamp").unwrap();
    assert_eq!(p.when, ["I stand up"]);
    assert_eq!(p.only_if, ["my headset is on", "music is playing"]);
    assert_eq!(p.steps.len(), 2);
    for condition in ["I am standing", "I am sitting", "my headset is off", "my headset is on"] {
        assert_eq!(conditions::if_of(condition).unwrap().line(), condition);
    }
    assert_eq!(reading(), Reading::default());
}

#[test]
fn room_camera_uses_a_sealed_camera_account_only_on_its_original_lan_address() {
    let v = Vault::in_memory();
    let mut setup = Setup::default();
    for host in ["example.com", "http://example.com", "127.0.0.1", "0.0.0.0", "10.0.0.1:8080", "192.168.1.1/camera", "203.0.113.8"] {
        assert!(setup.camera(host, "fixture", "example", false).is_err());
    }
    setup.tapo = Some(setup.camera("192.168.10.8", "fixture", "example", false).unwrap());
    setup.usb = Some("Front".into());
    setup.save(&v).unwrap();
    // A switch changes nothing else, and an account saved before there were any still loads.
    set(&v, |setup| (setup.always, setup.hands_off) = (true, true)).unwrap();
    let saved = Setup::load(&v);
    assert_eq!((saved.usb.as_deref(), saved.always, saved.hands_off, saved.plays_on), (Some("Front"), true, true, false));
    assert_eq!(saved.camera("192.168.10.8", "fixture", "", true).unwrap().password, "example");
    assert!(saved.camera("192.168.10.9", "fixture", "", false).is_err());
    assert!(saved.camera("192.168.10.8", "different", "", false).is_err());
    let before: Setup = serde_json::from_str(r#"{"tapo":null,"usb":"Front"}"#).unwrap();
    assert!(!before.always && !before.hands_off && !before.plays_on);
    Setup::default().save(&v).unwrap();
    assert!(v.token(TOOL).is_none());
}

// ------------------------------------------------------------------------- who is there ----

const SIZE: eframe::egui::Vec2 = eframe::egui::vec2(1000., 500.);

/// Someone about `x` (0 to 1) with this face.
fn someone(x: f32, print: &[f32]) -> Person {
    let face = Rect::from_center_size(pos2(x * SIZE.x, 180.), vec2(70., 90.));
    Person { rect: Rect::from_center_size(pos2(x * SIZE.x, 320.), vec2(240., 360.)), score: 0.9, face: Some(face), eyes: None, print: print.to_vec(), body: None }
}

/// The same with his shoulders at this height (0 to 1) and this broad (in heights).
fn shoulders(mut person: Person, y: f32, broad: f32) -> Person {
    let x = person.rect.center().x;
    let mut body = [(Pos2::ZERO, 0.); 33];
    body[11] = (pos2(x + broad * SIZE.y / 2., y * SIZE.y), 0.95);
    body[12] = (pos2(x - broad * SIZE.y / 2., y * SIZE.y), 0.95);
    body[0] = (pos2(x, (y - broad * 0.6) * SIZE.y), 0.95);
    person.body = Some(Body(body));
    person
}

fn look(people: Vec<Person>) -> Look {
    Look { size: SIZE, people, ..Look::default() }
}

fn still() -> Besides {
    Besides { fixed: true, ..Besides::default() }
}

fn names(scene: &Scene) -> Vec<&str> {
    scene.marks.iter().filter(|m| m.class == PERSON).map(|m| m.label.as_str()).collect()
}

const MINE: [f32; 2] = [1., 0.];
const HIS: [f32; 2] = [0., 1.];

#[test]
fn room_camera_knows_taught_faces_and_refuses_to_teach_one_twice() {
    let v = Vault::in_memory();
    let mut p = Profiles::default();
    assert_eq!(p.add(ME, &MINE), Ok(true));
    assert_eq!(p.add(ME, &MINE), Ok(false), "he knows this view");
    assert!(p.add(ME, &HIS).is_ok_and(|fresh| fresh), "another view of the same face is kept");
    assert!(p.add("max", &MINE).unwrap_err().contains("yours"));
    p.people.get_mut(ME).unwrap().truncate(1);
    p.add("max", &HIS).unwrap();
    p.save(&v).unwrap();
    assert_eq!(profiles(&v), ["max", "me"]);
    for name in ["", "person 2", "keyboard", "a name that is far too long to be one of a friend", "max<b>"] {
        assert!(Profiles::name(name).is_err(), "{name}");
    }
    assert_eq!(Profiles::name(" Max Mustermann ").unwrap(), "max mustermann");

    let mut t = Tracker::default();
    let scene = t.update(look(vec![someone(0.3, &MINE), someone(0.75, &HIS)]), still(), &p, 0);
    assert_eq!(names(&scene), ["me", "max"]);
    assert_eq!((scene.sir, scene.reading.present), (Some(0), None), "his face, or a photo of it");
    // A look without the faces (they are read now and then only) changes nothing.
    let scene = t.update(look(vec![someone(0.74, &[]), someone(0.31, &[])]), still(), &p, 400);
    assert_eq!(names(&scene), ["max", "me"]);
    assert_eq!((scene.sir, scene.reading.present), (Some(1), Some(true)), "he moved");
    // Sir goes: the friend who stays is not taken for him.
    let scene = t.update(look(vec![someone(0.74, &[])]), still(), &p, 800);
    assert_eq!((names(&scene), scene.reading.present, scene.guests), (vec!["max"], Some(false), 1));

    forget(&v, "me").unwrap();
    assert_eq!(profiles(&v), ["max"]);
    assert!(forget(&v, "me").unwrap_err().contains("your face"));
}

#[test]
fn room_camera_takes_the_only_one_here_for_sir_until_a_face_says_otherwise() {
    let nobody = Profiles::default();
    let mut t = Tracker::default();
    // No face taught: who is alone at the desk is Sir, turned away as well.
    let back = Person { face: None, ..someone(0.5, &[]) };
    assert_eq!(names(&t.update(look(vec![back.clone()]), still(), &nobody, 0)), ["me"]);
    // Who comes in beside him is someone else, and stays so when Sir leaves.
    for (now, x) in [(300, 0.96), (600, 0.93), (900, 0.9)] {
        let scene = t.update(look(vec![someone(0.5, &[]), someone(x, &[])]), still(), &nobody, now);
        assert_eq!(scene.sir, Some(0));
        assert_eq!(scene.guests, usize::from(now == 900), "counted once he is seen for sure");
    }
    let scene = t.update(look(vec![someone(0.9, &[])]), still(), &nobody, 1200);
    assert_eq!((scene.sir, scene.reading.present, scene.guests), (None, Some(false), 1));
    assert_ne!(names(&scene), ["me"]);

    // With his face taught, someone else who walks into the empty room is not Sir for a moment.
    let mut p = Profiles::default();
    p.add(ME, &MINE).unwrap();
    let mut t = Tracker::default();
    assert!(t.names(&p, 0));
    for now in [0, 1000, 2000] {
        let scene = t.update(look(vec![someone(0.5, &HIS)]), still(), &p, now);
        assert_eq!((scene.sir, scene.reading.present), (None, Some(false)), "at {now}");
    }
    // And Sir is known the moment his face shows.
    let scene = t.update(look(vec![someone(0.5, &HIS), someone(0.15, &MINE)]), still(), &p, 2300);
    assert_eq!(scene.sir, Some(1));

    // His face blurred by the way in, then too dark to be sure of: the only one here is Sir.
    let mut t = Tracker::default();
    let mut sees = |now, x, face: &[f32]| t.update(look(vec![someone(x, face)]), still(), &p, now).sir;
    assert_eq!(sees(0, 0.5, &[0.1, 0.99]), None);
    assert_eq!(sees(1000, 0.48, &[0.4, 0.92]), Some(0));
    assert_eq!(sees(2000, 0.46, &[0.1, 0.99]), Some(0), "one blurred look more takes nothing back");
}

/// While Sir is alone he learns his face from sides he was never shown, and never a stranger's.
#[test]
fn room_camera_learns_on_from_sirs_face() {
    let mut p = Profiles::default();
    p.add(ME, &MINE).unwrap();
    let face = |x: f32, like: f32| someone(x, &[like, (1. - like * like).sqrt()]);
    let (mut t, mut last) = (Tracker::default(), 0);
    let mut sees = |p: &Profiles, now: u64, people: Vec<Person>| {
        // (He looks every few seconds, and reads a face now and then.)
        while last + 4000 < now {
            last += 4000;
            t.update(look(vec![someone(0.46, &[])]), still(), p, last);
        }
        last = now;
        t.update(look(people), still(), p, now);
        t.view.take()
    };
    assert!(sees(&p, 0, vec![face(0.5, 0.5)]).is_none(), "his, but it was not plainly him before");
    assert!(sees(&p, 30_000, vec![face(0.46, 0.9)]).is_none(), "known well enough");
    assert!(sees(&p, 60_000, vec![face(0.46, 0.3)]).is_none(), "may be anybody's");
    let side = sees(&p, 90_000, vec![face(0.46, 0.45)]).expect("him, turned aside");
    assert!(p.learn_on(&side) && p.people[ME].len() == 2 && p.people[ME][1] == side);
    // With a friend there nothing is learnt, and not right after either.
    let other = || someone(0.46, &[0.4, -0.917]);
    for (now, people) in [(91_000, vec![face(0.46, 0.9), face(0.9, 0.1)]), (92_000, vec![other(), face(0.9, 0.1)]), (95_000, vec![other()]), (101_000, vec![other()])] {
        assert!(sees(&p, now, people).is_none(), "{now}");
    }
    assert!(sees(&p, 104_000, vec![other()]).is_some(), "the friend has gone");
    // Full: the view most like another one goes; where each tells something of its own, all stay.
    let around = |n: usize, by: f32| (0..n).map(|i| vec![(i as f32 * by).cos(), (i as f32 * by).sin()]).collect::<Vec<_>>();
    let mut full = Profiles { people: [(ME.to_string(), around(16, 0.1))].into() };
    assert!(full.learn_on(&[-1., 0.]) && full.people[ME].len() == 16);
    let axes = |i: usize| (0..17).map(|k| f32::from(k == i)).collect::<Vec<f32>>();
    let mut apart = Profiles { people: [(ME.to_string(), (0..16).map(axes).collect())].into() };
    assert!(!apart.learn_on(&axes(16)) && apart.people[ME].len() == 16);
    assert!(!Profiles::default().learn_on(&MINE), "he was never shown it");
}

/// With a friend beside him: whoever is most like him is Sir, also after one has passed the other.
#[test]
fn room_camera_tells_sir_from_the_friend_beside_him() {
    let mut p = Profiles::default();
    p.add(ME, &MINE).unwrap();
    // (A face so like his.)
    let face = |x: f32, like: f32| someone(x, &[like, (1. - like * like).sqrt()]);
    // Neither is plainly him, in this light: the one much more like him is. Else nobody.
    let first = |a: f32, b: f32| Tracker::default().update(look(vec![face(0.3, a), face(0.7, b)]), still(), &p, 0).sir;
    assert_eq!((first(0.1, 0.4), first(0.42, 0.2), first(0.34, 0.3)), (Some(1), Some(0), None));
    // Alone and not known yet, in a blurred look: nobody else is there.
    let mut t = Tracker::default();
    let seen: Vec<_> = [(0, 0.1), (400, 0.1), (1000, 0.9), (1400, 0.9)].map(|(now, like)| t.update(look(vec![face(0.5, like)]), still(), &p, now)).into_iter().map(|s| (s.sir, s.look.company)).collect();
    assert_eq!(seen, [(None, false), (None, false), (Some(0), false), (Some(0), false)]);
    // The friend comes to stand where Sir stood, and he beside them: their faces tell it.
    let mut t = Tracker::default();
    for now in [0, 400] {
        assert_eq!(t.update(look(vec![face(0.3, 0.9), face(0.7, 0.1)]), still(), &p, now).sir, Some(0));
    }
    assert!(t.names(&p, 2000), "a known face is read again soon");
    let scene = t.update(look(vec![face(0.3, 0.1), face(0.7, 0.9)]), still(), &p, 2000);
    assert_eq!((scene.sir, scene.look.company), (Some(1), true));
    // Sir goes out of sight behind a friend, who is taken for him until the face has told it a few times.
    let mut t = Tracker::default();
    for now in [0, 400] {
        t.update(look(vec![face(0.3, 0.9), face(0.7, 0.1)]), still(), &p, now);
    }
    let after: Vec<_> = (1..6).map(|n| t.update(look(vec![face(0.3, 0.1)]), still(), &p, 400 + n * 1600).sir).collect();
    assert_eq!(after, [Some(0), Some(0), Some(0), None, None]);
    // And back he is, whoever stands where. Alone again, his hands need no arm to lead to them soon after.
    let back = t.update(look(vec![face(0.3, 0.1), face(0.7, 0.8)]), still(), &p, 9000);
    assert_eq!(back.sir, Some(1));
    let alone = |t: &mut Tracker, now| t.update(look(vec![face(0.7, 0.8)]), still(), &p, now).look.company;
    assert_eq!((alone(&mut t, 12_000), alone(&mut t, 20_000)), (true, false));
}

/// A photo on the wall shows a face and never moves: he is neither Sir nor a guest.
#[test]
fn room_camera_a_photo_on_the_wall_is_nobody() {
    let p = Profiles::default();
    // (The detector's own unrest: a hundredth of the face.)
    let photo = |now: u64| someone(0.85 + (now / 500 % 3) as f32 * 0.0007, &[]);
    let typing = || Besides { typing: true, ..still() };
    // Both are there from the first look on. Who moves is Sir, and nobody visits him.
    let mut t = Tracker::default();
    let mut now = 0;
    let mut go = |t: &mut Tracker, sir: Option<f32>, besides: Besides| {
        now += 500;
        t.update(look(sir.map(|x| someone(x, &[])).into_iter().chain([photo(now)]).collect()), besides, &p, now)
    };
    assert_eq!(go(&mut t, Some(0.4), still()).sir, None, "either could be him");
    for x in [0.41, 0.42, 0.42] {
        let scene = go(&mut t, Some(x), still());
        assert_eq!((scene.sir, scene.guests), (Some(0), 0));
    }
    // He leaves: the photo is not him.
    for _ in 0..200 {
        let scene = go(&mut t, None, still());
        assert_eq!((scene.reading.present, scene.guests), (Some(false), 0));
    }
    // Nobody but the photo in view from the start: he cannot tell, and knows after a minute.
    let mut t = Tracker::default();
    let seen: Vec<Option<bool>> = (0..140).map(|_| go(&mut t, None, still()).reading.present).collect();
    assert!(seen[..121].iter().all(Option::is_none) && seen[121..].iter().all(|s| *s == Some(false)), "{seen:?}");
    now += 60_000;
    let mut go = |t: &mut Tracker, sir: Option<f32>, besides: Besides| {
        now += 500;
        t.update(look(sir.map(|x| someone(x, &[])).into_iter().chain([photo(now)]).collect()), besides, &p, now)
    };
    assert_eq!(go(&mut t, None, still()).reading.present, Some(false), "it is known again at once");
    let scene = go(&mut t, Some(0.3), still());
    assert_eq!((scene.sir, scene.guests, names(&scene)), (Some(0), 0, vec!["me"]));
    // Where nothing moves he looks every five seconds. That makes no one of the photo either.
    let mut t = Tracker::default();
    let slow: Vec<Option<bool>> = (0..20).map(|i| t.update(look(vec![photo(0)]), still(), &p, i * 5000).reading.present).collect();
    assert_eq!((slow[12], slow[13], slow[19]), (None, Some(false), Some(false)));
    // Sir sat before it, so that it shows when he goes: he is not said to be there still.
    let mut t = Tracker::default();
    for (i, x) in [0.6, 0.62, 0.6, 0.63].into_iter().enumerate() {
        t.update(look(vec![someone(x, &[])]), still(), &p, i as u64 * 500);
    }
    let after: Vec<Option<bool>> = (4..140).map(|i| t.update(look(vec![photo(i * 500)]), still(), &p, i * 500).reading.present).collect();
    assert_eq!((after[0], after.last()), (None, Some(&Some(false))));
    // Sir sits as still as a photo for minutes: he types now and then, and stays himself.
    let mut t = Tracker::default();
    for now in (0..300_000).step_by(500) {
        let x = if now == 1000 { 0.49 } else { 0.5 };
        let scene = t.update(look(vec![someone(x, &[])]), if now % 40_000 < 1000 { typing() } else { still() }, &p, now);
        assert_eq!(scene.reading.present, Some(true), "at {now}");
    }
}

#[test]
fn room_camera_a_picture_a_jacket_or_the_dark_is_nobody() {
    let p = Profiles::default();
    let thing = |name, rect: Rect| Thing { name, rect, score: 0.8 };
    let face_on_screen = Person { rect: Rect::from_min_size(pos2(600., 120.), vec2(90., 120.)), ..someone(0.64, &[]) };
    let screen = thing("screen", Rect::from_min_size(pos2(560., 90.), vec2(300., 200.)));
    let mut t = Tracker::default();
    let scene = t.update(look(vec![face_on_screen.clone()]), Besides { things: Some(vec![screen.clone()]), fixed: true, ..Besides::default() }, &p, 0);
    assert_eq!((names(&scene).len(), scene.reading.present), (0, Some(false)));
    // (The screen is still where it was in the looks that do not look for things.)
    assert_eq!(t.update(look(vec![face_on_screen]), still(), &p, 400).reading.present, Some(false));

    // A jacket on the chair: the quick look calls it a person, the detector of things twice not.
    let jacket = Person { face: None, ..someone(0.5, &[]) };
    let mut t = Tracker::default();
    let looked = |things| Besides { things: Some(things), fixed: true, ..Besides::default() };
    t.update(look(vec![jacket.clone()]), looked(vec![]), &p, 0);
    assert!(t.doubting(), "he looks again, though nothing moves");
    let scene = t.update(look(vec![jacket]), looked(vec![]), &p, 1500);
    assert_eq!((names(&scene).len(), scene.sir, scene.reading.present, t.doubting()), (0, None, Some(false), false));

    // Someone the quick look misses is found by the detector of things.
    let mut t = Tracker::default();
    let scene = t.update(look(vec![]), looked(vec![thing(PERSON, Rect::from_min_size(pos2(300., 100.), vec2(200., 380.)))]), &p, 0);
    assert_eq!(scene.reading.present, Some(true));

    // The dark tells nothing, and typing tells that he is there.
    let dark = Look { size: SIZE, dark: true, ..Look::default() };
    assert_eq!(t.update(dark, still(), &p, 300).reading, Reading::default());
    let mut t = Tracker::default();
    assert_eq!(t.update(look(vec![]), Besides { typing: true, ..still() }, &p, 0).reading.present, Some(true));
    assert_eq!(t.update(look(vec![]), still(), &p, 400).reading.present, Some(false));
}

#[test]
fn room_camera_reads_from_the_shoulders_alone_whether_he_stands_at_his_desk() {
    let p = Profiles::default();
    let mut t = Tracker::default();
    let typing = || Besides { typing: true, ..still() };
    let mut at = 0;
    let mut stands = |person: Person, besides: Besides| {
        at += 400;
        let scene = t.update(look(vec![person]), besides, &p, at);
        (scene.reading.standing, scene.patience)
    };
    // Before he ever typed there is nothing to compare with.
    assert_eq!(stands(shoulders(someone(0.5, &[]), 0.62, 0.3), still()).0, None);
    // He types: that is how he sits.
    assert_eq!(stands(shoulders(someone(0.5, &[]), 0.62, 0.3), typing()).0, Some(false));
    // Leaning back he is smaller and nearer to the middle of the picture, and sits.
    assert_eq!(stands(shoulders(someone(0.5, &[]), 0.56, 0.15), still()), (Some(false), 7000));
    // Up from the chair; then so close that his head is above the picture.
    assert_eq!(stands(shoulders(someone(0.5, &[]), 0.36, 0.3), still()), (Some(true), 2000));
    let headless = Person { rect: Rect::from_min_max(pos2(300., 0.), pos2(700., 500.)), face: None, ..someone(0.5, &[]) };
    assert_eq!(stands(headless, still()).0, Some(true));
    // Half way up says neither.
    assert_eq!(stands(shoulders(someone(0.5, &[]), 0.5, 0.3), still()).0, None);
    // At the side of the picture he is on his way out: no long wait then.
    assert_eq!(stands(shoulders(someone(0.1, &[]), 0.62, 0.3), still()).1, 2000);
    // A camera that turned has no fixed heights.
    assert_eq!(stands(shoulders(someone(0.5, &[]), 0.62, 0.3), Besides::default()).0, None);
}

/// His face `low` of its own heights under where he holds it, `near` times as near to the camera.
fn sunk(low: f32, near: f32) -> Person {
    let (h, w) = (140. * near, 100. * near);
    let middle = SIZE.y / 2. - (0.4 - low) * h;
    let person = shoulders(someone(0.5, &[]), 0.62, 0.3);
    Person { face: Some(Rect::from_center_size(pos2(SIZE.x / 2., middle), vec2(w, h))), ..person }
}

#[test]
fn room_camera_tells_a_slouch_from_leaning_forward_and_learns_how_he_sits() {
    let p = Profiles::default();
    let mut t = Tracker::default();
    let mut now = 0;
    let mut sits = |low: f32, near: f32, besides: fn() -> Besides, looks: usize| {
        (0..looks).map(|_| {
            now += 500;
            t.update(look(vec![sunk(low, near)]), besides(), &p, now).reading.slouching
        }).last().flatten()
    };
    let typing = || Besides { typing: true, ..still() };
    // Nothing to go by before he has worked for a moment.
    assert_eq!(sits(0., 1., still, 2), None);
    // He begins hunched and sits up: from then on that is how he sits.
    assert_eq!(sits(0.4, 1., typing, 10), Some(false));
    assert_eq!(sits(0., 1., typing, 120), Some(false));
    // Nearer to the screen or farther away he holds himself as well as before.
    assert_eq!(sits(0., 1.3, typing, 4), Some(false));
    assert_eq!(sits(0., 0.8, still, 4), Some(false));
    // Lower by a little says nothing, by more he slouches, wherever he sits.
    assert_eq!(sits(0.25, 1., typing, 4), None);
    assert_eq!(sits(0.45, 1., typing, 4), Some(true));
    assert_eq!(sits(0.45, 1.2, still, 4), Some(true));
    // He says that he sits upright: so be it.
    assert_eq!(sits(0.45, 1., || Besides { upright: true, ..still() }, 1), Some(false));
    assert_eq!(sits(0.45, 1., typing, 3), Some(false));
    // An hour's work so, and it is his way to sit.
    assert_eq!(sits(0., 1., typing, 120), Some(false));
    assert_eq!(sits(0.45, 1., typing, 7200), Some(false));
}

#[test]
fn room_camera_a_slouch_is_told_after_a_while_and_not_again_at_once() {
    let mut edges = events::Edges::default();
    let mut told = Vec::new();
    let mut sits = |from: u64, to: u64, slouching: Option<bool>| {
        for now in (from..to).step_by(1000) {
            told.extend(edges.update(now, Reading { slouching, ..SEATED }, 4000).into_iter().map(|event| (now, event)));
        }
    };
    sits(0, 10_000, Some(false));
    // He looks at the keys for ten seconds.
    sits(10_000, 20_000, Some(true));
    sits(20_000, 30_000, Some(false));
    // Then he sinks, for ten minutes; sits up; and sinks once more.
    sits(30_000, 630_000, Some(true));
    sits(630_000, 640_000, Some(false));
    sits(640_000, 1_000_000, Some(true));
    // Just before he is told again he gets up: his face is out of sight, and he hears nothing.
    sits(1_000_000, 1_247_000, Some(false));
    sits(1_247_000, 1_268_000, Some(true));
    sits(1_268_000, 1_275_000, None);
    assert_eq!(told, [(52_000, Event::Slouch), (352_000, Event::Slouch), (662_000, Event::Slouch), (962_000, Event::Slouch)]);
}

#[test]
fn room_camera_a_visitor_is_told_once() {
    let mut guests = Guests::default();
    assert!(!guests.update(0, true) && !guests.update(600, true), "a glimpse is no visitor");
    assert!(!guests.update(5000, false));
    let told: Vec<u64> = (0..20).map(|i| 6000 + i * 500).filter(|now| guests.update(*now, true)).collect();
    assert_eq!(told, [7500]);
    // He walks out of view for a while and comes back: the same visit. After a minute, a new one.
    assert!(!guests.update(30_000, false));
    assert!((0..10).all(|i| !guests.update(31_000 + i * 500, true)));
    assert!(!guests.update(100_000, false));
    assert_eq!((0..10).filter(|i| guests.update(101_000 + i * 500, true)).count(), 1);
}

// ---------------------------------------------------------------------------- what happens ----

const SEATED: Reading = Reading { present: Some(true), standing: Some(false), wearing: Some(true), slouching: None };
const EMPTY: Reading = Reading { present: Some(false), standing: None, wearing: None, slouching: None };

#[tokio::test]
async fn room_camera_departure_can_select_a_protocol_by_the_last_headset_reading() {
    let protocol = conditions::protocol_of("Whenever I leave the room, only if my headset is off, pause the music, turn off the desk lamp").unwrap();
    for wearing in [Some(false), Some(true), None] {
        let (ordinary, selected) = conditions::due(None, vec!["fallback".into()], vec![protocol.clone()], Reading { wearing, ..EMPTY }).await;
        assert_eq!(ordinary.is_empty(), wearing == Some(false));
        assert_eq!(selected.len(), usize::from(wearing == Some(false)));
    }
}

#[test]
fn room_camera_two_views_make_one_reading() {
    let scene = |reading| Scene { reading, ..Scene::default() };
    let unknown = Reading::default();
    assert_eq!(Scene::combine(&scene(unknown), &scene(EMPTY)).present, None);
    assert_eq!(Scene::combine(&scene(EMPTY), &scene(EMPTY)).present, Some(false));
    assert_eq!(Scene::combine(&scene(EMPTY), &scene(SEATED)), SEATED);
    // The webcam reads him better; the room fills in what it cannot see.
    let room = Reading { standing: Some(true), ..SEATED };
    assert_eq!(Scene::combine(&scene(room), &scene(Reading { standing: None, ..SEATED })).standing, Some(true));
}

#[test]
fn room_camera_a_pan_keeps_the_front_view_but_cannot_trigger_departure() {
    let mut live = Live::new();
    for now in [0, 300, 600] {
        live.scenes[FRONT] = Scene { at: Some(now), reading: SEATED, ..Scene::default() };
        assert!(live.events(FRONT, true, now).is_empty());
    }
    live.aim(8, 0, 700);
    for now in [750, 1050, 1350] {
        live.scenes[FRONT].reading.standing = Some(true);
        live.scenes[FRONT].at = Some(now);
        assert!(live.events(ROOM, true, now).is_empty());
        assert_eq!(live.events(FRONT, true, now), if now == 1350 { vec![Event::Stand] } else { vec![] });
    }
    assert_eq!(live.news.front().map(|(_, line)| line.as_str()), Some("You stood up."));
    // While the camera in the room turns, an empty front view tells no departure.
    for now in (1400..7500).step_by(400) {
        live.aim(8, 0, now);
        live.scenes = std::array::from_fn(|_| Scene { at: Some(now), reading: EMPTY, patience: 2000, ..Scene::default() });
        assert!(live.events(FRONT, true, now).is_empty(), "at {now}");
    }
}

#[test]
fn room_camera_a_camera_that_follows_him_to_the_door_sees_him_leave_and_come_back() {
    let mut live = Live::new();
    let mut told = Vec::new();
    let mut see = |from: u64, to: u64, reading: Reading, turns: bool| {
        for now in (from..to).step_by(400) {
            if turns {
                live.aim(8, 0, now);
            }
            live.scenes[ROOM] = Scene { at: Some(now), reading, patience: 2000, ..Scene::default() };
            told.extend(live.events(ROOM, false, now).into_iter().map(|event| (now, event)));
        }
    };
    see(0, 4000, SEATED, false);
    // It turns after him for six seconds, and once more as he is out of the door.
    see(4000, 10_000, SEATED, true);
    see(10_000, 11_000, EMPTY, true);
    see(11_200, 30_000, EMPTY, false);
    // Back in at the side: it turns to him at once.
    see(30_000, 33_000, SEATED, true);
    assert_eq!(told.iter().map(|(_, event)| *event).collect::<Vec<_>>(), [Event::Leave(Some(true)), Event::Return], "{told:?}");
}

#[test]
fn room_camera_one_webcam_alone_sees_him_leave_and_come_back() {
    let mut live = Live::new();
    let mut told = Vec::new();
    let mut see = |from: u64, to: u64, reading: Reading, patience: u64| {
        for now in (from..to).step_by(500) {
            live.scenes[FRONT] = Scene { at: Some(now), reading, patience, ..Scene::default() };
            told.extend(live.events(FRONT, false, now).into_iter().map(|event| (now, event)));
        }
        live.here.is_some()
    };
    assert!(see(0, 10_000, SEATED, 7000));
    // He bends down for five seconds: gone from the middle of the picture is not gone.
    see(10_000, 15_000, EMPTY, 7000);
    assert!(see(15_000, 20_000, SEATED, 7000));
    // He walks out at the side.
    assert!(!see(20_000, 40_000, EMPTY, 2000));
    assert!(see(40_000, 45_000, SEATED, 7000));
    assert_eq!(told, [(22_000, Event::Leave(Some(true))), (40_500, Event::Return)]);
}

#[test]
fn room_camera_requires_stable_transitions_and_never_acts_on_start_or_a_glimpse() {
    let mut edges = events::Edges::default();
    let standing = Reading { standing: Some(true), ..SEATED };
    let mut step = |at, reading| edges.update(at, reading, 4000);
    for time in [0, 300, 600] {
        assert!(step(time, SEATED).is_empty());
    }
    assert!(step(800, standing).is_empty());
    assert!(step(1000, SEATED).is_empty());
    for (i, (reading, event)) in
        [(standing, Event::Stand), (SEATED, Event::Sit), (Reading { wearing: Some(false), ..SEATED }, Event::TakeOff), (SEATED, Event::PutOn)].into_iter().enumerate()
    {
        let t = 1200 + i as u64 * 1000;
        assert!(step(t, reading).is_empty());
        assert!(step(t + 300, reading).is_empty());
        assert_eq!(step(t + 600, reading), [event]);
        assert!(step(t + 850, reading).is_empty());
    }
}

#[test]
fn room_camera_departure_requires_clear_valid_views_and_fresh_headset_state() {
    for headset in [Some(false), Some(true), None] {
        let mut edges = events::Edges::default();
        for now in [0, 300, 600, 900] {
            assert!(edges.update(now, Reading { wearing: headset, ..SEATED }, 4000).is_empty());
        }
        for now in (1000..5000).step_by(500) {
            assert!(edges.update(now, EMPTY, 4000).is_empty());
            assert!(edges.leaving() && edges.pending());
        }
        assert_eq!(edges.update(5000, EMPTY, 4000), [Event::Leave(headset)]);
        assert!(edges.update(5800, EMPTY, 4000).is_empty());
        assert!(edges.update(6000, SEATED, 4000).is_empty());
        assert!(edges.update(6300, SEATED, 4000).is_empty());
        assert_eq!(edges.update(6600, SEATED, 4000), [Event::Return]);
    }
    // After a look into the dark he still knows who could leave.
    let mut edges = events::Edges::default();
    for now in [0, 300, 600, 900] {
        edges.update(now, SEATED, 4000);
    }
    assert!(edges.update(1300, Reading::default(), 4000).is_empty());
    assert_eq!((1500..8000).step_by(500).flat_map(|now| edges.update(now, EMPTY, 4000)).count(), 1);
    // The PC slept: what happened meanwhile is not told as news.
    let mut edges = events::Edges::default();
    for now in [0, 300, 600, 900] {
        edges.update(now, SEATED, 4000);
    }
    for now in (6000..12000).step_by(500) {
        assert!(edges.update(now, EMPTY, 4000).is_empty());
    }
    // He put the light out as he left: hours of dark later he comes back all the same.
    for now in (12_000..60_000).step_by(1000) {
        assert!(edges.update(now, Reading::default(), 4000).is_empty());
    }
    assert_eq!((60_000..63_000).step_by(300).flat_map(|now| edges.update(now, SEATED, 4000)).collect::<Vec<_>>(), [Event::Return]);
    // Another camera that sees him then says nothing about coming back.
    let mut edges = events::Edges::default();
    for now in (0..9000).step_by(300) {
        edges.update(now, EMPTY, 4000);
    }
    edges.interrupted(true);
    assert_eq!((9000..12_000).step_by(300).flat_map(|now| edges.update(now, SEATED, 4000)).count(), 0);
}

// ------------------------------------------------------------------------- what he answers ----

fn hand(up: [bool; 5]) -> Hand {
    let mut points = [pos2(500., 300.); 21];
    points[9] = pos2(500., 220.);
    Hand { points, scale: 80. / hands::PALM, up, gap: 1., second: 1., facing: true, ..Hand::default() }
}

fn view(marks: Vec<Mark>, reading: Reading) -> Preview {
    Preview {
        overview: false,
        views: [None, Some(View { image: None, marks, hands: Vec::new(), look: Default::default(), sir: None, status: "Live".into() })],
        highlight: None,
        photo: None,
        info: String::new(),
        mode: String::new(),
        reading,
        here_for: None,
        posture_for: None,
        guests: 0,
        always: true,
        hands_off: false,
        plays_on: false,
        in_games: false,
        doing: None,
        news: Vec::new(),
    }
}

fn desk_item(class: &'static str, x: f32, size: f32) -> Mark {
    Mark { class, label: class.into(), rect: Rect::from_center_size(pos2(x, 0.5), vec2(size, size)), id: 8, score: 0.81, hits: 2 }
}

/// 2026-12-27: beside Minecraft his hands had no say, and "deactivate game mode" was no order.
#[test]
fn his_hands_are_let_into_his_games_by_word() {
    let asks = |said: &str| crate::phrasings::route(&crate::wake::canon(said)).filter(|(tool, _)| *tool == TOOL).map(|(_, args)| args);
    for (said, on) in [
        ("Jay, deactivate game mode.", true),
        ("Turn off game mode", true),
        ("Game mode off", true),
        ("Schalte den Spielmodus aus", true),
        ("Turn on hand control in games.", true),
        ("Let my hands steer in games too", true),
        ("Handsteuerung auch im Spiel", true),
        ("I want to use my hands in Minecraft", true),
        ("Control games with my hands", true),
        ("Hand control in games off", false),
        ("Activate game mode", false),
        ("Turn off hand control in games", false),
        ("Don't read my hands while I'm gaming", false),
        ("Stop reading my hands while I play", false),
        ("I don't want to use my hands in games", false),
        ("Disable hand control for games", false),
        ("Switch off gestures while a game is running", false),
        ("Keep my hands out of games", false),
        ("Allow gestures in games", true),
        ("Gestures on while gaming", true),
        ("Let me control Minecraft with my hands", true),
        ("Ich will meine Hände im Spiel benutzen", true),
        ("Disable gestures while I play.", false),
        ("When I play, turn hand control off.", false),
        ("Turn hand control on when I play", true),
        ("Read my hands while I'm gaming", true),
    ] {
        assert_eq!(asks(said), Some(json!({"action": "gestures", "in_games": on})), "{said}");
    }
    for said in ["Is game mode on?", "My PC is in game mode", "What is game mode?", "Turn on game mode in Windows", "gaming mode"] {
        assert!(asks(said).is_none_or(|args| args["in_games"].is_null()), "{said}");
    }
    // What he asks, and what he complains of, switches nothing.
    // (A bare "no hand control in games" arrives without its "no": he tells how it stands, and asks.)
    for said in [
        "Can you see my hands in the game?", "Do you see my hands while I'm playing?", "You don't see my hands in game", "My gestures don't work in games", "Why don't you detect my hands while I play?", "Do my hands work in games?",
        "Can I use my hands in games?", "Is hand control on in games?", "No hand control in games", "Do you see my hands in Minecraft?", "Funktioniert die Handsteuerung in Spielen?",
        "Funktioniert die Handsteuerung auch im Spiel?", "Do my hands work in games too?", "Is hand control off in games?", "Ist die Handsteuerung im Spiel aus?", "Don't my gestures work in games?", "Can I control games with my hands?", "No gestures in games",
    ] {
        assert_eq!(asks(said), Some(json!({"action": "hand", "games": true})), "{said}");
    }
    for said in ["Do you detect my hands?", "Are you tracking my hand?", "Do my gestures work?", "My hands don't work", "Is hand control on?", "Are my hands being tracked?", "Erkennst du meine Hände?", "Werden meine Hände erkannt?", "Why are my hands not detected?", "My hands aren't detected", "My hand isn't being tracked", "The camera doesn't see my hand", "Warum funktionieren meine Hände nicht?"] {
        assert_eq!(asks(said), Some(json!({"action": "hand"})), "{said}");
    }
    // His own hands, and the game's.
    for said in ["Why do my hands hurt after work?", "Why are my hands so cold at work?", "Will this paint come off my hands?", "Do I need to put cream on my hands?", "Why can't I see my hand in Minecraft?", "I can't find my hand cream"] {
        assert!(asks(said).is_none(), "{said}");
    }
    for said in ["Is there a list of gestures?", "Are there any gestures?", "What gestures do you know?", "Do you know any gestures?"] {
        assert_eq!(asks(said), Some(json!({"action": "gesture_list"})), "{said}");
    }
    assert!(asks("Do you see what's in my hand?").is_some_and(|args| args["action"] == "holding"));
    for said in ["Start detecting my hands", "Read my hands", "Jay, track my hands"] {
        assert_eq!(asks(said), Some(json!({"action": "gestures", "on": true})), "{said}");
    }
    // His own question leads there with a yes.
    let offer = crate::intents::offered_action("Minecraft is in front, Sir, and there your hands have no say. Shall I turn on hand control in games?");
    assert_eq!(offer, Some((TOOL, json!({"action": "gestures", "in_games": true}))));
}

#[test]
fn room_camera_says_who_and_what_it_sees() {
    let named = |label: &str| Mark { label: label.into(), ..desk_item(PERSON, 0.5, 0.4) };
    let said = |marks, reading| people(&view(marks, reading));
    assert_eq!(said(vec![named(ME)], SEATED), "I see you, sitting, with your headset on. Nobody else is here.");
    let bare = Reading { present: Some(true), ..Reading::default() };
    assert_eq!(said(vec![named(ME), named("max")], bare), "I see you. You're not alone: I also see Max.");
    assert_eq!(said(vec![named(ME), named("person 3"), named("person 4")], bare), "I see you. You're not alone: I also see 2 other people.");
    assert_eq!(said(vec![named("person 3")], EMPTY), "I can't see you, but I see someone I don't know.");
    assert_eq!(said(vec![], EMPTY), "I can't see anyone right now.");
    assert_eq!(said(vec![named(ME)], Reading::default()), "I see you. Nobody else is here.", "he sits as still as a photo");
    let desk = vec![named(ME), desk_item("keyboard", 0.4, 0.2), desk_item("cup", 0.6, 0.1), desk_item("cup", 0.7, 0.1), desk_item("headphones", 0.5, 0.1), Mark { score: 0.31, ..desk_item("banana", 0.1, 0.1) }];
    assert_eq!(describe(&view(desk, bare)), "I see you. Nobody else is here. Around: a keyboard, 2 cups and headphones.");
    assert_eq!(["cup", "apple", "glasses", "ukulele", "glass"].map(a), ["a cup", "an apple", "glasses", "a ukulele", "a glass"]);
}

#[test]
fn room_camera_counts_the_fingers_most_looks_agree_on() {
    assert_eq!(agreed(&[3, 3, 2, 3, 4]), Some(3));
    assert_eq!(agreed(&[2, 3]), Some(3), "undecided: the finger he saw counts");
    assert_eq!(agreed(&[0, 0, 1, 0]), Some(0));
    assert_eq!(agreed(&[]), None);
    // A hand that hangs down or lies on the desk is not held up.
    let size = vec2(1000., 500.);
    let up = hand([false, true, true, false, false]);
    assert!(shown(&up, size) && up.fingers() == 2);
    let mut hangs = up.clone();
    hangs.points[9] = pos2(500., 380.);
    assert!(!shown(&hangs, size));
    let mut low = up;
    for p in &mut low.points {
        p.y += 260.;
    }
    assert!(!shown(&low, size));
}

#[test]
fn room_camera_names_the_thing_and_not_the_sentence_about_it() {
    for (answer, thing) in [
        ("a blue coffee mug", Some("a blue coffee mug")),
        ("A blue coffee mug.", Some("a blue coffee mug")),
        ("The person is holding a black pen.", Some("a black pen")),
        ("Smartphone", Some("a smartphone")),
        ("Nintendo Switch", Some("a Nintendo Switch")),
        ("iPhone", Some("an iPhone")),
        ("A pair of Sony headphones", Some("a pair of Sony headphones")),
        ("Holding up a black pen", Some("a black pen")),
        ("orange", Some("an orange")),
        ("scissors", Some("scissors")),
        ("Nothing.", None),
        ("nothing", None),
        ("The hand is empty.", None),
        ("The person is not holding anything.", None),
        ("", None),
    ] {
        assert_eq!(plain(answer).as_deref(), thing, "{answer}");
    }
    // The detector's word, when the model with eyes has none: the thing at the hand.
    let part = Rect::from_min_size(pos2(400., 100.), vec2(400., 400.));
    let thing = |name, x: f32, y: f32, size: f32, score| Thing { name, rect: Rect::from_center_size(pos2(x, y), vec2(size, size)), score };
    let held = |things: &[Thing]| super::held(things, part, true).map(|t| t.name);
    assert_eq!(held(&[thing("cup", 610., 290., 90., 0.7), thing("watch", 600., 300., 40., 0.9), thing(PERSON, 600., 300., 390., 0.95)]), Some("cup"));
    assert_eq!(held(&[thing("cup", 790., 490., 90., 0.9)]), None, "far from the hand");
    assert_eq!(held(&[]), None);
}

// ---------------------------------------------------------------------- the camera's motor ----

#[test]
fn room_camera_follow_centres_only_the_selected_track_and_limits_an_unsuccessful_search() {
    let mut data = Live::new();
    let mark = |name: &str, x| Mark { label: name.into(), class: PERSON, rect: Rect::from_center_size(pos2(x, 0.5), vec2(0.14, 0.26)), id: 1, score: 0.9, hits: 3 };
    data.scenes[ROOM].marks = vec![mark("max", 0.9), mark("me", 0.5)];
    data.scenes[ROOM].at = Some(0);
    data.steer(ROOM, 0);
    assert!(data.take_move().is_none());
    data.mode = Mode::Follow("max".into());
    data.steer(ROOM, 0);
    let step = data.take_move().unwrap();
    assert!(step.pan > 0 && step.tilt == 0);
    data.cancel_moves();
    assert!(step.cancel.is_cancelled());
    data.moved(Ok(()), 20);
    data.steer(ROOM, 100);
    assert!(data.take_move().is_none());
    data.steer(ROOM, 3000);
    assert!(data.take_move().is_none(), "no steering from a stale frame");
    data.mode = Mode::Find("bottle".into(), 0);
    for i in 2..11 {
        let now = i * 1100;
        data.scenes[ROOM].at = Some(now);
        assert!(data.steer(ROOM, now).is_none());
        assert!(data.take_move().is_some());
        data.moved(Ok(()), now);
    }
    data.scenes[ROOM].at = Some(12500);
    assert!(data.steer(ROOM, 12500).unwrap().contains("couldn't find"));
    assert!(matches!(data.mode, Mode::Manual));
    assert!(data.take_move().is_none());
}

#[test]
fn room_camera_a_webcam_without_a_motor_goes_on_watching_in_peace() {
    let mut data = Live::new();
    data.scenes[FRONT] = Scene { at: Some(0), marks: vec![Mark { label: ME.into(), ..desk_item(PERSON, 0.9, 0.2) }], ..Scene::default() };
    data.steer(FRONT, 0);
    assert!(data.take_move().is_some(), "the first try finds out");
    data.moved(Err("no motor".into()), 10);
    assert!(data.blocked && data.info != "no motor", "following Sir was his own idea");
    data.scenes[FRONT].at = Some(2000);
    data.steer(FRONT, 2000);
    assert!(data.take_move().is_none());
}

// ----------------------------------------------------------------------------- the things ----

#[test]
fn room_object_best_fresh_view_changes_only_for_a_better_picture_and_never_aims_from_the_other_camera() {
    let mut live = Live::new();
    live.mode = Mode::Follow("mouse".into());
    for (i, view) in live.scenes.iter_mut().enumerate() {
        view.at = Some(0);
        view.marks.push(desk_item("mouse", 0.75, if i == FRONT { 0.21 } else { 0.06 }));
    }
    let (line, alert) = live.objects.locate(&live.scenes, "mouse", 5);
    assert!(alert && line.contains("front camera") && line.contains("right"));
    live.steer(ROOM, 6);
    assert!(live.take_move().is_none());
    live.scenes[ROOM].marks[0].rect = desk_item("mouse", 0.75, 0.23).rect;
    assert!(!live.objects.locate(&live.scenes, "mouse", 66).1);
    assert_eq!(live.objects.selected, Some(FRONT));
    live.scenes[FRONT].marks[0].rect = desk_item("mouse", 0.10, 0.20).rect;
    live.objects.locate(&live.scenes, "mouse", 150);
    assert_eq!(live.objects.selected, Some(ROOM));
    live.steer(ROOM, 150);
    assert!(live.take_move().unwrap().pan > 0);
    live.moved(Err("Fixed webcam".into()), 160);
    assert!(matches!(live.mode, Mode::Show(_)));
    assert!(live.objects.locate(&live.scenes, "mouse", 2600).0.contains("lost sight"));
    assert_eq!(live.objects.selected, None);
    live.objects.reset();
    live.scenes[ROOM].at = Some(2700);
    live.scenes[ROOM].marks.push(desk_item("mouse", 0.35, 0.12));
    let (line, alert) = live.objects.locate(&live.scenes, "mouse", 2700);
    assert!(!alert && line.contains("2 possible"));
}

#[test]
fn room_object_vault_keeps_one_confirmed_place_and_time_without_faces_pictures_or_stale_boxes() {
    let vault = Vault::in_memory();
    let mut book = objects::Objects::load(&vault);
    let mut views = [Scene::default(), Scene::default()];
    views[ROOM].at = Some(100);
    views[ROOM].marks = vec![
        desk_item("mouse", 0.71, 0.1),
        desk_item("keyboard", 0.45, 0.38),
        desk_item(PERSON, 0.1, 0.1),
        desk_item("cup", 0.35, 0.1),
        desk_item("cup", 0.15, 0.1),
        Mark { hits: 1, ..desk_item("bottle", 0.81, 0.1) },
        Mark { score: 0.32, ..desk_item("laptop", 0.18, 0.1) },
    ];
    // (Only a look that looked for things says where they are.)
    book.remember(&views, ROOM, 100, 1_700_000_000);
    assert!(book.unsaved(200, true).is_none());
    views[ROOM].fresh_things = true;
    book.remember(&views, ROOM, 100, 1_700_000_000);
    assert!(book.unsaved(100, false).is_none(), "written down every two minutes only");
    let places = book.unsaved(200, true).unwrap();
    objects::keep(&vault, &places).unwrap();
    assert!(book.unsaved(300, true).is_none(), "nothing new");
    let saved: Value = serde_json::from_str(&vault.secret(TOOL, "last_objects").unwrap()).unwrap();
    assert_eq!(saved.as_object().unwrap().len(), 2, "{saved}");
    assert_eq!(saved["mouse"], json!({"camera":ROOM, "where_in_view":"right of the keyboard", "time":1_700_000_000}));
    let mut reloaded = objects::Objects::load(&vault);
    assert!(reloaded.recall("mouse").contains("last saw the mouse on the room camera"));
    assert_eq!(reloaded.selected, None);
    views[ROOM].marks[0] = desk_item("mouse", 0.25, 0.10);
    reloaded.remember(&views, ROOM, 3000, 1_700_000_002);
    assert!(reloaded.locate(&views, "mouse", 3000).0.contains("right of the keyboard"));
    assert_eq!(reloaded.selected, None);
    reloaded.clear(&vault);
    assert!(objects::Objects::load(&vault).recall("mouse").contains("no confirmed"));
}

#[test]
fn room_object_motion_refines_position_until_occlusion() {
    use eframe::egui::Color32;
    let mut scene = Scene::default();
    let mut m = desk_item("mouse", 0.25, 0.15);
    scene.marks.push(m.clone());
    let blank = ColorImage::new([400, 200], Color32::BLACK);
    let frame = |x: usize| {
        let mut f = blank.clone();
        for y in 85..115 {
            for dx in 0..60 {
                f[(dx + x, y)] = Color32::from_gray(if (dx / 8 + y / 8) % 2 == 0 { 180 } else { 248 });
            }
        }
        f
    };
    let signature = objects::Motion::from(&frame(70), &scene, "mouse").unwrap();
    assert!(signature.follow(&frame(94), &mut m));
    assert!((m.rect.center().x - 0.31).abs() < 0.015, "{:?}", m.rect);
    assert!(!signature.follow(&blank, &mut m));
    scene.marks.push(m);
    assert!(objects::Motion::from(&frame(94), &scene, "mouse").is_none());
}

#[test]
fn room_camera_every_kind_of_thing_has_one_name_and_everyday_words_mean_it() {
    for (word, name) in [("cell phone", "phone"), ("handy", "phone"), ("headset", "headphones"), ("maus", "mouse"), ("tasse", "cup"), ("bottle", "bottle"), ("fernbedienung", "remote")] {
        assert_eq!(vision::thing(word), Some(name), "{word}");
    }
    assert_eq!(vision::thing("driver"), None);
    for name in objects::WORN.iter().chain(&objects::ABOUT).chain(&objects::PICTURES).chain(&["headphones", "earphones", "mirror"]) {
        assert_eq!(vision::thing(name), Some(*name), "{name} is no name of the detector's");
    }
}

#[test]
fn room_camera_calms_a_picture_full_of_grain_in_the_evening_only() {
    use eframe::egui::Color32;
    let striped = |light: u8| {
        let mut image = ColorImage::new([40, 30], Color32::BLACK);
        image.pixels.iter_mut().enumerate().for_each(|(i, p)| *p = Color32::from_gray(light + if i % 2 == 0 { 9 } else { 0 }));
        image
    };
    let unrest = |image: &ColorImage| image.pixels[15 * 40 + 1..16 * 40 - 1].windows(2).map(|p| p[0].r().abs_diff(p[1].r())).max().unwrap();
    let (evening, day) = (striped(30), striped(120));
    let calm = vision::calm(&evening);
    assert_eq!((unrest(&evening), calm.size), (9, [40, 30]));
    assert!(unrest(&calm) <= 3 && calm.pixels.iter().all(|p| (30..=39).contains(&p.r())));
    assert!(matches!(vision::calm(&day), std::borrow::Cow::Borrowed(_)));
}

// ------------------------------------------------------------------------- his real models ----

/// What his models see in a picture, as the window shows it. (The pictures are public ones, and
/// none is in the repository.)
pub(crate) fn seen_in(models: &Path, picture: &Path) -> Preview {
    let mut engine = vision::Engine::load(models).unwrap();
    let image = image::open(picture).unwrap().into_rgb8();
    let image = ColorImage::from_rgb([image.width() as usize, image.height() as usize], &image);
    let whole = Rect::from_min_size(Pos2::ZERO, vec2(image.width() as f32, image.height() as f32));
    let (mut found, mut tracker, mut scene) = (vision::Found::default(), Tracker::default(), Scene::default());
    let things = engine.things(&image, whole, vision::WIDE).unwrap();
    for now in [0, 400, 800] {
        let look = engine.look(&image, Want { names: true, hands: Hands::All }, &mut found).unwrap();
        scene = tracker.update(look, Besides { things: (now > 0).then(|| things.clone()), typing: now == 0, ..still() }, &Profiles::default(), now);
    }
    if let Some(person) = scene.person() {
        scene.reading.wearing = engine.things(&image, person.head(), vision::HEAD).unwrap().iter().any(|t| t.name == "headphones" && t.score > 0.4).then_some(true);
    }
    let fingers: Vec<usize> = scene.look.hands.iter().map(Hand::fingers).collect();
    let view = View { image: Some(Arc::new(image)), marks: scene.marks, hands: scene.look.hands.clone(), look: scene.look, sir: scene.sir, status: "Live".into() };
    let seen = Preview { views: [None, Some(view)], guests: scene.guests, mode: "Watching you".into(), ..self::view(Vec::new(), scene.reading) };
    // (What he would ask his picture model about, and what the detector finds in it.)
    let v = seen.views[FRONT].as_ref().unwrap();
    let hand = v.hands.iter().filter(|h| shown(h, v.look.size)).max_by(|a, b| a.long().total_cmp(&b.long())).map(about);
    let part = hand.or_else(|| v.look.people.first().map(|p| p.rect.expand2(p.rect.size() * 0.15))).unwrap_or(whole).intersect(whole);
    println!("{}: fingers {fingers:?}; {} {:.0} {:.0} {:.0} {:.0}, {:?}. {}", picture.file_stem().unwrap().to_string_lossy(), if hand.is_some() { "hand" } else { "person" }, part.left(), part.top(), part.width(), part.height(), held(&things, part, hand.is_some()).map(|t| (t.name, t.score)), describe(&seen));
    seen
}

/// The finer finder comes along beside the watching and takes over (`JAI_VISION`: the models with
/// its file; `JAI_PICTURES`: public pictures).
#[test]
#[ignore = "needs his real models and pictures"]
fn room_camera_the_finer_finder_takes_over() {
    let folder = |key: &str| std::path::PathBuf::from(std::env::var(key).unwrap());
    let mut engine = vision::Engine::load(&folder("JAI_VISION")).unwrap();
    let pictures: Vec<_> = std::fs::read_dir(folder("JAI_PICTURES")).unwrap().flatten().map(|file| (file.file_name(), image::open(file.path()).unwrap().into_rgb8())).collect();
    let mut looks = || {
        let began = Instant::now();
        let seen: Vec<Vec<String>> = pictures
            .iter()
            .map(|(_, picture)| {
                let image = ColorImage::from_rgb([picture.width() as usize, picture.height() as usize], picture);
                let whole = Rect::from_min_size(Pos2::ZERO, vec2(image.width() as f32, image.height() as f32));
                engine.things(&image, whole, vision::WIDE).unwrap().iter().map(|thing| format!("{} {:.2}", thing.name, thing.score)).collect()
            })
            .collect();
        (seen, began.elapsed() / pictures.len() as u32)
    };
    let (before, quick) = looks();
    std::thread::sleep(Duration::from_secs(5));
    let (after, fine) = looks();
    for ((name, _), (before, after)) in pictures.iter().zip(before.iter().zip(&after)) {
        println!("{}\n  before: {}\n  after:  {}", name.to_string_lossy(), before.join(", "), after.join(", "));
    }
    let all = |seen: &[Vec<String>]| seen.iter().map(Vec::len).sum::<usize>();
    println!("{} things in {quick:?} a picture, then {} in {fine:?}", all(&before), all(&after));
    assert!(before != after, "it has not taken over");
}
