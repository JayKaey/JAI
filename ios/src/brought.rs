//! His page and its files, as they came with the app: what the door shows before it has ever reached his PC.

/// The form of a file of his page, and the file. None: only the PC has it.
pub fn file(path: &str) -> Option<(&'static str, Vec<u8>)> {
    // (His core of this very version: a page of another one wants its own.)
    let path = path.strip_suffix(concat!("?v=", env!("CARGO_PKG_VERSION"))).unwrap_or(path);
    let letters = |bytes: &[u8]| Some(("font/ttf", bytes.to_vec()));
    match path {
        "/satellite" => {
            // (His own colours come with the page the PC gives: these are the ones he has from the start.)
            let page = include_str!("../../assets/satellite.html")
                .replace("\"__JAI_THEME__\"", r##"{"accent":"#ffd400","deep":"#ff8a00","ink":"#eef3f7","void":"#000000","alert":"#ff3b30"}"##)
                .replace("__JAI_VERSION__", env!("CARGO_PKG_VERSION"))
                .replace("/*core.js*/", include_str!("../../assets/core.js"));
            Some(("text/html; charset=utf-8", page.into_bytes()))
        }
        "/satellite/static/core.wasm" => Some(("application/wasm", include_bytes!("../../assets/core.wasm").to_vec())),
        "/satellite/static/icon.png" | "/satellite/static/icon-192.png" => Some(("image/png", include_bytes!("../../os/phone/res/mipmap/jai.png").to_vec())),
        "/satellite/static/label.ttf" => letters(include_bytes!("../../assets/fonts/Michroma-Regular.ttf")),
        "/satellite/static/figure.ttf" => letters(include_bytes!("../../assets/fonts/Oxanium-Light.ttf")),
        "/satellite/static/head.ttf" => letters(include_bytes!("../../assets/fonts/Oxanium-SemiBold.ttf")),
        "/satellite/static/body.ttf" => letters(include_bytes!("../../assets/fonts/Barlow-Medium.ttf")),
        "/satellite/static/mono.ttf" => letters(include_bytes!("../../assets/fonts/ShareTechMono-Regular.ttf")),
        _ => None,
    }
}
