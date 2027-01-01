mod font;
mod render;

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
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct AppEntry {
    pub package: String,
    pub label: String,
    pub tex: u32,
    pub width: i32,
    pub height: i32,
}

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

pub struct UiState {
    pub row: usize,
    pub fav_col: usize,
    pub dock_col: usize,
    pub control_open: bool,
    pub panel_t: f32,
    pub control_idx: usize,
    pub hidden: Vec<String>,
    pub dnd: bool,
    pub fav_off: f32,
    pub dock_off: f32,
    pub anim_from_row: usize,
    pub anim_from_idx: usize,
    pub anim_started: Option<Instant>,
}

impl Default for UiState {
    fn default() -> Self {
        UiState {
            row: 1,
            fav_col: 0,
            dock_col: 0,
            control_open: false,
            panel_t: 0.0,
            control_idx: 0,
            hidden: Vec::new(),
            dnd: false,
            fav_off: 0.0,
            dock_off: 0.0,
            anim_from_row: 1,
            anim_from_idx: 0,
            anim_started: None,
        }
    }
}

static APPS: Mutex<Vec<AppEntry>> = Mutex::new(Vec::new());
static UI: Mutex<UiState> = Mutex::new(UiState { row: 1, fav_col: 0, dock_col: 0, control_open: false, panel_t: 0.0, control_idx: 0, hidden: Vec::new(), dnd: false, fav_off: 0.0, dock_off: 0.0, anim_from_row: 1, anim_from_idx: 0, anim_started: None });
static VIEW_W: Mutex<i32> = Mutex::new(0);
static VIEW_H: Mutex<i32> = Mutex::new(0);
static CLOCK: Mutex<String> = Mutex::new(String::new());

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
        // Release temporary JNI references for each entry instead of retaining
        // thousands of references until a large app list has been converted.
        let app = env.with_local_frame(8, |env| -> JniResult<Option<AppInfo>> {
            let Some(obj) = jlist.get(env, i)? else { return Ok(None) };
            Ok(Some(AppInfo {
                package: get_string_field(env, &obj, "packageName")?,
                label: get_string_field(env, &obj, "label")?,
                rgba_bytes: get_bytes_field(env, &obj, "rgbaBytes")?,
                width: get_int_field(env, &obj, "width")?,
                height: get_int_field(env, &obj, "height")?,
            }))
        })?;
        if let Some(app) = app {
            apps.push(app);
        }
    }
    Ok(apps)
}

fn visible_count(apps: &[AppEntry], hidden: &[String]) -> usize {
    apps.iter().filter(|a| !hidden.iter().any(|h| h == &a.package)).count()
}

fn clamp_cols(ui: &mut UiState, count: usize) {
    if count == 0 {
        ui.fav_col = 0;
        ui.dock_col = 0;
        return;
    }
    let fav_max = count.min(8) - 1;
    if ui.fav_col > fav_max {
        ui.fav_col = fav_max;
    }
    if ui.dock_col > count - 1 {
        ui.dock_col = count - 1;
    }
}

fn set_anim(ui: &mut UiState, from_row: usize, from_idx: usize) {
    ui.anim_from_row = from_row;
    ui.anim_from_idx = from_idx;
    ui.anim_started = Some(Instant::now());
}

fn focused_package(apps: &[AppEntry], ui: &UiState) -> Option<String> {
    let visible: Vec<&AppEntry> = apps.iter().filter(|a| !ui.hidden.iter().any(|h| h == &a.package)).collect();
    if visible.is_empty() {
        return None;
    }
    if ui.row == 0 {
        let favs = &visible[..visible.len().min(8)];
        favs.get(ui.fav_col).map(|a| a.package.clone())
    } else {
        visible.get(ui.dock_col).map(|a| a.package.clone())
    }
}

#[no_mangle]
pub extern "system" fn Java_com_example_firetvlauncher_GLSurfaceViewActivity_nativeOnSurfaceCreated(
    _env: JNIEnv,
    _this: JObject,
) {
    render::reset_gl();
    for app in APPS.lock().unwrap().iter_mut() {
        app.tex = 0;
    }
}

#[no_mangle]
pub extern "system" fn Java_com_example_firetvlauncher_GLSurfaceViewActivity_nativeSetHidden(
    mut env: JNIEnv,
    _this: JObject,
    value: JString,
) {
    if let Ok(value) = env.get_string(&value) {
        if let Ok(hidden) = serde_json::from_str::<Vec<String>>(&value.to_string_lossy()) {
            let apps = APPS.lock().unwrap();
            let mut ui = UI.lock().unwrap();
            ui.hidden = hidden;
            let count = visible_count(&apps, &ui.hidden);
            clamp_cols(&mut ui, count);
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_com_example_firetvlauncher_GLSurfaceViewActivity_nativeSetDnd(
    _env: JNIEnv,
    _this: JObject,
    enabled: jboolean,
) {
    UI.lock().unwrap().dnd = enabled != 0;
}

#[no_mangle]
pub extern "system" fn Java_com_example_firetvlauncher_GLSurfaceViewActivity_nativeSetApps(
    mut env: JNIEnv,
    _this: JObject,
    apps: JObject,
) {
    let infos = match java_list_to_vec(&mut env, &apps) {
        Ok(v) => v,
        Err(_) => return,
    };
    render::ensure_gl();
    let mut entries: Vec<AppEntry> = Vec::with_capacity(infos.len());
    for info in infos {
        let expected = (info.width as usize).checked_mul(info.height as usize).and_then(|n| n.checked_mul(4));
        let tex = if info.width <= 0 || info.height <= 0 || expected != Some(info.rgba_bytes.len()) {
            0
        } else {
            render::upload_texture(&info.rgba_bytes, info.width, info.height)
        };
        // info.rgba_bytes dropped here right after GPU upload: CPU memory freed.
        entries.push(AppEntry {
            package: info.package,
            label: info.label,
            tex,
            width: info.width,
            height: info.height,
        });
    }
    {
        let mut guard = APPS.lock().unwrap();
        for old in guard.iter() {
            render::delete_texture(old.tex);
        }
        *guard = entries;
    }
    let apps_snapshot = APPS.lock().unwrap().clone();
    let hidden_snapshot = UI.lock().unwrap().hidden.clone();
    let meta: Vec<(String, String, i32, i32)> = apps_snapshot.iter().map(|a| (a.package.clone(), a.label.clone(), a.width, a.height)).collect();
    let _ = save_cache_meta(&meta);
    let mut ui = UI.lock().unwrap();
    let count = visible_count(&apps_snapshot, &hidden_snapshot);
    clamp_cols(&mut ui, count);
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
pub extern "system" fn Java_com_example_firetvlauncher_GLSurfaceViewActivity_nativeSetClock(
    mut env: JNIEnv,
    _this: JObject,
    value: JString,
) {
    if let Ok(s) = env.get_string(&value) {
        *CLOCK.lock().unwrap() = s.to_string_lossy().into_owned();
    }
}

fn handle_dpad(apps: &[AppEntry], ui: &mut UiState, direction: jint) -> Option<String> {
    let mut result: Option<String> = None;
    let count = visible_count(apps, &ui.hidden);
    clamp_cols(ui, count);

    if ui.control_open {
        match direction {
            0 => {
                let old = ui.control_idx;
                ui.control_idx = (ui.control_idx + render::CONTROL_ACTIONS.len() - 1) % render::CONTROL_ACTIONS.len();
                set_anim(ui, 2, old);
            }
            1 => {
                let old = ui.control_idx;
                ui.control_idx = (ui.control_idx + 1) % render::CONTROL_ACTIONS.len();
                set_anim(ui, 2, old);
            }
            4 => {
                let idx = ui.control_idx;
                let mut action = render::CONTROL_ACTIONS[idx].to_string();
                match idx {
                    4 => ui.hidden.clear(),
                    6 => {
                        if let Some(pkg) = focused_package(apps, ui) {
                            if !ui.hidden.iter().any(|h| h == &pkg) {
                                ui.hidden.push(pkg.clone());
                            }
                            action = format!("__hide__:{pkg}");
                            let new_count = visible_count(apps, &ui.hidden);
                            clamp_cols(ui, new_count);
                        }
                    }
                    7 => {
                        ui.control_open = false;
                    }
                    0 => {
                        ui.control_open = false;
                    }
                    _ => {}
                }
                result = Some(action);
            }
            5 | 6 | 7 => {
                ui.control_open = false;
            }
            8 => {
                ui.control_open = false;
                ui.row = 1;
                ui.fav_col = 0;
                ui.dock_col = 0;
            }
            _ => {}
        }
    } else {
        match direction {
            0 => {
                if ui.row == 1 && count > 0 {
                    { let c = ui.dock_col; set_anim(ui, 1, c); }
                    ui.row = 0;
                }
            }
            1 => {
                if ui.row == 0 && count > 0 {
                    { let c = ui.fav_col; set_anim(ui, 0, c); }
                    ui.row = 1;
                }
            }
            2 => {
                if count > 0 {
                    if ui.row == 0 {
                        let old = ui.fav_col;
                        let n = count.min(8);
                        ui.fav_col = (ui.fav_col + n - 1) % n;
                        set_anim(ui, 0, old);
                    } else {
                        let old = ui.dock_col;
                        ui.dock_col = (ui.dock_col + count - 1) % count;
                        set_anim(ui, 1, old);
                    }
                }
            }
            3 => {
                if count > 0 {
                    if ui.row == 0 {
                        let old = ui.fav_col;
                        let n = count.min(8);
                        ui.fav_col = (ui.fav_col + 1) % n;
                        set_anim(ui, 0, old);
                    } else {
                        let old = ui.dock_col;
                        ui.dock_col = (ui.dock_col + 1) % count;
                        set_anim(ui, 1, old);
                    }
                }
            }
            4 => {
                result = focused_package(apps, ui);
            }
            5 => {
                result = Some("__exit__".to_string());
            }
            6 | 7 => {
                ui.control_open = true;
                ui.control_idx = 0;
                set_anim(ui, 2, 0);
            }
            8 => {
                { let (r, c) = if ui.row == 0 { (0, ui.fav_col) } else { (1, ui.dock_col) }; set_anim(ui, r, c); }
                ui.row = 1;
                ui.fav_col = 0;
                ui.dock_col = 0;
            }
            _ => {}
        }
    }
    result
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
    let result = {
        let apps = APPS.lock().unwrap();
        let mut ui = UI.lock().unwrap();
        handle_dpad(&apps, &mut ui, direction)
    };
    match result {
        Some(s) => match env.new_string(s) {
            Ok(v) => v.into_raw(),
            Err(_) => ptr::null_mut(),
        },
        None => ptr::null_mut(),
    }
}

#[no_mangle]
pub extern "system" fn Java_com_example_firetvlauncher_GLSurfaceViewActivity_nativeRenderFrame(
    env: JNIEnv,
    _this: JObject,
) {
    let _ = env;
    let w = *VIEW_W.lock().unwrap();
    let h = *VIEW_H.lock().unwrap();
    if w <= 0 || h <= 0 {
        return;
    }
    let apps = APPS.lock().unwrap().clone();
    let clock = CLOCK.lock().unwrap().clone();
    let mut ui = UI.lock().unwrap();
    render::render_frame_gl(&apps, &mut ui, w, h, &clock);
}

pub fn process_icon(input_path: &str) -> Vec<u8> {
    let img = image::open(input_path).expect("open image");
    let resized = img.resize_exact(256, 144, image::imageops::FilterType::Lanczos3);
    resized.to_rgba8().into_raw()
}

pub fn save_cache_meta(meta: &[(String, String, i32, i32)]) -> io::Result<()> {
    let bytes = bincode::serialize(meta).map_err(|e| io::Error::new(io::ErrorKind::Other, e.to_string()))?;
    std::fs::write("app_cache.bin", bytes)
}

pub fn save_config(config: &Config) -> io::Result<()> {
    let bytes = serde_json::to_vec_pretty(config).map_err(|e| io::Error::new(io::ErrorKind::Other, e.to_string()))?;
    std::fs::write("config.json", bytes)
}

pub fn load_config() -> io::Result<Config> {
    match std::fs::read("config.json") {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Config::default()),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(package: &str) -> AppEntry {
        AppEntry { package: package.into(), label: package.into(), tex: 0, width: 0, height: 0 }
    }

    #[test]
    fn hiding_the_last_app_can_be_undone() {
        let apps = vec![app("one")];
        let mut ui = UiState::default();
        handle_dpad(&apps, &mut ui, 6);
        ui.control_idx = 6;
        assert_eq!(handle_dpad(&apps, &mut ui, 4).as_deref(), Some("__hide__:one"));
        assert_eq!(visible_count(&apps, &ui.hidden), 0);
        ui.control_idx = 4;
        assert_eq!(handle_dpad(&apps, &mut ui, 4).as_deref(), Some("__show_all__"));
        assert_eq!(visible_count(&apps, &ui.hidden), 1);
    }

    #[test]
    fn navigation_skips_hidden_apps_and_clamps_after_hiding() {
        let apps = vec![app("one"), app("two"), app("three")];
        let mut ui = UiState::default();
        ui.hidden.push("two".into());
        handle_dpad(&apps, &mut ui, 2);
        assert_eq!(handle_dpad(&apps, &mut ui, 4).as_deref(), Some("three"));
        handle_dpad(&apps, &mut ui, 6);
        ui.control_idx = 6;
        assert_eq!(handle_dpad(&apps, &mut ui, 4).as_deref(), Some("__hide__:three"));
        assert_eq!(ui.dock_col, 0);
        assert_eq!(focused_package(&apps, &ui).as_deref(), Some("one"));
    }

    #[test]
    fn dnd_action_does_not_assume_system_access_succeeded() {
        let mut ui = UiState::default();
        ui.control_open = true;
        ui.control_idx = 2;
        assert_eq!(handle_dpad(&[], &mut ui, 4).as_deref(), Some("__dnd__"));
        assert!(!ui.dnd);
    }
}
