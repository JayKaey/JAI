fn main() {
    #[cfg(target_os = "ios")]
    jai_ios::app::run_app();
    #[cfg(not(target_os = "ios"))]
    eprintln!("J.A.I. for iPhone runs on iOS: build it with --target aarch64-apple-ios (see ios/README.md).");
}
