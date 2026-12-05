// A desktop app, never a console program: no terminal window opens, whichever way JAI is
// started. `--console` attaches one on request.
#![windows_subsystem = "windows"]

//! The program J.A.I. is started as. All of him is the library beside it (`lib.rs`), which the
//! phone loads as it is (`android.rs`).

fn main() -> std::process::ExitCode {
    jai::run()
}
