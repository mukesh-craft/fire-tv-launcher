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
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct AppEntry {
    pub package: String,
    pub label: String,
    pub updated_at: i64,
    pub tex: u32,
    pub title_tex: u32,
    pub title_width: i32,
    pub title_height: i32,
    pub width: i32,
    pub height: i32,
    pub artwork_attempted: bool,
    pub artwork_failures: u8,
    pub artwork_retry_at: Option<Instant>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AppInfo {
    pub package: String,
    pub label: String,
    pub updated_at: i64,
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
    pub last_frame: Option<Instant>,
}

impl Default for UiState {
    fn default() -> Self {
        UiState {
            row: 0,
            fav_col: 0,
            dock_col: 0,
            control_open: false,
            panel_t: 0.0,
            control_idx: 0,
            hidden: Vec::new(),
            dnd: false,
            fav_off: 0.0,
            dock_off: 0.0,
            anim_from_row: 0,
            anim_from_idx: 0,
            anim_started: None,
            last_frame: None,
        }
    }
}

static APPS: Mutex<Vec<AppEntry>> = Mutex::new(Vec::new());
static UI: Mutex<UiState> = Mutex::new(UiState { row: 0, fav_col: 0, dock_col: 0, control_open: false, panel_t: 0.0, control_idx: 0, hidden: Vec::new(), dnd: false, fav_off: 0.0, dock_off: 0.0, anim_from_row: 0, anim_from_idx: 0, anim_started: None, last_frame: None });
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
                updated_at: env.get_field(&obj, "updatedAt", "J")?.j()?,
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

const HOME_COLUMNS: usize = 6;

fn clamp_cols(ui: &mut UiState, count: usize) {
    if count == 0 {
        ui.row = 0;
        ui.fav_col = 0;
        ui.dock_col = 0;
        return;
    }
    ui.fav_col = ui.fav_col.min(count.min(HOME_COLUMNS) - 1);
    if count <= HOME_COLUMNS {
        if ui.row == 1 {
            ui.fav_col = ui.dock_col.min(count - 1);
            ui.row = 0;
        }
        ui.dock_col = 0;
    } else {
        ui.dock_col = ui.dock_col.clamp(HOME_COLUMNS, count - 1);
    }
}

fn set_anim(ui: &mut UiState, from_row: usize, from_idx: usize) {
    ui.anim_from_row = from_row;
    ui.anim_from_idx = from_idx;
    ui.anim_started = Some(Instant::now());
}

fn focused_package(apps: &[AppEntry], ui: &UiState) -> Option<String> {
    let index = if ui.row == 0 { ui.fav_col } else { ui.dock_col };
    apps.iter().filter(|app| !ui.hidden.contains(&app.package))
        .nth(index).map(|app| app.package.clone())
}

fn replace_hidden(apps: &[AppEntry], ui: &mut UiState, hidden: Vec<String>) {
    let focused = focused_package(apps, ui);
    ui.hidden = hidden;
    let mut visible = apps.iter().filter(|app| !ui.hidden.contains(&app.package));
    if let Some(index) = focused.and_then(|pkg| visible.position(|app| app.package == pkg)) {
        if index < HOME_COLUMNS {
            ui.row = 0;
            ui.fav_col = index;
        } else {
            ui.row = 1;
            ui.dock_col = index;
        }
    }
    clamp_cols(ui, visible_count(apps, &ui.hidden));
}

#[no_mangle]
pub extern "system" fn Java_com_example_firetvlauncher_GLSurfaceViewActivity_nativeOnSurfaceCreated(
    _env: JNIEnv,
    _this: JObject,
) {
    render::reset_gl();
    for app in APPS.lock().unwrap().iter_mut() {
        app.tex = 0;
        app.title_tex = 0;
        app.artwork_attempted = false;
        app.artwork_failures = 0;
        app.artwork_retry_at = None;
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
            replace_hidden(&apps, &mut ui, hidden);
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

// Five visible rows. Raw icon payload: 4.22 MiB at 256x144 or 2.37 MiB at 192x108.
const MAX_ARTWORK_TEXTURES: usize = HOME_COLUMNS * 5;
const MAX_ARTWORK_RETRIES: u8 = 2;
static ARTWORK_LIMIT: AtomicUsize = AtomicUsize::new(MAX_ARTWORK_TEXTURES);

fn artwork_failed(app: &mut AppEntry, now: Instant) {
    app.artwork_attempted = true;
    if app.artwork_failures < MAX_ARTWORK_RETRIES {
        let delay_ms = 500 * (1_u64 << app.artwork_failures);
        app.artwork_failures += 1;
        app.artwork_retry_at = Some(now + Duration::from_millis(delay_ms));
    } else {
        app.artwork_retry_at = None;
    }
}

fn artwork_succeeded(app: &mut AppEntry) {
    app.artwork_attempted = true;
    app.artwork_failures = 0;
    app.artwork_retry_at = None;
}

fn reset_artwork_attempt(app: &mut AppEntry) {
    app.artwork_attempted = false;
    app.artwork_failures = 0;
    app.artwork_retry_at = None;
}

#[derive(Debug, PartialEq, Eq)]
enum ArtworkRequest {
    Load(usize),
    RetryAfter(Duration),
    None,
}

fn next_artwork_request(apps: &[AppEntry], wanted: &[usize], now: Instant) -> ArtworkRequest {
    let mut retry_after: Option<Duration> = None;
    for &index in wanted {
        let app = &apps[index];
        if !app.artwork_attempted { return ArtworkRequest::Load(index); }
        if let Some(at) = app.artwork_retry_at {
            if at <= now { return ArtworkRequest::Load(index); }
            let delay = at.duration_since(now);
            retry_after = Some(retry_after.map_or(delay, |old| old.min(delay)));
        }
    }
    retry_after.map_or(ArtworkRequest::None, ArtworkRequest::RetryAfter)
}

fn artwork_indices(apps: &[AppEntry], ui: &UiState, limit: usize) -> Vec<usize> {
    let visible: Vec<usize> = apps.iter().enumerate()
        .filter(|(_, app)| !ui.hidden.iter().any(|h| h == &app.package))
        .map(|(i, _)| i).collect();
    let mut wanted = Vec::new();
    let limit = limit.clamp(1, MAX_ARTWORK_TEXTURES);
    let mut add = |index: usize| {
        if wanted.len() < limit && !wanted.contains(&index) {
            wanted.push(index);
        }
    };
    let focused = if ui.row == 0 { ui.fav_col } else { ui.dock_col };
    if let Some(&index) = visible.get(focused) { add(index); }
    // Under pressure prefer the focus row and its neighbours over distant
    // rows. Never pin the top row while it is outside the viewport.
    let row = focused / HOME_COLUMNS;
    let mut add_row = |r: usize| {
        for &index in visible.iter().skip(r * HOME_COLUMNS).take(HOME_COLUMNS) {
            add(index);
        }
    };
    add_row(row);
    if row > 0 { add_row(row - 1); }
    for r in 0..visible.len().div_ceil(HOME_COLUMNS) {
        let y = render::row_center(r) - ui.dock_off;
        let half = render::TILE_HEIGHT * 0.5;
        if y + half >= 0.0 && y - half <= render::DESIGN_H { add_row(r); }
    }
    if row > 0 { add_row(row + 1); }
    wanted
}

fn evict_artwork(apps: &mut [AppEntry], wanted: &[usize]) -> Vec<u32> {
    let mut removed = Vec::new();
    for (index, app) in apps.iter_mut().enumerate() {
        if (app.artwork_attempted || app.tex != 0 || app.title_tex != 0) && !wanted.contains(&index) {
            if app.tex != 0 { removed.push(app.tex); }
            if app.title_tex != 0 { removed.push(app.title_tex); }
            app.tex = 0;
            app.title_tex = 0;
            reset_artwork_attempt(app);
        }
    }
    removed
}

#[no_mangle]
pub extern "system" fn Java_com_example_firetvlauncher_GLSurfaceViewActivity_nativeSetArtworkLimit(
    _env: JNIEnv,
    _this: JObject,
    limit: jint,
) {
    ARTWORK_LIMIT.store((limit.max(1) as usize).min(MAX_ARTWORK_TEXTURES), Ordering::Relaxed);
}

fn replace_apps(apps: &mut Vec<AppEntry>, ui: &mut UiState, infos: Vec<AppInfo>) -> Vec<u32> {
    let old_visible: Vec<&AppEntry> = apps.iter()
        .filter(|app| !ui.hidden.iter().any(|h| h == &app.package)).collect();
    let focused_index = if ui.row == 0 { ui.fav_col } else { ui.dock_col };
    let focused = old_visible.get(focused_index).map(|app| app.package.clone());
    let mut old: std::collections::HashMap<String, AppEntry> = std::mem::take(apps)
        .into_iter().map(|app| (app.package.clone(), app)).collect();
    let mut removed = Vec::new();
    for info in infos {
        let mut app = old.remove(&info.package).unwrap_or_else(|| AppEntry {
            package: info.package.clone(), label: String::new(), updated_at: 0, tex: 0,
            title_tex: 0, title_width: 0, title_height: 0,
            width: 0, height: 0, artwork_attempted: false, artwork_failures: 0, artwork_retry_at: None,
        });
        if app.updated_at != info.updated_at {
            if app.tex != 0 { removed.push(app.tex); }
            if app.title_tex != 0 { removed.push(app.title_tex); }
            app.tex = 0;
            app.title_tex = 0;
            reset_artwork_attempt(&mut app);
        } else if app.label != info.label {
            if app.title_tex != 0 { removed.push(app.title_tex); }
            app.title_tex = 0;
            reset_artwork_attempt(&mut app);
        }
        app.label = info.label;
        app.updated_at = info.updated_at;
        apps.push(app);
    }
    let visible: Vec<&AppEntry> = apps.iter()
        .filter(|app| !ui.hidden.iter().any(|h| h == &app.package)).collect();
    if let Some(index) = focused.as_ref().and_then(|pkg| visible.iter().position(|app| &app.package == pkg)) {
        if index < HOME_COLUMNS {
            ui.row = 0;
            ui.fav_col = index;
        } else {
            ui.row = 1;
            ui.dock_col = index;
        }
    }
    clamp_cols(ui, visible.len());
    removed.extend(old.into_values().flat_map(|app| [app.tex, app.title_tex]).filter(|tex| *tex != 0));
    removed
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
    let mut apps = APPS.lock().unwrap();
    let mut ui = UI.lock().unwrap();
    let removed = replace_apps(&mut apps, &mut ui, infos);
    drop(ui);
    drop(apps);
    for tex in removed {
        render::delete_texture(tex);
    }
}

#[no_mangle]
pub extern "system" fn Java_com_example_firetvlauncher_GLSurfaceViewActivity_nativeNextArtwork(
    env: JNIEnv,
    _this: JObject,
) -> jstring {
    let mut apps = APPS.lock().unwrap();
    let ui = UI.lock().unwrap();
    let wanted = artwork_indices(&apps, &ui, ARTWORK_LIMIT.load(Ordering::Relaxed));
    drop(ui);
    let removed = evict_artwork(&mut apps, &wanted);
    let next = match next_artwork_request(&apps, &wanted, Instant::now()) {
        ArtworkRequest::Load(index) => Some(apps[index].package.clone()),
        ArtworkRequest::RetryAfter(delay) => Some(format!("__retry__:{}", delay.as_millis().max(1))),
        ArtworkRequest::None => None,
    };
    drop(apps);
    for tex in removed { render::delete_texture(tex); }
    next.and_then(|value| env.new_string(value).ok()).map_or(ptr::null_mut(), |s| s.into_raw())
}

#[no_mangle]
pub extern "system" fn Java_com_example_firetvlauncher_GLSurfaceViewActivity_nativeSetArtwork(
    mut env: JNIEnv,
    _this: JObject,
    package: JString,
    bytes: JByteArray,
    width: jint,
    height: jint,
    title_bytes: JByteArray,
    title_width: jint,
    title_height: jint,
) {
    let package = match env.get_string(&package) {
        Ok(s) => s.to_string_lossy().into_owned(),
        Err(_) => return,
    };
    let mut apps = APPS.lock().unwrap();
    let ui = UI.lock().unwrap();
    let Some(index) = apps.iter().position(|app| app.package == package) else { return };
    let wanted = artwork_indices(&apps, &ui, ARTWORK_LIMIT.load(Ordering::Relaxed));
    drop(ui);
    if !wanted.contains(&index) { return; }
    for tex in evict_artwork(&mut apps, &wanted) { render::delete_texture(tex); }
    let app = &mut apps[index];
    let expected = (width as usize).checked_mul(height as usize).and_then(|n| n.checked_mul(4));
    if bytes.is_null() || !matches!((width, height), (256, 144) | (192, 108))
        || env.get_array_length(&bytes).ok().map(|n| n as usize) != expected {
        artwork_failed(app, Instant::now());
        return;
    }
    let rgba = match env.convert_byte_array(&bytes) {
        Ok(rgba) => rgba,
        Err(_) => { artwork_failed(app, Instant::now()); return; }
    };
    if !render::ensure_gl() { artwork_failed(app, Instant::now()); return; }
    render::delete_texture(app.tex);
    render::delete_texture(app.title_tex);
    app.title_tex = 0;
    app.tex = render::upload_texture(&rgba, width, height);
    if app.tex == 0 {
        ARTWORK_LIMIT.fetch_min(16, Ordering::Relaxed);
        artwork_failed(app, Instant::now());
        return;
    }
    app.width = width;
    app.height = height;
    if !title_bytes.is_null() {
        if !(1..=768).contains(&title_width) || title_height != 56 {
            artwork_failed(app, Instant::now());
            return;
        }
        let expected = (title_width as usize) * (title_height as usize) * 4;
        if env.get_array_length(&title_bytes).ok().map(|n| n as usize) != Some(expected) {
            artwork_failed(app, Instant::now());
            return;
        }
        let title_rgba = match env.convert_byte_array(&title_bytes) {
            Ok(rgba) => rgba,
            Err(_) => { artwork_failed(app, Instant::now()); return; }
        };
        app.title_tex = render::upload_texture(&title_rgba, title_width, title_height);
        if app.title_tex == 0 {
            ARTWORK_LIMIT.fetch_min(16, Ordering::Relaxed);
            artwork_failed(app, Instant::now());
            return;
        }
        app.title_width = title_width;
        app.title_height = title_height;
    }
    artwork_succeeded(app);
}

#[no_mangle]
pub extern "system" fn Java_com_example_firetvlauncher_GLSurfaceViewActivity_nativeClearArtwork(
    _env: JNIEnv,
    _this: JObject,
) {
    let mut apps = APPS.lock().unwrap();
    for app in apps.iter_mut() {
        render::delete_texture(app.tex);
        render::delete_texture(app.title_tex);
        app.tex = 0;
        app.title_tex = 0;
        reset_artwork_attempt(app);
    }
}

#[no_mangle]
pub extern "system" fn Java_com_example_firetvlauncher_GLSurfaceViewActivity_nativeInvalidateArtwork(
    mut env: JNIEnv,
    _this: JObject,
    package: JString,
) {
    let package = match env.get_string(&package) {
        Ok(s) => s.to_string_lossy().into_owned(),
        Err(_) => return,
    };
    if let Some(app) = APPS.lock().unwrap().iter_mut().find(|app| app.package == package) {
        render::delete_texture(app.tex);
        render::delete_texture(app.title_tex);
        app.tex = 0;
        app.title_tex = 0;
        reset_artwork_attempt(app);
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
                    4 => replace_hidden(apps, ui, Vec::new()),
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
                ui.row = 0;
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
                    if ui.dock_col < HOME_COLUMNS * 2 {
                        ui.fav_col = ui.dock_col - HOME_COLUMNS;
                        ui.row = 0;
                    } else {
                        ui.dock_col -= HOME_COLUMNS;
                    }
                }
            }
            1 => {
                if ui.row == 0 && count > HOME_COLUMNS {
                    { let c = ui.fav_col; set_anim(ui, 0, c); }
                    ui.dock_col = (HOME_COLUMNS + ui.fav_col).min(count - 1);
                    ui.row = 1;
                } else if ui.row == 1 && ui.dock_col / HOME_COLUMNS < (count - 1) / HOME_COLUMNS {
                    let old = ui.dock_col;
                    ui.dock_col = (ui.dock_col + HOME_COLUMNS).min(count - 1);
                    set_anim(ui, 1, old);
                }
            }
            2 => {
                if count > 0 {
                    if ui.row == 0 && ui.fav_col > 0 {
                        let old = ui.fav_col;
                        ui.fav_col -= 1;
                        set_anim(ui, 0, old);
                    } else if ui.row == 1 && ui.dock_col % HOME_COLUMNS > 0 {
                        let old = ui.dock_col;
                        ui.dock_col -= 1;
                        set_anim(ui, 1, old);
                    }
                }
            }
            3 => {
                if count > 0 {
                    if ui.row == 0 && ui.fav_col + 1 < count.min(HOME_COLUMNS) {
                        let old = ui.fav_col;
                        ui.fav_col += 1;
                        set_anim(ui, 0, old);
                    } else if ui.row == 1 && ui.dock_col + 1 < count && (ui.dock_col + 1) % HOME_COLUMNS != 0 {
                        let old = ui.dock_col;
                        ui.dock_col += 1;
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
                ui.row = 0;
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
) -> jint {
    let _ = env;
    let w = *VIEW_W.lock().unwrap();
    let h = *VIEW_H.lock().unwrap();
    if w <= 0 || h <= 0 {
        return 0;
    }
    match render::render_frame_gl(w, h) {
        Some(true) => 1,
        Some(false) => 0,
        None => -1,
    }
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
        AppEntry { package: package.into(), label: package.into(), updated_at: 0, tex: 0, title_tex: 0, title_width: 0, title_height: 0, width: 0, height: 0, artwork_attempted: false, artwork_failures: 0, artwork_retry_at: None }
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
        handle_dpad(&apps, &mut ui, 3);
        assert_eq!(handle_dpad(&apps, &mut ui, 4).as_deref(), Some("three"));
        handle_dpad(&apps, &mut ui, 6);
        ui.control_idx = 6;
        assert_eq!(handle_dpad(&apps, &mut ui, 4).as_deref(), Some("__hide__:three"));
        assert_eq!(ui.fav_col, 0);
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

    #[test]
    fn refresh_keeps_the_focused_package_and_reuses_its_texture() {
        let mut apps = vec![app("alpha"), app("bravo"), app("charlie")];
        apps[1].tex = 42;
        apps[1].artwork_attempted = true;
        apps[2].tex = 99;
        let mut ui = UiState::default();
        ui.fav_col = 1;
        let infos = ["aardvark", "alpha", "bravo"].into_iter().map(|name| AppInfo {
            package: name.into(), label: name.into(), updated_at: 0,
        }).collect();
        assert_eq!(replace_apps(&mut apps, &mut ui, infos), vec![99]);
        assert_eq!(focused_package(&apps, &ui).as_deref(), Some("bravo"));
        assert_eq!(apps[ui.fav_col].tex, 42);
        assert!(apps[ui.fav_col].artwork_attempted);
    }

    #[test]
    fn grid_navigation_stops_at_edges_and_handles_incomplete_rows() {
        let apps: Vec<AppEntry> = (0..14).map(|i| app(&format!("app{i}"))).collect();
        let mut ui = UiState::default();
        handle_dpad(&apps, &mut ui, 2);
        assert_eq!(focused_package(&apps, &ui).as_deref(), Some("app0"));
        for _ in 0..5 { handle_dpad(&apps, &mut ui, 3); }
        handle_dpad(&apps, &mut ui, 3);
        assert_eq!(focused_package(&apps, &ui).as_deref(), Some("app5"));
        handle_dpad(&apps, &mut ui, 1);
        assert_eq!(focused_package(&apps, &ui).as_deref(), Some("app11"));
        handle_dpad(&apps, &mut ui, 3);
        assert_eq!(focused_package(&apps, &ui).as_deref(), Some("app11"));
        handle_dpad(&apps, &mut ui, 1);
        assert_eq!(focused_package(&apps, &ui).as_deref(), Some("app13"));
        handle_dpad(&apps, &mut ui, 0);
        assert_eq!(focused_package(&apps, &ui).as_deref(), Some("app7"));
        handle_dpad(&apps, &mut ui, 0);
        assert_eq!(focused_package(&apps, &ui).as_deref(), Some("app1"));
    }

    #[test]
    fn refresh_preserves_focus_when_an_app_moves_between_grid_and_top_row() {
        let mut apps: Vec<AppEntry> = (0..8).map(|i| app(&format!("app{i}"))).collect();
        let mut ui = UiState::default();
        handle_dpad(&apps, &mut ui, 1);
        assert_eq!(focused_package(&apps, &ui).as_deref(), Some("app6"));
        let infos = (1..8).map(|i| AppInfo { package: format!("app{i}"), label: format!("app{i}"), updated_at: 0 }).collect();
        replace_apps(&mut apps, &mut ui, infos);
        assert_eq!(ui.row, 0);
        assert_eq!(focused_package(&apps, &ui).as_deref(), Some("app6"));
    }

    #[test]
    fn restoring_hidden_apps_keeps_focus_on_the_same_package() {
        let apps: Vec<AppEntry> = (0..9).map(|i| app(&format!("app{i}"))).collect();
        let mut ui = UiState::default();
        ui.hidden.push("app0".into());
        for _ in 0..5 { handle_dpad(&apps, &mut ui, 3); }
        assert_eq!(focused_package(&apps, &ui).as_deref(), Some("app6"));
        handle_dpad(&apps, &mut ui, 6);
        ui.control_idx = 4;
        assert_eq!(handle_dpad(&apps, &mut ui, 4).as_deref(), Some("__show_all__"));
        assert_eq!(ui.row, 1);
        assert_eq!(focused_package(&apps, &ui).as_deref(), Some("app6"));
    }

    #[test]
    fn settings_action_keeps_control_center_open_for_return_navigation() {
        let apps = vec![app("one")];
        let mut ui = UiState::default();
        handle_dpad(&apps, &mut ui, 6);
        handle_dpad(&apps, &mut ui, 0);
        assert_eq!(handle_dpad(&apps, &mut ui, 4).as_deref(), Some("__settings__"));
        assert!(ui.control_open);
        assert_eq!(focused_package(&apps, &ui).as_deref(), Some("one"));
        assert_eq!(handle_dpad(&apps, &mut ui, 4).as_deref(), Some("__settings__"));
        handle_dpad(&apps, &mut ui, 5);
        assert!(!ui.control_open);
    }

    #[test]
    fn changing_a_label_invalidates_its_rendered_title() {
        let mut apps = vec![app("alpha")];
        apps[0].tex = 42;
        apps[0].title_tex = 43;
        apps[0].artwork_attempted = true;
        let mut ui = UiState::default();
        let removed = replace_apps(&mut apps, &mut ui, vec![AppInfo {
            package: "alpha".into(), label: "新しい名前".into(), updated_at: 0,
        }]);
        assert_eq!(removed, vec![43]);
        assert_eq!(apps[0].tex, 42);
        assert_eq!(apps[0].title_tex, 0);
        assert!(!apps[0].artwork_attempted);
    }

    #[test]
    fn updating_an_app_invalidates_only_its_artwork() {
        let mut apps = vec![app("alpha"), app("bravo")];
        apps[0].updated_at = 1;
        apps[0].tex = 42;
        apps[0].title_tex = 43;
        apps[0].artwork_attempted = true;
        apps[1].tex = 44;
        apps[1].artwork_attempted = true;
        let mut ui = UiState::default();
        let removed = replace_apps(&mut apps, &mut ui, vec![
            AppInfo { package: "alpha".into(), label: "alpha".into(), updated_at: 2 },
            AppInfo { package: "bravo".into(), label: "bravo".into(), updated_at: 0 },
        ]);
        assert_eq!(removed, vec![42, 43]);
        assert_eq!(apps[0].tex, 0);
        assert!(!apps[0].artwork_attempted);
        assert_eq!(apps[1].tex, 44);
        assert!(apps[1].artwork_attempted);
    }

    #[test]
    fn artwork_window_is_bounded_and_evicts_offscreen_textures() {
        let mut apps: Vec<AppEntry> = (0..100).map(|i| app(&format!("app{i}"))).collect();
        for (i, app) in apps.iter_mut().enumerate() {
            app.tex = i as u32 + 1;
            app.artwork_attempted = true;
        }
        apps[0].title_tex = 101;
        let mut ui = UiState::default();
        ui.row = 1;
        ui.dock_col = 70;
        ui.dock_off = 260.0 + ((70 - HOME_COLUMNS) / HOME_COLUMNS) as f32 * render::GRID_STEP;
        ui.hidden.push("app0".into());
        let wanted = artwork_indices(&apps, &ui, 16);
        assert!(wanted.len() <= 16);
        assert!(wanted.contains(&71)); // index 70 among visible apps
        assert!(!wanted.contains(&0));
        assert!(!wanted.contains(&1)); // top row is far offscreen
        assert!((67..=72).all(|index| wanted.contains(&index)));
        let removed = evict_artwork(&mut apps, &wanted);
        assert_eq!(removed.len(), 101 - wanted.len());
        assert!(removed.contains(&101));
        assert_eq!(apps.iter().filter(|app| app.tex != 0).count(), wanted.len());
        assert!(!apps[0].artwork_attempted);
    }

    #[test]
    fn failed_artwork_can_retry_after_leaving_the_cache_window() {
        let mut apps = vec![app("one"), app("two")];
        apps[0].artwork_attempted = true;
        assert!(evict_artwork(&mut apps, &[1]).is_empty());
        assert!(!apps[0].artwork_attempted);
    }

    #[test]
    fn artwork_retries_are_delayed_bounded_and_reset_after_success() {
        let mut apps = vec![app("one"), app("two")];
        let now = Instant::now();
        artwork_failed(&mut apps[0], now);
        assert_eq!(next_artwork_request(&apps, &[0, 1], now), ArtworkRequest::Load(1));
        assert_eq!(next_artwork_request(&apps, &[0], now), ArtworkRequest::RetryAfter(Duration::from_millis(500)));
        let second = now + Duration::from_millis(500);
        assert_eq!(next_artwork_request(&apps, &[0], second), ArtworkRequest::Load(0));
        artwork_failed(&mut apps[0], second);
        assert_eq!(next_artwork_request(&apps, &[0], second), ArtworkRequest::RetryAfter(Duration::from_millis(1000)));
        artwork_failed(&mut apps[0], second + Duration::from_millis(1000));
        assert_eq!(next_artwork_request(&apps, &[0], second + Duration::from_secs(10)), ArtworkRequest::None);
        artwork_succeeded(&mut apps[0]);
        assert_eq!(apps[0].artwork_failures, 0);
        assert_eq!(apps[0].artwork_retry_at, None);
    }

    #[cfg(not(target_os = "android"))]
    #[test]
    fn missing_graphics_functions_return_a_fallback_signal() {
        assert_eq!(render::render_frame_gl(1280, 720), None);
    }
}
