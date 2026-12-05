//! The phone. Android starts J.A.I. through its NativeActivity: `android_main` is called on a
//! thread of its own once the activity is there, and all of him runs from it as on a PC
//! (`crate::run`). What he asks of Android itself (what started him, where his programs lie)
//! goes over JNI, through that activity.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::time::Duration;

use jni::objects::{JClass, JObject, JObjectArray, JString, JValue};
use jni::{JNIEnv, JavaVM, NativeMethod};
use tracing::{info, warn};
use winit::platform::android::activity::AndroidApp;

/// The activity Android started him as.
static APP: OnceLock<AndroidApp> = OnceLock::new();

/// Android's way in (called by the NativeActivity's glue, `android-activity`).
#[no_mangle]
fn android_main(app: AndroidApp) {
    // His home is the app's own folder: settings, memory, models and the log lie there, and
    // nothing else on the phone reads it.
    if let Some(home) = app.internal_data_path() {
        let _ = std::fs::create_dir_all(&home);
        let _ = std::env::set_current_dir(&home);
        std::env::set_var("HOME", &home);
    }
    let _ = APP.set(app);
    // Java tells him of Android's Back at once (`Main.back`).
    with("asking to be told of Back", |env, activity| {
        let main = env.get_object_class(activity)?;
        env.register_native_methods(&main, &[NativeMethod { name: "back".into(), sig: "()V".into(), fn_ptr: back as *mut std::ffi::c_void }])
    });
    crate::run();
    // The activity ended with the window. A next start is a new process: nothing of this one
    // (his engines, his ears) would know the new activity.
    std::process::exit(0);
}

/// The activity, for the window toolkit.
pub fn app() -> Option<AndroidApp> {
    APP.get().cloned()
}

/// Android's Back was asked for (the key, the swipe from the edge) and the HUD has not seen it yet.
static BACK: AtomicBool = AtomicBool::new(false);

/// Java's `Main.back`, on Android's own thread: kept for the HUD's next frame, which it asks for.
extern "system" fn back(_env: JNIEnv, _main: JClass) {
    BACK.store(true, Ordering::Release);
    crate::gui::refresh();
}

/// Whether Back was asked for since the last look.
pub fn took_back() -> bool {
    BACK.swap(false, Ordering::AcqRel)
}

/// Back with nothing of his left to close: his screen steps behind the app Sir came from, and
/// he goes on listening.
pub fn step_back() {
    with("stepping back", |env, activity| env.call_method(activity, "moveTaskToBack", "(Z)Z", &[JValue::Bool(1)]).map(drop));
}

/// Asks Android something through the activity: `ask` gets the Java side of this thread and the
/// activity object. Nothing when Android refused or threw (said in the log as `what`).
fn with<R>(what: &str, ask: impl FnOnce(&mut JNIEnv, &JObject) -> jni::errors::Result<R>) -> Option<R> {
    let app = APP.get()?;
    // SAFETY: the process's Java VM and its activity object, both alive as long as the process.
    let (vm, activity) = unsafe { (JavaVM::from_raw(app.vm_as_ptr().cast()).ok()?, JObject::from_raw(app.activity_as_ptr().cast())) };
    let mut env = vm.attach_current_thread().ok()?;
    let got = env.with_local_frame(32, |env| ask(env, &activity));
    // (An exception left standing would fail every later call of this thread.)
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_clear();
    }
    got.map_err(|e| warn!("[PHONE] {what}: {e}")).ok()
}

/// What he was started with: an app has no command line, so a test writes one into the intent
/// (`am start -n io.github.jaykaey.jai/.Main --esa args "--silent,--chat,what time is it"`).
pub fn args() -> Vec<String> {
    with("what he was started with", |env, activity| {
        let intent = env.call_method(activity, "getIntent", "()Landroid/content/Intent;", &[])?.l()?;
        let name = env.new_string("args")?;
        let given = env.call_method(&intent, "getStringArrayExtra", "(Ljava/lang/String;)[Ljava/lang/String;", &[JValue::Object(&name)])?.l()?;
        if given.is_null() {
            return Ok(Vec::new());
        }
        let given = JObjectArray::from(given);
        (0..env.get_array_length(&given)?)
            .map(|i| {
                let arg = JString::from(env.get_object_array_element(&given, i)?);
                let arg: String = env.get_string(&arg)?.into();
                Ok(arg)
            })
            .collect()
    })
    .unwrap_or_default()
}

/// The part of his window Android's own bars (the clock's on top, the keys' below, the keyboard
/// while it is up) leave free, in pixels: left, top, right, bottom.
pub fn free_area() -> Option<[f32; 4]> {
    let free = APP.get()?.content_rect();
    (free.right > free.left && free.bottom > free.top).then(|| [free.left, free.top, free.right, free.bottom].map(|v| v as f32))
}

/// The phone's apps Sir can start: the name under each one's icon, and its package.
pub fn apps() -> Vec<(String, String)> {
    with("the phone's apps", |env, activity| {
        let packages = env.call_method(activity, "getPackageManager", "()Landroid/content/pm/PackageManager;", &[])?.l()?;
        let main = env.new_string("android.intent.action.MAIN")?;
        let starters = env.new_object("android/content/Intent", "(Ljava/lang/String;)V", &[JValue::Object(&main)])?;
        let launcher = env.new_string("android.intent.category.LAUNCHER")?;
        env.call_method(&starters, "addCategory", "(Ljava/lang/String;)Landroid/content/Intent;", &[JValue::Object(&launcher)])?;
        let found = env.call_method(&packages, "queryIntentActivities", "(Landroid/content/Intent;I)Ljava/util/List;", &[JValue::Object(&starters), JValue::Int(0)])?.l()?;
        (0..env.call_method(&found, "size", "()I", &[])?.i()?)
            .map(|i| {
                env.with_local_frame(8, |env| {
                    let entry = env.call_method(&found, "get", "(I)Ljava/lang/Object;", &[JValue::Int(i)])?.l()?;
                    let label = env.call_method(&entry, "loadLabel", "(Landroid/content/pm/PackageManager;)Ljava/lang/CharSequence;", &[JValue::Object(&packages)])?.l()?;
                    let label = JString::from(env.call_method(&label, "toString", "()Ljava/lang/String;", &[])?.l()?);
                    let info = env.get_field(&entry, "activityInfo", "Landroid/content/pm/ActivityInfo;")?.l()?;
                    let package = JString::from(env.get_field(&info, "packageName", "Ljava/lang/String;")?.l()?);
                    let app: (String, String) = (env.get_string(&label)?.into(), env.get_string(&package)?.into());
                    Ok(app)
                })
            })
            .collect()
    })
    .unwrap_or_default()
}

/// Starts the app of that package. Whether Android had one to start.
pub fn open_app(package: &str) -> bool {
    with("starting an app", |env, activity| {
        let packages = env.call_method(activity, "getPackageManager", "()Landroid/content/pm/PackageManager;", &[])?.l()?;
        let name = env.new_string(package)?;
        let start = env.call_method(&packages, "getLaunchIntentForPackage", "(Ljava/lang/String;)Landroid/content/Intent;", &[JValue::Object(&name)])?.l()?;
        if start.is_null() {
            return Ok(false);
        }
        env.call_method(activity, "startActivity", "(Landroid/content/Intent;)V", &[JValue::Object(&start)])?;
        Ok(true)
    })
    .unwrap_or(false)
}

/// Shows an address (a web page, `tel:`, `geo:`) in the app Sir has for it. Whether one took it.
pub fn view(address: &str) -> bool {
    with("showing an address", |env, activity| {
        let address = env.new_string(address)?;
        let address = env.call_static_method("android/net/Uri", "parse", "(Ljava/lang/String;)Landroid/net/Uri;", &[JValue::Object(&address)])?.l()?;
        let action = env.new_string("android.intent.action.VIEW")?;
        let show = env.new_object("android/content/Intent", "(Ljava/lang/String;Landroid/net/Uri;)V", &[JValue::Object(&action), JValue::Object(&address)])?;
        env.call_method(activity, "startActivity", "(Landroid/content/Intent;)V", &[JValue::Object(&show)])?;
        Ok(())
    })
    .is_some()
}

/// Whether Sir has allowed him `permission` ("android.permission.RECORD_AUDIO").
fn allowed(permission: &str) -> bool {
    with("whether he is allowed", |env, activity| {
        let name = env.new_string(permission)?;
        Ok(env.call_method(activity, "checkSelfPermission", "(Ljava/lang/String;)I", &[JValue::Object(&name)])?.i()? == 0)
    })
    .unwrap_or(false)
}

/// His ears on the phone: waits until Sir has allowed the microphone (Android asks him, once),
/// then puts up the "listening" notice (`Ears`), with which Android lets him hear while another
/// app is in front.
pub fn hear() {
    const MICROPHONE: &str = "android.permission.RECORD_AUDIO";
    if !allowed(MICROPHONE) {
        info!("[PHONE] Asking Sir for the microphone");
        with("asking for the microphone", |env, activity| {
            // (The notice needs a yes of its own from Android 13 on; he hears without it too.)
            let wanted = [MICROPHONE, "android.permission.POST_NOTIFICATIONS"];
            let names = env.new_object_array(wanted.len() as i32, "java/lang/String", JObject::null())?;
            for (i, permission) in wanted.iter().enumerate() {
                let name = env.new_string(permission)?;
                env.set_object_array_element(&names, i as i32, name)?;
            }
            env.call_method(activity, "requestPermissions", "([Ljava/lang/String;I)V", &[JValue::Object(&names), JValue::Int(1)])?;
            Ok(())
        });
        while !allowed(MICROPHONE) {
            std::thread::sleep(Duration::from_secs(1));
        }
    }
    with("the listening notice", |env, activity| {
        let ears = env.new_object("android/content/Intent", "()V", &[])?;
        let class = env.new_string("io.github.jaykaey.jai.Ears")?;
        env.call_method(&ears, "setClassName", "(Landroid/content/Context;Ljava/lang/String;)Landroid/content/Intent;", &[JValue::Object(activity), JValue::Object(&class)])?;
        // (`startService`, as he is in front when he asks: `startForegroundService` gives the service
        // a time limit to report in, on the thread that also waits for his window to come up, and
        // Android killed him when a slow start took longer.)
        env.call_method(activity, "startService", "(Landroid/content/Intent;)Landroid/content/ComponentName;", &[JValue::Object(&ears)])?;
        Ok(())
    });
}

/// Where Android unpacked the app's native programs: the only folder of his it lets him start a
/// program from (the language engine lies there as `libllama-server.so`).
pub fn programs() -> Option<PathBuf> {
    with("where his programs lie", |env, activity| {
        let info = env.call_method(activity, "getApplicationInfo", "()Landroid/content/pm/ApplicationInfo;", &[])?.l()?;
        let dir = JString::from(env.get_field(&info, "nativeLibraryDir", "Ljava/lang/String;")?.l()?);
        let dir: String = env.get_string(&dir)?.into();
        Ok(PathBuf::from(dir))
    })
}
