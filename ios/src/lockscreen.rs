//! The PC's song on the lock screen while its sound plays on this device, with its keys. Those of headphones and of the Control Centre are
//! the same ones.

use crate::app::{holds, on_main, opens_again};
use crate::screens::orders;
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send, Message};
use objc2_core_foundation::CGSize;
use objc2_foundation::{NSDictionary, NSNumber, NSString};
use objc2_media_player::*;
use objc2_ui_kit::UIImage;
use std::cell::RefCell;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, Ordering};

pub struct Song {
    pub title: String,
    pub artist: String,
    /// How far it is, and how long (s).
    pub at: f64,
    pub long: f64,
    pub plays: bool,
}

thread_local! {
    /// The cover of the song with this title, as the lock screen takes it.
    static COVER: RefCell<Option<(String, Retained<AnyObject>)>> = const { RefCell::new(None) };
}

/// Its keys work from here on, or no longer; then nothing of the PC's stands there.
pub fn keys(on: bool) {
    static THERE: AtomicBool = AtomicBool::new(false);
    static ON: AtomicBool = AtomicBool::new(false);
    if ON.swap(on, Ordering::AcqRel) == on {
        return;
    }
    // SAFETY: Apple's one set of keys, on the main thread; each block stays for as long as the app lives.
    unsafe {
        let all = MPRemoteCommandCenter::sharedCommandCenter();
        let keys = [(all.playCommand(), Some(false), ""), (all.pauseCommand(), Some(true), ""), (all.togglePlayPauseCommand(), None, ""), (all.nextTrackCommand(), None, "Next song"), (all.previousTrackCommand(), None, "Previous song")];
        if on && !THERE.swap(true, Ordering::AcqRel) {
            for (key, held, song) in &keys {
                let (held, song) = (*held, *song);
                let block = RcBlock::new(move |_: NonNull<MPRemoteCommandEvent>| {
                    pressed(held, song);
                    MPRemoteCommandHandlerStatus::Success
                });
                std::mem::forget(key.addTargetWithHandler(&block));
            }
        }
        keys.iter().for_each(|(key, ..)| key.setEnabled(on));
        if !on {
            MPNowPlayingInfoCenter::defaultCenter().setNowPlayingInfo(None);
        }
    }
}

/// The music on the PC stops or goes on, and its sound here with it; another song goes on in any case. (On a thread of its own: after a
/// long sleep the app's door has to be opened first.)
fn pressed(held: Option<bool>, song: &'static str) {
    std::thread::spawn(move || {
        opens_again();
        let paused = holds(if song.is_empty() { held } else { Some(false) });
        let what = if !song.is_empty() { song } else if paused { "Pause the music" } else { "Resume the music" };
        on_main(move || orders(what.into()));
    });
}

/// What stands there.
pub fn shows(song: &Song) {
    let (title, artist) = if song.title.is_empty() { ("Your PC", "J.A.I.") } else { (song.title.as_str(), song.artist.as_str()) };
    let (words, number) = (|what: &str| any(NSString::from_str(what)), |n: f64| any(NSNumber::new_f64(n)));
    // SAFETY: each of Apple's names with what it stands for.
    unsafe {
        let mut all = vec![
            (MPMediaItemPropertyTitle, words(title)),
            (MPMediaItemPropertyArtist, words(artist)),
            (MPNowPlayingInfoPropertyElapsedPlaybackTime, number(song.at)),
            (MPNowPlayingInfoPropertyPlaybackRate, number(if song.plays { 1.0 } else { 0.0 })),
        ];
        if song.long > 0.0 {
            all.push((MPMediaItemPropertyPlaybackDuration, number(song.long)));
        }
        all.extend(COVER.with(|c| c.borrow().as_ref().filter(|(of, _)| *of == song.title).map(|(_, cover)| (MPMediaItemPropertyArtwork, cover.clone()))));
        let (names, what): (Vec<&NSString>, Vec<Retained<AnyObject>>) = all.into_iter().unzip();
        MPNowPlayingInfoCenter::defaultCenter().setNowPlayingInfo(Some(&NSDictionary::from_retained_objects(&names, &what)));
    }
}

pub fn has_cover(title: &str) -> bool {
    COVER.with(|c| c.borrow().as_ref().is_some_and(|(of, _)| of == title))
}

/// The cover of that song came: it stands there from the next time on.
pub fn covers(title: &str, cover: &UIImage) {
    let (gives, size) = (cover.retain(), CGSize::new(512.0, 512.0));
    let block = RcBlock::new(move |_: CGSize| Retained::autorelease_return(gives.clone()));
    // SAFETY: the phone asks for the picture on whatever thread it likes, and a finished picture may be had from any.
    let cover = unsafe {
        let new: objc2::rc::Allocated<AnyObject> = msg_send![class!(MPMediaItemArtwork), alloc];
        let cover: Retained<AnyObject> = msg_send![new, initWithBoundsSize: size, requestHandler: &*block];
        cover
    };
    COVER.with(|c| *c.borrow_mut() = Some((title.into(), cover)));
}

fn any<T: Message>(of: Retained<T>) -> Retained<AnyObject> {
    // SAFETY: every object is one.
    unsafe { Retained::cast_unchecked(of) }
}
