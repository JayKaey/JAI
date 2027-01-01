//! Plasma's windows on an iPhone, where there are none: `plasma` itself speaks Wayland, which doesn't even build there. Each
//! answers "not there", as the real ones do without a Plasma.
#![allow(dead_code)]

pub mod state {
    pub const ACTIVE: u32 = 0x1;
    pub const MINIMIZED: u32 = 0x2;
    pub const MAXIMIZED: u32 = 0x4;
    pub const FULLSCREEN: u32 = 0x8;
    pub const KEEP_ABOVE: u32 = 0x10;
    pub const KEEP_BELOW: u32 = 0x20;
    pub const SKIP_TASKBAR: u32 = 0x1000;
    pub const MOVABLE: u32 = 0x8000;
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Window {
    pub uuid: String,
    pub title: String,
    pub app_id: String,
    pub resource_name: String,
    pub pid: u32,
    pub state: u32,
    pub geometry: [i32; 4],
    pub parent: Option<String>,
}

impl Window {
    pub fn is(&self, bit: u32) -> bool {
        self.state & bit != 0
    }
    pub fn handle(&self) -> isize {
        0
    }
    pub fn handle_of(_: &str) -> isize {
        0
    }
    pub fn on_desktop(&self, _: &str) -> bool {
        true
    }
    pub fn his_layer(&self) -> bool {
        false
    }
    pub fn program(&self) -> String {
        String::new()
    }
}

const NONE: &str = "There is no other program's window on a phone.";

pub fn available() -> bool {
    false
}
pub fn desktop() -> String {
    String::new()
}
pub fn windows() -> Vec<Window> {
    Vec::new()
}
pub(crate) fn covering() -> Vec<[i32; 4]> {
    Vec::new()
}
pub fn active() -> Option<Window> {
    None
}
pub fn set_state(_: &str, _: u32, _: bool) -> Result<(), String> {
    Err(NONE.into())
}
pub fn close_each(_: &[String]) {}
pub fn outputs() -> Vec<String> {
    Vec::new()
}
pub fn send_to_output(_: &str, _: &str) -> Result<(), String> {
    Err(NONE.into())
}
pub fn idle_seconds() -> Option<u64> {
    None
}
pub fn key(_: u32, _: bool) -> Result<(), String> {
    Err(NONE.into())
}
pub fn pointer(_: f64, _: f64) -> Result<(), String> {
    Err(NONE.into())
}
pub fn point(_: f64, _: f64) -> Result<(), String> {
    Err(NONE.into())
}
pub fn button(_: bool, _: bool) -> Result<(), String> {
    Err(NONE.into())
}
pub fn wheel(_: f64) -> Result<(), String> {
    Err(NONE.into())
}
pub fn zoom(_: f64) -> Result<(), String> {
    Err(NONE.into())
}
pub fn key_code(_: &str, _: &str) -> Option<u32> {
    None
}
pub fn layout() -> String {
    "us".into()
}
pub fn press(_: &str) -> Result<(), String> {
    Err(NONE.into())
}
pub fn chord(_: &[u32], _: u32) -> Result<(), String> {
    Err(NONE.into())
}
