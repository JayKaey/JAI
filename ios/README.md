# J.A.I. for iPhone

The phone side of J.A.I.'s phone link (API 1). The PC hears (Whisper), thinks and speaks (Kokoro);
the phone records 16 kHz sound, plays the PC's voice and carries out what the PC asks of it.
A crate of its own (`ios/`, its own workspace), in Rust only: UIKit through `objc2`, drawn in Core
Animation layers, with no render loop (the render server animates the rings, so an idle screen costs
next to nothing).

## Install (no App Store, no paid developer account)

1. Download `JAI-iOS.ipa` from the release (or from the `iOS` workflow's artifact).
2. Put it on the phone with AltStore, SideStore or Sideloadly and sign in with your Apple ID.
   A free Apple ID signs an app for 7 days: the tool re-signs it (AltStore and SideStore do it
   by themselves while they can reach your computer or Wi-Fi). Three free apps at a time.
3. Settings > General > VPN & Device Management: trust your Apple ID once.

## Pair

On the PC open the pairing window: the second code, IPHONE APP, opens the app on the phone's camera
and pairs it. Or open SET in the app and paste the link (`jai://pair?u=...&k=...`, or the phone
page's `https://host/satellite?k=...`). On the home network the app accepts exactly the PC's own
certificate (pinned by its fingerprint) and nothing else; through the worldwide tunnel it checks
the certificate normally. Every request carries the key in the `X-JAI-Key` header.

## Use

- Hold the big key and speak, let go to send. Tap it once to stay on the line: J.A.I. ends the
  sentence by himself and listens again after each answer (switch that off in SET).
- Type an order in the field under the transcript.
- The lamp at the top is the link to the PC; the number beside it is the phone's own battery.
- Orders said into the phone act on the phone where they can: alarm, timer, call, message,
  flashlight, open an app, reminder, navigate, music. From the PC say "on my phone" (auf meinem Handy).

## "Hey Siri, Jay"

Shortcuts app > + > action **Open URLs** > `jai://listen` > name it **Jay**. "Hey Siri, Jay" then opens
J.A.I. and he listens at once (iOS wants the phone unlocked for a third-party app, and the
microphone can only be started with the app in front). A started session goes on in the background
and on the lock screen (background mode audio).

## What it can and cannot do on iOS

Can: call (iOS asks to confirm), FaceTime, text and WhatsApp (the text is filled in, Sir taps send),
mail, open a link, open a known app (Spotify, YouTube, Instagram, Maps, Notes, Photos ...), navigate
in Maps, play/pause/next and play a song from the music library, timers and alarms (as
notifications), reminders (EventKit), flashlight, brightness, clipboard, run a Shortcut, speak on the
phone, show text, send the location, read the battery. Every action is answered to the PC truthfully
once iOS says how it went.

Cannot: send a message or start a call without a tap, toggle Wi-Fi/Bluetooth/airplane mode, read other
apps, listen all the time in the background (the microphone runs only while listening), set a real
ringing alarm without a Shortcut (without one the alarm is a notification with a sound; make a
Shortcut named `JAI Alarm`: Get Text from Shortcut Input, then Create Alarm, and switch on Alarm via
Shortcut in SET), search Apple Music's catalogue (only the library). The torch, brightness and
links need the app in front.

## Build

`cargo test` in `ios/` runs the plain modules (sound, links, actions, protocol) on any host. The app
itself builds on a Mac with the iOS targets: `.github/workflows/ios.yml` builds both, packs
`JAI-iOS.ipa` (`ios/bundle.sh`), and starts the simulator build with `--demo` (a sample exchange
without a PC) to take a picture. On Linux only `cargo check --target aarch64-apple-ios` works,
and only with a C toolchain stand-in for `ring`.
