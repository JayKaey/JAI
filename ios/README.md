# J.A.I. for iPhone and iPad

His phone page (`assets/satellite.html`) as an app of its own, which also does what no page may: it listens behind other apps
and with the screen off, and it is there at once without a PC. In Rust only (UIKit through `objc2`, WebKit's view by its
messages), a crate with its own workspace. The guide's chapter "iPhone app" says how it gets onto a phone and stays there:
J.A.I. on the PC signs it, puts it there and renews it (`src/iphone_app.rs`).

- `door.rs`: a small server on the phone's own address 127.0.0.1, for the app's page alone. It has the page ready (as the
  PC gave it last, else the one that came with the app), and hands the rest on to the PC. The key of whoever logged in
  never reaches the page: it lies in the keychain.
- `line.rs`: where the PC is (at home by its own certificate and no other, elsewhere by the worldwide address), and lines to
  it that stand ready before anything is asked.
- `hub.rs`: what the page asks the app for at `/app/…` and hears of it at `/app/events`: the talk key, hands-free, his
  voice, the PC's sound, and the PC's orders for the phone (`actions.rs`).
- `ear.rs`: cuts sentences and claps out of what the microphone hears, as the page does in a browser. What is changed in one
  is changed in the other.
- `app.rs`, `sound.rs`, `device.rs`: the window, the sound engine and the phone's own frameworks, for iOS alone.

`cargo test` runs the plain parts on any host. The app itself builds on a Mac: `.github/workflows/ios.yml` builds it for the
phone and the simulator, packs `JAI-iOS.ipa` (`bundle.sh`) and takes pictures of the page on an iPhone and an iPad, with
made-up answers (`--features demo`). On Linux `cargo check --target aarch64-apple-ios` works with a stand-in for Apple's C
compiler.
