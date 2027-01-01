use jni::{
    errors::Result as JniResult,
    objects::{JByteArray, JList, JObject, JString},
    sys::{jboolean, jint, jstring},
    JNIEnv,
};
use serde::{Deserialize, Serialize};
use std::io;
use std::ptr;
use std::sync::Mutex;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AppInfo {
    pub package: String,
    pub label: String,
    pub rgba_bytes: Vec<u8>,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Serialize, Deserialize, Default)]
pub struct Config {
    pub pinned: Vec<String>,
    pub hidden: Vec<String>,
}

static APPS: Mutex<Vec<AppInfo>> = Mutex::new(Vec::new());
static VIEW_W: Mutex<i32> = Mutex::new(0);
static VIEW_H: Mutex<i32> = Mutex::new(0);
static FOCUSED: Mutex<usize> = Mutex::new(0);

fn get_string_field(env: &mut JNIEnv, obj: &JObject, name: &str) -> JniResult<String> {
    let value = env.get_field(obj, name, "Ljava/lang/String;")?.l()?;
    if value.is_null() {
        return Ok(String::new());
    }
    let string: JString = value.into();
    let text = env.get_string(&string)?.to_string_lossy().into_owned();
    Ok(text)
}

fn get_int_field(env: &mut JNIEnv, obj: &JObject, name: &str) -> JniResult<i32> {
    Ok(env.get_field(obj, name, "I")?.i()?)
}

fn get_bytes_field(env: &mut JNIEnv, obj: &JObject, name: &str) -> JniResult<Vec<u8>> {
    let value = env.get_field(obj, name, "[B")?.l()?;
    if value.is_null() {
        return Ok(Vec::new());
    }
    let array: JByteArray = value.into();
    env.convert_byte_array(&array)
}

fn java_list_to_vec(env: &mut JNIEnv, list: &JObject) -> JniResult<Vec<AppInfo>> {
    let jlist = JList::from_env(env, list)?;
    let size = jlist.size(env)?;
    let mut apps = Vec::with_capacity(size.max(0) as usize);
    for i in 0..size {
        let Some(obj) = jlist.get(env, i)? else {
            continue;
        };
        apps.push(AppInfo {
            package: get_string_field(env, &obj, "packageName")?,
            label: get_string_field(env, &obj, "label")?,
            rgba_bytes: get_bytes_field(env, &obj, "rgbaBytes")?,
            width: get_int_field(env, &obj, "width")?,
            height: get_int_field(env, &obj, "height")?,
        });
    }
    Ok(apps)
}

fn render_frame() {
    let _w = *VIEW_W.lock().unwrap();
    let _h = *VIEW_H.lock().unwrap();
    let _focused = *FOCUSED.lock().unwrap();
}

#[no_mangle]
pub extern "system" fn Java_com_example_firetvlauncher_GLSurfaceViewActivity_nativeSetApps(
    mut env: JNIEnv,
    _this: JObject,
    apps: JObject,
) {
    if let Ok(list) = java_list_to_vec(&mut env, &apps) {
        *APPS.lock().unwrap() = list;
    }
}

#[no_mangle]
pub extern "system" fn Java_com_example_firetvlauncher_GLSurfaceViewActivity_nativeOnResize(
    _env: JNIEnv,
    _this: JObject,
    width: jint,
    height: jint,
) {
    *VIEW_W.lock().unwrap() = width;
    *VIEW_H.lock().unwrap() = height;
}

#[no_mangle]
pub extern "system" fn Java_com_example_firetvlauncher_GLSurfaceViewActivity_nativeOnDpad(
    env: JNIEnv,
    _this: JObject,
    direction: jint,
    pressed: jboolean,
) -> jstring {
    if pressed == 0 {
        return ptr::null_mut();
    }
    let apps = APPS.lock().unwrap();
    if apps.is_empty() {
        return ptr::null_mut();
    }
    let count = apps.len();
    let mut focused = FOCUSED.lock().unwrap();
    match direction {
        0 if *focused > 0 => *focused -= 1,
        1 if *focused + 1 < count => *focused += 1,
        2 => *focused = (*focused + count - 1) % count,
        3 => *focused = (*focused + 1) % count,
        _ => {}
    }
    if direction == 4 {
        let package = apps[*focused].package.clone();
        drop(focused);
        drop(apps);
        return match env.new_string(package) {
            Ok(s) => s.into_raw(),
            Err(_) => ptr::null_mut(),
        };
    }
    ptr::null_mut()
}

#[no_mangle]
pub extern "system" fn Java_com_example_firetvlauncher_GLSurfaceViewActivity_nativeRenderFrame(
    _env: JNIEnv,
    _this: JObject,
) {
    render_frame();
}

pub fn process_icon(input_path: &str) -> Vec<u8> {
    let img = image::open(input_path).expect("open image");
    let resized = img.resize_exact(256, 144, image::imageops::FilterType::Lanczos3);
    resized.to_rgba8().into_raw()
}

pub fn save_cache(apps: &[AppInfo]) -> io::Result<()> {
    let bytes = bincode::serialize(apps)
        .map_err(|e| io::Error::new(io::ErrorKind::Other, e.to_string()))?;
    std::fs::write("app_cache.bin", bytes)
}

pub fn load_cache() -> io::Result<Vec<AppInfo>> {
    let bytes = std::fs::read("app_cache.bin")?;
    bincode::deserialize(&bytes).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))
}

pub fn save_config(config: &Config) -> io::Result<()> {
    let bytes = serde_json::to_vec_pretty(config)
        .map_err(|e| io::Error::new(io::ErrorKind::Other, e.to_string()))?;
    std::fs::write("config.json", bytes)
}

pub fn load_config() -> io::Result<Config> {
    match std::fs::read("config.json") {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Config::default()),
        Err(e) => Err(e),
    }
}
