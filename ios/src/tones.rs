//! What an alarm or a timer can ring with: his own sounds, which the app brings; Apple's, where the phone lets an app read them; and
//! files of Sir's. The phone finds a sound by its file's name, in the app or in `Library/Sounds`, and takes nothing longer than half a minute.

use objc2::rc::Retained;
use objc2::AnyThread;
use objc2_avf_audio::{AVAudioFile, AVAudioFrameCount, AVAudioPCMBuffer, AVAudioPlayer};
use objc2_foundation::{NSDictionary, NSNumber, NSString, NSURL};
use std::path::{Path, PathBuf};

/// So long a sound may be (s).
const LONG: f64 = 28.0;
/// Where Apple keeps its own: what its Clock rings with first.
const APPLES: [&str; 3] = ["/System/Library/PrivateFrameworks/ToneLibrary.framework/AlarmWakeUpRingtones", "/Library/Ringtones", "/System/Library/Audio/UISounds/New"];

/// What lies in the app itself.
fn brought() -> PathBuf {
    std::env::current_exe().unwrap_or_default().parent().map(Path::to_path_buf).unwrap_or_default()
}

fn sounds() -> PathBuf {
    let folder = PathBuf::from(std::env::var("HOME").unwrap_or_default()).join("Library/Sounds");
    let _ = std::fs::create_dir_all(&folder);
    folder
}

fn files(folder: &Path) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|file| file.path()).filter(|file| file.extension().is_some_and(|kind| matches!(kind.to_str(), Some("caf" | "m4r")))).collect();
    all.sort();
    all
}

/// "Early_Riser.m4r", "Radar-EncoreInfinitum.m4r": as Apple calls them.
fn called(file: &Path) -> String {
    let name = file.file_stem().unwrap_or_default().to_string_lossy().replace('_', " ");
    name.split("-Encore").next().unwrap_or_default().trim().to_string()
}

/// Apple's own, by their names, as far as an app may read them here.
fn apples() -> Vec<(String, PathBuf)> {
    let mut all: Vec<(String, PathBuf)> = Vec::new();
    for from in APPLES.iter().flat_map(|folder| files(Path::new(folder))) {
        let name = called(&from);
        if !all.iter().any(|(one, _)| *one == name) && std::fs::File::open(&from).is_ok() {
            all.push((name, from));
        }
    }
    all
}

/// All there are: whose it is, its name, and the file the phone finds it by.
pub fn known() -> Vec<(String, String, String)> {
    let file = |path: &Path| path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let his = files(&brought()).into_iter().map(|path| ("J.A.I.".to_string(), called(&path), file(&path)));
    let apples = apples().into_iter().map(|(name, _)| ("Apple".to_string(), name.clone(), format!("Apple {name}.caf")));
    let own = files(&sounds()).into_iter().filter(|path| file(path).starts_with("own ")).map(|path| ("Yours".to_string(), called(&path).trim_start_matches("own ").to_string(), file(&path)));
    his.chain(apples).chain(own).collect()
}

/// Sees to it that the phone finds this one: Apple's are made into files of the app's when they are first wanted.
pub fn ready(file: &str) -> Result<(), String> {
    let to = sounds().join(file);
    if file.is_empty() || to.exists() || brought().join(file).exists() {
        return Ok(());
    }
    let name = file.strip_prefix("Apple ").and_then(|name| name.strip_suffix(".caf")).ok_or("That sound isn't here any more.")?;
    let (_, from) = apples().into_iter().find(|(one, _)| one == name).ok_or("This device doesn't let him have that sound.")?;
    made(&from, &to)
}

thread_local! {
    /// The one that is being tried.
    static TRIED: std::cell::RefCell<Option<(u64, Retained<AVAudioPlayer>)>> = const { std::cell::RefCell::new(None) };
}

/// Lets it be heard for some seconds, as it rings (on the main thread).
pub fn plays(file: &str) {
    let path = [sounds().join(file), brought().join(file)].into_iter().find(|path| !file.is_empty() && path.exists()).unwrap_or_else(|| PathBuf::from("/System/Library/Audio/UISounds/alarm.caf"));
    TRIED.with_borrow_mut(|tried| {
        let number = tried.take().map_or(0, |(number, was)| {
            // SAFETY: a player of the app's own.
            unsafe { was.stop() };
            number + 1
        });
        // SAFETY: a file that is there, and plain orders to a player.
        let Ok(player) = (unsafe { AVAudioPlayer::initWithContentsOfURL_error(AVAudioPlayer::alloc(), &url(&path)) }) else { return };
        unsafe {
            player.play();
        }
        *tried = Some((number, player));
        crate::app::after(7000, move || hushes(Some(number)));
    });
}

/// … until another is, or the page is left.
pub fn hushes(number: Option<u64>) {
    TRIED.with_borrow_mut(|tried| {
        if tried.as_ref().is_some_and(|(one, _)| number.is_none_or(|number| number == *one)) {
            if let Some((_, player)) = tried.as_ref() {
                // SAFETY: as above.
                unsafe { player.stop() };
            }
        }
    });
}

fn url(path: &Path) -> Retained<NSURL> {
    NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()))
}

/// A file of Sir's becomes one of his sounds.
pub fn takes(from: &Path) -> Result<String, String> {
    let name: String = from.file_stem().unwrap_or_default().to_string_lossy().chars().filter(|c| c.is_alphanumeric() || " -&'".contains(*c)).take(40).collect();
    let name = format!("own {}.caf", if name.trim().is_empty() { "Sound" } else { name.trim() });
    made(from, &sounds().join(&name))?;
    Ok(name)
}

pub fn forgets(file: &str) {
    if file.starts_with("own ") {
        let _ = std::fs::remove_file(sounds().join(file));
    }
}

/// Its beginning as plain samples, which the phone takes from anybody; what is short comes again and again until it is long enough to wake.
fn made(from: &Path, to: &Path) -> Result<(), String> {
    let said = |e: Retained<objc2_foundation::NSError>| e.localizedDescription().to_string();
    let half = to.with_extension("half.caf");
    // SAFETY: Apple's own reading and writing of sound files, with a format of theirs and a buffer of that very format.
    let done = (|| unsafe {
        let read = AVAudioFile::initForReading_error(AVAudioFile::alloc(), &url(from)).map_err(said)?;
        let format = read.processingFormat();
        let (rate, channels) = (format.sampleRate(), format.channelCount());
        let number = |n: f64| NSNumber::new_f64(n);
        let settings = NSDictionary::<NSString, objc2::runtime::AnyObject>::from_retained_objects(
            &[&*NSString::from_str("AVFormatIDKey"), &*NSString::from_str("AVSampleRateKey"), &*NSString::from_str("AVNumberOfChannelsKey"), &*NSString::from_str("AVLinearPCMBitDepthKey"), &*NSString::from_str("AVLinearPCMIsFloatKey"), &*NSString::from_str("AVLinearPCMIsBigEndianKey")],
            &[number(f64::from(u32::from_be_bytes(*b"lpcm"))), number(rate), number(f64::from(channels)), number(16.0), number(0.0), number(0.0)].map(|n| Retained::cast_unchecked(n)),
        );
        let write = AVAudioFile::initForWriting_settings_commonFormat_interleaved_error(AVAudioFile::alloc(), &url(&half), &settings, format.commonFormat(), format.isInterleaved()).map_err(said)?;
        let most = (LONG * rate) as i64;
        let mut long = 0;
        while long < most {
            let left = (most - long).min(16_384) as AVAudioFrameCount;
            let buffer = AVAudioPCMBuffer::initWithPCMFormat_frameCapacity(AVAudioPCMBuffer::alloc(), &format, left).ok_or("There is no room for the sound.")?;
            if read.framePosition() >= read.length() {
                if read.length() == 0 {
                    return Err("There is no sound in it.".to_string());
                }
                read.setFramePosition(0);
            }
            read.readIntoBuffer_frameCount_error(&buffer, left).map_err(said)?;
            let came = buffer.frameLength();
            if came == 0 {
                break;
            }
            write.writeFromBuffer_error(&buffer).map_err(said)?;
            long += i64::from(came);
        }
        // (The file is whole once it is let go.)
        drop(write);
        if long == 0 { Err("There is no sound in it.".into()) } else { Ok(()) }
    })();
    if done.is_ok() {
        std::fs::rename(&half, to).map_err(|e| e.to_string())?;
    } else {
        let _ = std::fs::remove_file(&half);
    }
    done
}
