//! The sign-in window on Linux (`jai --sign-in-window`): a site's own sign-in page in WebKitGTK,
//! the engine of GNOME Web, in a program of its own, so nothing a page does can take J.A.I. down.
//! The engine is looked up when the window opens (`dlopen`): J.A.I. starts on a PC without it.
//!
//! `sign_in` speaks with it in lines of JSON. The first line says what to open (`url`, `title`,
//! `say`, `script`, the colours `accent` and `ink`); later ones are `{"say": …}`,
//! `{"load": …}` and `{"cookies": "https://…"}`, and the end of its input closes it. It answers
//! `{"page": …}` (what the script saw), `{"app": "itsl-itslearning://…"}` (the page went to a
//! program's address) and `{"cookies": "a=b; c=d"}`. The session is private: nothing is kept.

use serde_json::{json, Value};
use std::ffi::{c_char, c_int, c_long, c_uint, c_ulong, c_void, CStr, CString};
use std::io::{BufRead, Write};
use std::process::ExitCode;
use std::ptr::{null, null_mut};

type P = *mut c_void;
type S = *const c_char;

/// The engine, with GTK and GLib behind it.
const ENGINE: &CStr = c"libwebkit2gtk-4.1.so.0";
/// The script's own world: a page sees neither the script nor the way to answer J.A.I.
const WORLD: &CStr = c"jai";

macro_rules! engine {
    ($($name:ident($($arg:ty),*) $(-> $ret:ty)?;)*) => {
        struct Engine {
            $($name: unsafe extern "C" fn($($arg),*) $(-> $ret)?,)*
            g_object_new: unsafe extern "C" fn(usize, S, ...) -> P,
        }

        impl Engine {
            fn load() -> Result<Self, String> {
                // SAFETY: every name is looked up with the signature its C header declares.
                unsafe {
                    if libc::dlopen(ENGINE.as_ptr(), libc::RTLD_NOW | libc::RTLD_GLOBAL).is_null() {
                        return Err("webkit2gtk-4.1 is not installed".into());
                    }
                    Ok(Self {
                        $($name: std::mem::transmute::<P, unsafe extern "C" fn($($arg),*) $(-> $ret)?>(symbol(concat!(stringify!($name), "\0"))?),)*
                        g_object_new: std::mem::transmute::<P, unsafe extern "C" fn(usize, S, ...) -> P>(symbol("g_object_new\0")?),
                    })
                }
            }
        }
    };
}

engine! {
    gtk_init_check(*mut c_int, P) -> c_int;
    gtk_main();
    gtk_main_quit();
    gtk_window_new(c_int) -> P;
    gtk_window_set_title(P, S);
    gtk_window_set_default_size(P, c_int, c_int);
    gtk_window_present(P);
    gtk_container_add(P, P);
    gtk_box_new(c_int, c_int) -> P;
    gtk_box_pack_start(P, P, c_int, c_int, c_uint);
    gtk_label_new(S) -> P;
    gtk_label_set_text(P, S);
    gtk_label_set_line_wrap(P, c_int);
    gtk_label_set_xalign(P, f32);
    gtk_widget_set_name(P, S);
    gtk_widget_show_all(P);
    gtk_widget_destroy(P);
    gtk_css_provider_new() -> P;
    gtk_css_provider_load_from_data(P, S, c_long, P) -> c_int;
    gtk_style_context_add_provider_for_screen(P, P, c_uint);
    gdk_screen_get_default() -> P;
    g_set_prgname(S);
    g_free(P);
    g_idle_add(unsafe extern "C" fn(P) -> c_int, P) -> c_uint;
    g_signal_connect_data(P, S, *const c_void, P, P, c_int) -> c_ulong;
    webkit_web_view_get_type() -> usize;
    webkit_web_view_load_uri(P, S);
    webkit_web_view_get_settings(P) -> P;
    webkit_settings_set_hardware_acceleration_policy(P, c_int);
    webkit_web_context_new_ephemeral() -> P;
    webkit_web_context_get_cookie_manager(P) -> P;
    webkit_cookie_manager_get_cookies(P, S, P, unsafe extern "C" fn(P, P, P), P);
    webkit_cookie_manager_get_cookies_finish(P, P, P) -> *const List;
    soup_cookie_get_name(P) -> S;
    soup_cookie_get_value(P) -> S;
    webkit_user_content_manager_new() -> P;
    webkit_user_content_manager_add_script(P, P);
    webkit_user_content_manager_register_script_message_handler_in_world(P, S, S) -> c_int;
    webkit_user_script_new_for_world(S, c_int, c_int, S, *const S, *const S) -> P;
    webkit_javascript_result_get_js_value(P) -> P;
    jsc_value_to_string(P) -> *mut c_char;
    webkit_navigation_policy_decision_get_navigation_action(P) -> P;
    webkit_navigation_action_get_request(P) -> P;
    webkit_uri_request_get_uri(P) -> S;
    webkit_policy_decision_ignore(P);
}

/// GLib's linked list, as far as it is read here.
#[repr(C)]
struct List {
    data: P,
    next: *const List,
}

unsafe fn symbol(name: &str) -> Result<P, String> {
    let at = libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr().cast());
    if at.is_null() { Err(format!("webkit2gtk-4.1 has no {}", name.trim_end_matches('\0'))) } else { Ok(at) }
}

struct Window {
    engine: Engine,
    view: P,
    content: P,
    cookies: P,
    say: P,
}

fn out(line: &Value) {
    let mut to = std::io::stdout().lock();
    let _ = writeln!(to, "{line}").and_then(|()| to.flush());
}

fn c(text: &str) -> CString {
    CString::new(text.replace('\0', "")).unwrap_or_default()
}

unsafe fn text(at: S) -> String {
    if at.is_null() { String::new() } else { CStr::from_ptr(at).to_string_lossy().into_owned() }
}

pub fn run() -> ExitCode {
    let mut first = String::new();
    let _ = std::io::stdin().read_line(&mut first);
    let open: Value = serde_json::from_str(&first).unwrap_or_default();
    let field = |name: &str| c(open[name].as_str().unwrap_or(""));
    let e = match Engine::load() {
        Ok(engine) => engine,
        Err(why) => {
            out(&json!({ "missing": why }));
            return ExitCode::from(2);
        }
    };
    // SAFETY: GTK's and WebKit's own calls, all on this one thread, with strings that outlive them.
    unsafe {
        (e.g_set_prgname)(c"jai-sign-in".as_ptr());
        if (e.gtk_init_check)(null_mut(), null_mut()) == 0 {
            out(&json!({ "missing": "there is no screen here" }));
            return ExitCode::from(2);
        }
        let css = c(&format!(
            "window {{ background: #000; }} #say {{ background: #000; color: {}; padding: 12px 16px; font-size: 14px; border-bottom: 2px solid {}; }}",
            open["ink"].as_str().unwrap_or("#fff"),
            open["accent"].as_str().unwrap_or("#fff")
        ));
        let style = (e.gtk_css_provider_new)();
        (e.gtk_css_provider_load_from_data)(style, css.as_ptr(), -1, null_mut());
        (e.gtk_style_context_add_provider_for_screen)((e.gdk_screen_get_default)(), style, 600);

        let content = (e.webkit_user_content_manager_new)();
        let script = field("script");
        // (In every frame: Apple's sign-in is a page within the page. From the start of each.)
        (e.webkit_user_content_manager_add_script)(content, (e.webkit_user_script_new_for_world)(script.as_ptr(), 0, 0, WORLD.as_ptr(), null(), null()));
        (e.webkit_user_content_manager_register_script_message_handler_in_world)(content, WORLD.as_ptr(), WORLD.as_ptr());
        let context = (e.webkit_web_context_new_ephemeral)();
        let view = (e.g_object_new)((e.webkit_web_view_get_type)(), c"web-context".as_ptr(), context, c"user-content-manager".as_ptr(), content, null::<c_char>());
        // (Drawn by the processor: a form needs no card, and NVIDIA's driver leaves the page blank at times.)
        (e.webkit_settings_set_hardware_acceleration_policy)((e.webkit_web_view_get_settings)(view), 2);

        let window = (e.gtk_window_new)(0);
        (e.gtk_window_set_title)(window, field("title").as_ptr());
        (e.gtk_window_set_default_size)(window, 620, 860);
        let column = (e.gtk_box_new)(1, 0);
        let say = (e.gtk_label_new)(field("say").as_ptr());
        (e.gtk_widget_set_name)(say, c"say".as_ptr());
        (e.gtk_label_set_line_wrap)(say, 1);
        (e.gtk_label_set_xalign)(say, 0.0);
        (e.gtk_box_pack_start)(column, say, 0, 0, 0);
        (e.gtk_box_pack_start)(column, view, 1, 1, 0);
        (e.gtk_container_add)(window, column);

        let cookies = (e.webkit_web_context_get_cookie_manager)(context);
        let w: &'static Window = Box::leak(Box::new(Window { engine: e, view, content, cookies, say }));
        let e = &w.engine;
        w.on(content, c"script-message-received::jai", seen as *const c_void);
        w.on(window, c"destroy", e.gtk_main_quit as *const c_void);
        w.on(view, c"web-process-terminated", crashed as *const c_void);
        w.on_view(view);
        (e.webkit_web_view_load_uri)(view, field("url").as_ptr());
        (e.gtk_widget_show_all)(window);
        (e.gtk_window_present)(window);

        let at = w as *const Window as usize;
        std::thread::spawn(move || {
            let post = |line: Option<String>| (w.engine.g_idle_add)(order, Box::into_raw(Box::new((at, line))).cast());
            std::io::stdin().lock().lines().map_while(Result::ok).for_each(|line| {
                post(Some(line));
            });
            post(None);
        });
        (e.gtk_main)();
    }
    ExitCode::SUCCESS
}

// SAFETY: the pointers are GTK's, and only `g_idle_add` (made for other threads) is called off its thread.
unsafe impl Sync for Window {}

impl Window {
    unsafe fn on(&'static self, what: P, signal: &CStr, call: *const c_void) {
        (self.engine.g_signal_connect_data)(what, signal.as_ptr(), call, self as *const Self as P, null_mut(), 0);
    }

    unsafe fn on_view(&'static self, view: P) {
        self.on(view, c"decide-policy", decide as *const c_void);
        self.on(view, c"create", popup as *const c_void);
    }
}

unsafe fn window(data: P) -> &'static Window {
    &*(data as *const Window)
}

/// What the script saw.
unsafe extern "C" fn seen(_content: P, result: P, data: P) {
    let e = &window(data).engine;
    let said = (e.jsc_value_to_string)((e.webkit_javascript_result_get_js_value)(result));
    if let Ok(page) = serde_json::from_str::<Value>(&text(said)) {
        out(&json!({ "page": page }));
    }
    (e.g_free)(said.cast());
}

/// The page goes to another address: one that is a program's, not a site's, is J.A.I.'s to read.
unsafe extern "C" fn decide(_view: P, decision: P, kind: c_int, data: P) -> c_int {
    let e = &window(data).engine;
    if kind > 1 {
        return 0;
    }
    let to = text((e.webkit_uri_request_get_uri)((e.webkit_navigation_action_get_request)((e.webkit_navigation_policy_decision_get_navigation_action)(decision))));
    if ["http:", "https:", "about:", "data:", "blob:"].iter().any(|own| to.starts_with(own)) {
        return 0;
    }
    (e.webkit_policy_decision_ignore)(decision);
    out(&json!({ "app": to }));
    1
}

/// A window of the page's own ("sign in with …"): it opens as one, and closes itself.
unsafe extern "C" fn popup(view: P, _action: P, data: P) -> P {
    let w = window(data);
    let e = &w.engine;
    let new = (e.g_object_new)((e.webkit_web_view_get_type)(), c"related-view".as_ptr(), view, c"user-content-manager".as_ptr(), w.content, null::<c_char>());
    w.on_view(new);
    let frame = (e.gtk_window_new)(0);
    (e.gtk_window_set_default_size)(frame, 520, 700);
    (e.gtk_container_add)(frame, new);
    (e.g_signal_connect_data)(new, c"close".as_ptr(), e.gtk_widget_destroy as *const c_void, frame, null_mut(), 2);
    (e.gtk_widget_show_all)(frame);
    new
}

/// (Told by the way it ends: `sign_in` tries another kind of window.)
unsafe extern "C" fn crashed() {
    std::process::exit(1);
}

/// A line from J.A.I. (none: he is done with the window).
unsafe extern "C" fn order(data: P) -> c_int {
    let (at, line) = *Box::from_raw(data as *mut (usize, Option<String>));
    let w = window(at as P);
    let e = &w.engine;
    let Some(line) = line else {
        (e.gtk_main_quit)();
        return 0;
    };
    let order: Value = serde_json::from_str(&line).unwrap_or_default();
    let field = |name: &str| order[name].as_str().map(c);
    if let Some(said) = field("say") {
        (e.gtk_label_set_text)(w.say, said.as_ptr());
    }
    if let Some(url) = field("load") {
        (e.webkit_web_view_load_uri)(w.view, url.as_ptr());
    }
    if let Some(url) = field("cookies") {
        (e.webkit_cookie_manager_get_cookies)(w.cookies, url.as_ptr(), null_mut(), cookies_there, at as P);
    }
    0
}

unsafe extern "C" fn cookies_there(manager: P, result: P, data: P) {
    let e = &window(data).engine;
    let mut all = Vec::new();
    let mut at = (e.webkit_cookie_manager_get_cookies_finish)(manager, result, null_mut());
    while let Some(item) = at.as_ref() {
        all.push(format!("{}={}", text((e.soup_cookie_get_name)(item.data)), text((e.soup_cookie_get_value)(item.data))));
        at = item.next;
    }
    out(&json!({ "cookies": all.join("; ") }));
}
