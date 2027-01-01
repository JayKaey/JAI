//! The music of this device, his Spotify above all: J.A.I. presses the keys of whatever plays, as headphones do, and hands Spotify what it is
//! to play. No line is needed for either, nor anything of Spotify's own for other apps. Of another app the phone says only whether it
//! sounds: so he listens what came of an order, and says that.

/// The last word about a thing that played without internet: it lies on the device itself (`phone_link`, on the other side, looks for it).
pub const WITHOUT_INTERNET: &str = "(without internet)";

/// The links that start it in Spotify, the likeliest first (they stand in Spotify's own table of them): the thing itself, and the playlist
/// a song is to play in.
pub fn links(uri: &str, list: &str) -> Vec<String> {
    let id = uri.rsplit(':').next().unwrap_or("");
    match uri.split(':').nth(1).filter(|_| uri.starts_with("spotify:") && !id.is_empty()) {
        Some("track") if list.starts_with("spotify:playlist:") => vec![format!("{list}:play:{id}"), format!("{uri}?context={list}"), uri.to_string()],
        Some("track") => vec![uri.to_string(), format!("{uri}:play")],
        Some("playlist" | "album" | "artist") => vec![format!("{uri}:play"), format!("{uri}?autoplay=1")],
        _ => Vec::new(),
    }
}

/// What is kept of such links: which of them started something the last time, or is the next to be tried ("listed 1").
pub fn kept_as(uri: &str, list: &str) -> String {
    let what = uri.split(':').nth(1).unwrap_or("");
    format!("spotify {}", if what == "track" && !list.is_empty() { "listed" } else { what })
}

#[cfg(target_os = "ios")]
pub use here::{does, touched, way_is};

#[cfg(target_os = "ios")]
mod here {
    use super::{kept_as, links, WITHOUT_INTERNET};
    use crate::app::{ask_main, in_front, mtm, on_main, Drawer};
    use crate::hub::Done;
    use crate::line::Keeper;
    use crate::sound::others_play;
    use objc2_foundation::{NSDictionary, NSString, NSURL};
    use objc2_media_player::{MPMediaItemPropertyArtist, MPMediaItemPropertyTitle, MPMediaPlayback, MPMediaPropertyPredicate, MPMediaPredicateComparison, MPMediaQuery, MPMusicPlayerController};
    use objc2_ui_kit::{UIApplication, UIBackgroundTaskIdentifier};
    use std::ffi::{c_void, CStr};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    const PLAY: u32 = 0;
    const PAUSE: u32 = 1;
    const NEXT: u32 = 4;
    const PREVIOUS: u32 = 5;
    const LIKE: u32 = 0x6a;

    static ONLINE: AtomicBool = AtomicBool::new(true);

    /// Whether the device has a way into any network.
    pub fn way_is(there: bool) {
        ONLINE.store(there, Ordering::Release);
    }

    fn online() -> bool {
        ONLINE.load(Ordering::Acquire)
    }

    /// A function of Apple's for what plays, which it keeps to itself. (Gone one day, the phone's own music player is asked instead.)
    fn apples(name: &CStr) -> *mut c_void {
        // SAFETY: a library of the phone's own, which stays loaded, and a name looked up in it.
        unsafe {
            let library = libc::dlopen(c"/System/Library/PrivateFrameworks/MediaRemote.framework/MediaRemote".as_ptr(), libc::RTLD_LAZY);
            if library.is_null() { library } else { libc::dlsym(library, name.as_ptr()) }
        }
    }

    /// Presses a key of whatever plays on the phone.
    fn press(key: u32) -> bool {
        type Send = unsafe extern "C" fn(u32, *const c_void) -> bool;
        let send = apples(c"MRMediaRemoteSendCommand");
        // SAFETY: that function with the arguments it has had for years.
        !send.is_null() && unsafe { std::mem::transmute::<*mut c_void, Send>(send)(key, std::ptr::null()) }
    }

    /// In their own order (1), or mixed (3).
    fn order(mode: i32) -> bool {
        type Set = unsafe extern "C" fn(i32);
        let set = apples(c"MRMediaRemoteSetShuffleMode");
        if !set.is_null() {
            // SAFETY: as above.
            unsafe { std::mem::transmute::<*mut c_void, Set>(set)(mode) };
        }
        !set.is_null()
    }

    fn until(is: impl Fn() -> bool, ms: u64) -> bool {
        let end = Instant::now() + Duration::from_millis(ms);
        while !is() {
            if Instant::now() > end {
                return false;
            }
            std::thread::sleep(Duration::from_millis(60));
        }
        true
    }

    fn silent() -> bool {
        !others_play()
    }

    /// The app lives on for a moment after another one came to the front.
    struct Stays(UIBackgroundTaskIdentifier);

    impl Stays {
        fn on() -> Option<Self> {
            // SAFETY: the name alone: where Apple ends it earlier, the app rests, and that is all.
            ask_main(|| UIApplication::sharedApplication(mtm()).beginBackgroundTaskWithName_expirationHandler(Some(&NSString::from_str("music")), None)).map(Self)
        }
    }

    impl Drop for Stays {
        fn drop(&mut self) {
            let of = self.0;
            on_main(move || UIApplication::sharedApplication(mtm()).endBackgroundTask(of));
        }
    }

    fn has_spotify() -> bool {
        ask_main(|| NSURL::URLWithString(&NSString::from_str("spotify:")).is_some_and(|url| UIApplication::sharedApplication(mtm()).canOpenURL(&url))).unwrap_or(false)
    }

    /// Opens a link in Spotify. (Only from the front: behind another app the phone lets nobody do that.)
    fn opens(link: &str) -> bool {
        let link = link.to_string();
        ask_main(move || {
            let (app, url) = (UIApplication::sharedApplication(mtm()), NSURL::URLWithString(&NSString::from_str(&link)));
            let Some(url) = url.filter(|url| in_front() && app.canOpenURL(url)) else { return false };
            // SAFETY: a link the phone said it can open.
            unsafe { app.openURL_options_completionHandler(&url, &NSDictionary::new(), None) };
            true
        })
        .unwrap_or(false)
    }

    /// A notification that holds something to play (`plays`) was touched: the app comes to the front, and hands it to Spotify.
    pub fn touched(holds: &str) {
        let mut parts = holds.splitn(5, ' ').map(String::from);
        if let (Some("play"), Some(mixed), Some(uri), Some(list), Some(query)) = (parts.next().as_deref(), parts.next(), parts.next(), parts.next(), parts.next()) {
            let _ = std::thread::Builder::new().name("music".into()).stack_size(512 * 1024).spawn(move || {
                until(|| ask_main(in_front) == Some(true), 4000);
                does("play".into(), query, uri, list, mixed == "true", Box::new(|_, _| {}));
            });
        }
    }

    /// Carries the order out and says how it went, on a thread of its own: it listens whether anything sounds.
    pub fn does(cmd: String, query: String, uri: String, list: String, mixed: bool, done: Done) {
        let _ = std::thread::Builder::new().name("music".into()).stack_size(512 * 1024).spawn(move || {
            let _stays = Stays::on();
            let (ok, says) = match cmd.as_str() {
                "pause" => pauses(),
                "toggle" if others_play() => pauses(),
                "play" if !uri.is_empty() || !query.is_empty() => plays(&query, &uri, &list, mixed),
                "play" | "toggle" => goes_on(),
                "shuffle" => (order(3), "I told Spotify to shuffle.".into()),
                "reshuffle" => mixes_anew(),
                "in_order" => (order(1), "I told Spotify to play them in their own order.".into()),
                "like" => (press(LIKE), "I asked the player to like it.".into()),
                "next" => skips(NEXT, "The next one."),
                _ => skips(PREVIOUS, "The one before."),
            };
            done(ok, says);
        });
    }

    fn pauses() -> (bool, String) {
        // (The PC's sound is this app's own, and no other app's.)
        let own = crate::app::hears_the_pc() && crate::app::holds(Some(true));
        if silent() && own {
            return (true, "Paused.".into());
        }
        if silent() {
            press(PAUSE);
            return (true, "Nothing plays here.".into());
        }
        if !press(PAUSE) {
            let _ = ask_main(|| unsafe { MPMusicPlayerController::systemMusicPlayer().pause() });
        }
        // (A player that doesn't listen falls silent where its sound is taken from it.)
        if until(silent, 1500) || crate::app::takes_the_sound() && until(silent, 1500) { (true, "Paused.".into()) } else { (false, "It plays on: the player didn't listen to me.".into()) }
    }

    fn goes_on() -> (bool, String) {
        if crate::app::hears_the_pc() {
            crate::app::holds(Some(false));
            return (true, "On it goes.".into());
        }
        if others_play() {
            return (true, "It plays already.".into());
        }
        if !press(PLAY) {
            let _ = ask_main(|| unsafe { MPMusicPlayerController::systemMusicPlayer().play() });
        }
        // (One that sleeps is woken by the key, which takes it a moment.)
        if until(others_play, 3500) {
            return (true, "On it goes.".into());
        }
        if !has_spotify() {
            return (false, "Nothing here wants to go on.".into());
        }
        // (Spotify sleeps too deep for that after a while: in front it wakes up, and takes the key.)
        if !opens("spotify:") {
            return (false, "Spotify sleeps: once it has been opened, I can start it again.".into());
        }
        std::thread::sleep(Duration::from_millis(1400));
        press(PLAY);
        if until(others_play, 4000) { (true, "On it goes.".into()) } else { (false, "Spotify is open, but it doesn't start by itself: one touch on play there.".into()) }
    }

    fn skips(key: u32, says: &str) -> (bool, String) {
        press(key);
        // (Where the PC's sound plays here, its key on the lock screen took that, and the PC skips.)
        if crate::app::hears_the_pc() || until(others_play, 2000) { (true, says.into()) } else { (false, "Nothing plays here.".into()) }
    }

    /// Off and on: the rest comes in a new order, and the next song out of it.
    fn mixes_anew() -> (bool, String) {
        let did = order(1) && order(3);
        if others_play() {
            press(NEXT);
        }
        (did, "I told Spotify to shuffle anew.".into())
    }

    /// Behind another app the phone lets nobody open Spotify: what is to play stands on the screen, for one touch (`touched`).
    fn asks_for_a_touch(query: &str, uri: &str, list: &str, mixed: bool) -> (bool, String) {
        let (to, from) = std::sync::mpsc::channel();
        let (says, holds) = (format!("Play {query}"), format!("play {mixed} {uri} {list} {query}"));
        on_main(move || crate::device::notify("J.A.I.", &says, 1.0, &holds, Box::new(move |ok, _| _ = to.send(ok))));
        let stands = from.recv_timeout(Duration::from_secs(5)) == Ok(true);
        (false, if stands { format!("Behind another app the phone lets nobody open Spotify, so {query} stands on your screen: one touch plays it.") } else { "Behind another app the phone lets nobody open Spotify: once I am in front, I can.".into() })
    }

    fn plays(query: &str, uri: &str, list: &str, mixed: bool) -> (bool, String) {
        let links = links(uri, list);
        if links.is_empty() || !has_spotify() {
            return searches(query);
        }
        if ask_main(in_front) != Some(true) {
            return asks_for_a_touch(query, uri, list, mixed);
        }
        // (What plays now falls silent first: then one hears whether the new one begins.)
        let quiet = silent() || press(PAUSE) && until(silent, 900);
        let kept = kept_as(uri, list);
        let at = Drawer.read(&kept).and_then(|at| at.parse::<usize>().ok()).unwrap_or(0) % links.len();
        if !opens(&links[at]) {
            return (false, "Spotify didn't open.".into());
        }
        if !quiet {
            return (true, format!("Spotify opens {query}."));
        }
        let sounds = until(others_play, 6000);
        if sounds && mixed {
            order(3);
        }
        eprintln!("music: {kept}, link {at}: {}, {}", if sounds { "it sounds" } else { "silent" }, if online() { "online" } else { "without internet" });
        // (Silent, it may have been the link: the next one is tried the next time. Without internet it may as well be the song.)
        if sounds || online() {
            Drawer.keep(&kept, &(if sounds { at } else { at + 1 }).to_string());
        }
        match (sounds, online()) {
            (true, true) => (true, format!("Playing {query}.")),
            (true, false) => (true, format!("Playing {query}. {WITHOUT_INTERNET}")),
            (false, true) => (false, format!("Spotify shows {query}, but it didn't start by itself: one touch on play there.")),
            (false, false) => (false, format!("{}{} doesn't start: without internet Spotify plays only what is downloaded there.", query.chars().take(1).flat_map(char::to_uppercase).collect::<String>(), query.chars().skip(1).collect::<String>())),
        }
    }

    /// Something he has no link of: out of the phone's own music, else Spotify looks for it.
    fn searches(query: &str) -> (bool, String) {
        let said = query.to_string();
        let own = ask_main(move || {
            let said = NSString::from_str(&said);
            // SAFETY: Apple's own music player and its library.
            unsafe {
                [MPMediaItemPropertyTitle, MPMediaItemPropertyArtist].into_iter().any(|of| {
                    let songs = MPMediaQuery::songsQuery();
                    songs.addFilterPredicate(&MPMediaPropertyPredicate::predicateWithValue_forProperty_comparisonType(Some(&said), of, MPMediaPredicateComparison::Contains));
                    let any = songs.items().is_some_and(|all| all.count() > 0);
                    if any {
                        let player = MPMusicPlayerController::systemMusicPlayer();
                        player.setQueueWithQuery(&songs);
                        player.play();
                    }
                    any
                })
            }
        });
        if own == Some(true) {
            return (true, format!("Playing {query}."));
        }
        if !online() {
            return (false, format!("I don't know {query} in your library, and without internet nobody can look for it."));
        }
        let search = format!("spotify:search:{}", crate::pair::percent_encode(query));
        if has_spotify() && ask_main(in_front) != Some(true) {
            return asks_for_a_touch(query, &search, "", false);
        }
        if opens(&search) { (true, format!("Spotify shows {query}: one touch starts it.")) } else { (false, format!("I found no {query} here.")) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_thing_has_links_that_start_it() {
        let (song, list) = ("spotify:track:ExampleTrackId00000000", "spotify:playlist:ExamplePlaylistId00000");
        // (A song out of his playlist plays in it: that is what can lie downloaded on the phone.)
        assert_eq!(links(song, list)[0], "spotify:playlist:ExamplePlaylistId00000:play:ExampleTrackId00000000");
        assert_eq!(links(song, "")[0], song);
        assert_eq!(links(list, "")[0], "spotify:playlist:ExamplePlaylistId00000:play");
        assert_eq!(links("spotify:album:ExampleAlbumId00000000", "").len(), 2);
        for none in ["", "Back in Black", "https://example.com/a:b:c", "spotify:search:abc", "spotify:track:"] {
            assert!(links(none, "").is_empty(), "{none}");
        }
        assert_eq!((kept_as(song, list).as_str(), kept_as(song, "").as_str(), kept_as(list, "").as_str()), ("spotify listed", "spotify track", "spotify playlist"));
    }
}
