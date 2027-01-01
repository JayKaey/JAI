# J.A.I. for iPhone and iPad

J.A.I. as an app of his own: his pages in Apple's own controls, he himself drawn by the graphics chip, and what no page of the web
may do: it listens behind other apps and with the screen off, and answers without a PC. In Rust only (UIKit through `objc2`), a
crate with its own workspace. The guide's chapter "iPhone app" says how it gets onto a phone and stays there: J.A.I. on the PC signs
it, puts it there and renews it (`src/iphone_app.rs`).

- `pages.rs`: what stands on each page and what a touch does, as plain data made from what the PC answers. `talk.rs`: the same for
  the conversation. Both know of no phone and are tried without one.
- `screens.rs`: draws those pages with Apple's lists, asks the PC, and holds the stage: the key of the bar one is at, the gate where
  nobody is logged in, the colours. `talking.rs` is the Talk page, `him.rs` his core (the crate `web/`), `touching.rs` the pane for
  the fingers, `window.rs` a window of his, `scan.rs` the camera for codes.
- `door.rs`: a small server on the phone's own address 127.0.0.1, for the app alone: what a page asks (`wire.rs`) goes on from there
  to the PC, or to him inside the app. The key of whoever logged in lies in the keychain and is put to it here.
- `line.rs`: where the PC is (at home by its own certificate and no other, elsewhere by the worldwide address), and lines to
  it that stand ready before anything is asked.
- `hub.rs`: the talk key, hands-free, his voice, and the PC's orders for the phone (`actions.rs`).
- `ear.rs`: cuts sentences and claps out of what the microphone hears, as the phone page does in a browser. What is changed in one
  is changed in the other.
- `app.rs`, `sound.rs`, `device.rs`: the one screen with its bar of glass, the sound engine and the phone's own frameworks.

`cargo test` runs the plain parts on any host. The app itself builds on a Mac: `.github/workflows/ios.yml` builds it for the
phone and the simulator, packs `JAI-iOS.ipa` (`bundle.sh`) and takes pictures of its pages on an iPhone and an iPad, with
made-up answers (`--features demo`). On Linux `cargo check --target aarch64-apple-ios` works with a stand-in for Apple's C
compiler.
