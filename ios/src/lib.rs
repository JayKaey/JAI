//! J.A.I. for iPhone. The plain modules (sound, links, actions, the PC's protocol) build and test
//! on any host; `app` and what it uses are the UIKit side, built for iOS only.

pub mod actions;
pub mod net;
pub mod pair;
pub mod pcm;
pub mod sign;
pub mod wav;

// (UIKit calls such as mainScreen are deprecated for scenes but are what a one-window app needs.)
#[cfg(target_os = "ios")]
#[allow(deprecated)]
pub mod app;
#[cfg(target_os = "ios")]
#[allow(deprecated)]
mod audio;
#[cfg(target_os = "ios")]
#[allow(deprecated)]
mod device;
#[cfg(target_os = "ios")]
#[allow(deprecated)]
mod remote;
#[cfg(target_os = "ios")]
#[allow(deprecated)]
mod scan;
#[cfg(target_os = "ios")]
#[allow(deprecated)]
mod ui;
