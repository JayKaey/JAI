//! J.A.I. for iPhone and iPad. The plain modules (the door, the line to the PC, the ear, orders) build and test on any host;
//! `app` and what it uses are the phone's own frameworks, built for iOS only.

pub mod actions;
pub mod brought;
#[cfg(feature = "demo")]
mod demo;
pub mod door;
pub mod ear;
pub mod hub;
pub mod line;
pub mod net;
pub mod pair;
pub mod sign;
pub mod wav;

// (UIKit calls such as mainScreen are deprecated for scenes but are what a one-window app needs.)
#[cfg(target_os = "ios")]
#[allow(deprecated)]
pub mod app;
#[cfg(target_os = "ios")]
#[allow(deprecated)]
mod device;
#[cfg(target_os = "ios")]
#[allow(deprecated)]
mod sound;
