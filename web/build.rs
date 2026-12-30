//! The map of J.A.I.'s modules that his complex core is drawn from, by his own build script.
#[allow(dead_code)]
#[path = "../build.rs"]
mod jai;

fn main() {
    println!("cargo:rerun-if-changed=../src");
    std::env::set_current_dir("..").expect("J.A.I.'s folder");
    jai::write_core_graph();
}
