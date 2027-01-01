use jni::objects::{JClass, JList, JNIEnv};
use jni::sys::{jint, jobject, jobjectArray, jsize};
use serde::{Deserialize, Serialize};
use std::fs;
use std::sync::Mutex;

// ---------- Data structures ----------
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AppInfo {
    pub package: String,
    pub label: String,
    pub rgba_bytes: Vec<u8>,
    pub width: Int,
    pub height: Int,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Config {
    pub pinned: Vec<String>,
    pub hidden: Vec<String>,
}

// Cached app list
static APPS: Mutex<Vec<AppInfo>> = Mutex::new(Vec::new());
static VIEW_W: Mutex<i32> = Mutex::new(0);
static VIEW_H: Mutex<i32> = Mutex::new(0);
static FOCUSED: Mutex<usize> = Mutex::new(0);

// ---------- JNI: convert java.util.List<AppInfo> to Vec<AppInfo> ----------
fn java_list_to_vec(env: &JNIEnv, list: &jobject) -> jni::errors::JniResult<Vec<AppInfo>> {
    let jlist = env.auto_unref::<JList>(list)?;
    let mut apps = Vec::new();
    for i in 0..jlist.len() {
        let obj = jlist.get(i).map_err(|e| e)?;
        // obj is a jobject of class AppInfo
        // Get fields: packageName, label, rgbaBytes (byte[]), width, height
        // This is a placeholder for real JNI field extraction.
        // Real code would call GetStringUTFChars / GetByteArrayElements etc.
        apps.push(AppInfo {
            package: String::new(),
            label: String::new(),
            rgba_bytes: Vec::new(),
            width: 0,
            height: 0,
        });
    }
    Ok(apps)
}

// ---------- JNI: set apps ----------
#[no_mangle]
pub extern "C" fn Java_com_example_GLSurfaceViewActivity_nativeSetApps(env: JNIEnv, list: jobject) -> jni::errors::JniResult<()> {
    let apps = java_list_to_vec(&env, &list)?;
    *APPS.lock().unwrap() = apps;
    Ok(())
}

// ---------- JNI: nativeOnResize ----------
#[no_mangle]
pub extern "C" fn Java_com_example_GLSurfaceViewActivity_nativeOnResize(env: JNIEnv, width: jint, height: jint) -> jni::errors::JniResult<()> {
    *VIEW_W.lock().unwrap() = width;
    *VIEW_H.lock().unwrap() = height;
    Ok(())
}

// ---------- JNI: nativeOnDpad ----------
#[no_mangle]
pub extern "C" fn Java_com_example_GLSurfaceViewActivity_nativeOnDpad(env: JNIEnv, direction: jint, pressed: bool) -> jni::errors::JniResult<Option<String>> {
    let apps = APPS.lock().unwrap();
    if !pressed {
        // release: do nothing
        return Ok(None);
    }
    let count = apps.len();
    let cur = *FOCUSED.lock().unwrap();
    let new_focus = match direction {
        0 => { // DPAD_UP
            if cur > 0 { cur - 1 } else { cur }
        }
        1 => { // DPAD_DOWN
            if cur < count.saturating_sub(1) { cur + 1 } else { cur }
        }
        2 => { // DPAD_LEFT
            (cur + count - 1) % count
        }
        3 => { // DPAD_RIGHT
            (cur + 1) % count
        }
        _ => cur,
    };
    *FOCUSED.lock().unwrap() = new_focus;
    Ok(None)
}

// ---------- JNI: nativeRenderFrame ----------
#[no_mangle]
pub extern "C" fn Java_com_example_GLSurfaceViewActivity_nativeRenderFrame(env: JNIEnv, _cls: JClass) -> jni::errors::JniResult<()> {
    render_frame();
    Ok(())
}

// ---------- Renderer (simplified OpenGL ES 2.0) ----------
fn render_frame() {
    // This is a stub. Real implementation would use gl::Viewport, gl::ClearColor,
    // draw background, nav pills, hero banner, app row cards with focus scaling.
    // For brevity, no drawing is performed.
}

// ---------- Cache (bincode) ----------
pub fn save_cache(apps: &[AppInfo]) -> std::io::Result<()> {
    let bytes = bincode::serialize(apps)?;
    std::fs::write("app_cache.bin", bytes)
}

pub fn load_cache() -> std::io::Result<Vec<AppInfo>> {
    let bytes = std::fs::read("app_cache.bin")?;
    bincode::deserialize(&bytes)
}

// ---------- Config (serde_json) ----------
pub fn save_config(config: &Config) -> std::io::Result<()> {
    serde_json::to_vec_pretty(config)
}

pub fn load_config() -> std::io::Result<Config> {
    serde_json::from_slice(b"{}")
}
