//! J.A.I. for iPhone and iPad. The plain modules (the door, the line to the PC, the ear, orders) build and test on any host;
//! `app` and what it uses are the phone's own frameworks, built for iOS only.

pub mod actions;
pub mod alarms;
#[cfg(feature = "demo")]
mod demo;
pub mod door;
pub mod ear;
pub mod hub;
pub mod line;
pub mod net;
pub mod pages;
pub mod pair;
pub mod mp3;
pub mod player;
pub mod points;
pub mod radio;
pub mod sign;
pub mod talk;
pub mod wav;
pub mod wire;

// (UIKit calls such as mainScreen are deprecated for scenes but are what a one-window app needs.)
#[cfg(target_os = "ios")]
#[allow(deprecated)]
pub mod app;
#[cfg(target_os = "ios")]
#[allow(deprecated)]
mod device;
#[cfg(target_os = "ios")]
mod him;
#[cfg(target_os = "ios")]
mod lockscreen;
#[cfg(target_os = "ios")]
mod night;
#[cfg(target_os = "ios")]
#[allow(deprecated)]
mod scan;
#[cfg(target_os = "ios")]
#[allow(deprecated)]
mod screens;
#[cfg(target_os = "ios")]
#[allow(deprecated)]
mod sound;
#[cfg(target_os = "ios")]
#[allow(deprecated)]
mod talking;
#[cfg(target_os = "ios")]
mod tones;
#[cfg(target_os = "ios")]
#[allow(deprecated)]
mod touching;
#[cfg(target_os = "ios")]
#[allow(deprecated)]
mod window;
