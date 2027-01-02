mod font;
mod render;

use jni::{
    errors::Result as JniResult,
    objects::{JByteBuffer, JList, JObject, JString},
    sys::{jboolean, jint, jstring},
    JNIEnv,
};
use serde::{Deserialize, Serialize};
use std::io::{self, Write};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;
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
    artwork_last_used: Option<Instant>,
    artwork_required_bytes: usize,
    pub artwork_failures: u8,
    pub artwork_retry_at: Option<Instant>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AppInfo {
    pub package: String,
    pub label: String,
    pub updated_at: i64,
}

pub struct UiState {
    pub row: usize,
    pub fav_col: usize,
    pub dock_col: usize,
    pub control_open: bool,
    pub panel_t: f32,
    pub glass_light: [f32; 2],
    pub control_idx: usize,
    pub control_tabs: bool,
    pub nav_focus: bool,
    pub nav_idx: usize,
    pub hidden: Vec<String>,
    visible: Vec<usize>,
    last_artwork_window: Option<(usize, usize, Option<usize>)>,
    pub dnd: bool,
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
            glass_light: [-0.46, -0.75],
            control_idx: 0,
            control_tabs: false,
            nav_focus: false,
            nav_idx: 0,
            hidden: Vec::new(),
            visible: Vec::new(),
            last_artwork_window: None,
            dnd: false,
            dock_off: 0.0,
            anim_from_row: 0,
            anim_from_idx: 0,
            anim_started: None,
            last_frame: None,
        }
    }
}

static APPS: Mutex<Vec<AppEntry>> = Mutex::new(Vec::new());
static UI: Mutex<UiState> = Mutex::new(UiState {
    row: 0,
    fav_col: 0,
    dock_col: 0,
    control_open: false,
    panel_t: 0.0,
    glass_light: [-0.46, -0.75],
    control_idx: 0,
    control_tabs: false,
    nav_focus: false,
    nav_idx: 0,
    hidden: Vec::new(),
    visible: Vec::new(),
    last_artwork_window: None,
    dnd: false,
    dock_off: 0.0,
    anim_from_row: 0,
    anim_from_idx: 0,
    anim_started: None,
    last_frame: None,
});
static REDUCE_TRANSPARENCY: AtomicBool = AtomicBool::new(false);
static WALLPAPER: Mutex<u32> = Mutex::new(0);
static VIEW: Mutex<(i32, i32)> = Mutex::new((0, 0));
static CLOCK: Mutex<String> = Mutex::new(String::new());

type BoundaryResult<T> = Result<T, Box<dyn std::error::Error>>;

fn jni_entry<T>(
    mut env: JNIEnv,
    operation: &str,
    fallback: T,
    call: impl FnOnce(&mut JNIEnv) -> BoundaryResult<T>,
) -> T {
    let result = catch_unwind(AssertUnwindSafe(|| call(&mut env)));
    match result {
        Ok(Ok(value)) => return value,
        Ok(Err(error)) => {
            let _ = writeln!(io::stderr().lock(), "{operation}: {error}");
        }
        Err(_) => {
            let _ = writeln!(io::stderr().lock(), "{operation}: native panic contained");
        }
    }
    // JNI lookups and allocations may leave a Java exception pending.
    // Surface the failure using this method's documented fallback instead.
    if matches!(env.exception_check(), Ok(true)) {
        if let Err(error) = env.exception_clear() {
            let _ = writeln!(
                io::stderr().lock(),
                "{operation}: could not clear JNI exception: {error}"
            );
        }
    }
    fallback
}

fn valid_package(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 255
        && name.split('.').all(|part| {
            !part.is_empty() && part.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
        })
}

fn java_string(env: &mut JNIEnv, value: &JString, max_len: usize) -> BoundaryResult<String> {
    if value.is_null() {
        return Err("missing string".into());
    }
    let value = env.get_string(value)?.to_string_lossy().into_owned();
    if value.len() > max_len {
        return Err("string exceeds input limit".into());
    }
    Ok(value)
}

fn get_string_field(env: &mut JNIEnv, obj: &JObject, name: &str) -> JniResult<String> {
    let value = env.get_field(obj, name, "Ljava/lang/String;")?.l()?;
    if value.is_null() {
        return Ok(String::new());
    }
    let string: JString = value.into();
    let text = env.get_string(&string)?.to_string_lossy().into_owned();
    Ok(text)
}

fn java_list_to_vec(env: &mut JNIEnv, list: &JObject) -> BoundaryResult<Vec<AppInfo>> {
    if list.is_null() {
        return Err("missing app list".into());
    }
    let jlist = JList::from_env(env, list)?;
    let size = jlist.size(env)?;
    if !(0..=4096).contains(&size) {
        return Err("invalid app list size".into());
    }
    let mut apps = Vec::with_capacity(size as usize);
    let mut seen = std::collections::HashSet::with_capacity(size as usize);
    for i in 0..size {
        // Release temporary JNI references for each entry instead of retaining
        // thousands of references until a large app list has been converted.
        let app = env.with_local_frame(8, |env| -> JniResult<Option<AppInfo>> {
            let Some(obj) = jlist.get(env, i)? else {
                return Ok(None);
            };
            Ok(Some(AppInfo {
                package: get_string_field(env, &obj, "packageName")?,
                label: get_string_field(env, &obj, "label")?,
                updated_at: env.get_field(&obj, "updatedAt", "J")?.j()?,
            }))
        })?;
        if let Some(app) = app {
            if !valid_package(&app.package) || app.label.len() > 4096 {
                return Err("invalid app metadata".into());
            }
            if seen.insert(app.package.clone()) {
                apps.push(app);
            }
        }
    }
    Ok(apps)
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

fn focused_name<'a>(apps: &'a [AppEntry], ui: &UiState) -> Option<&'a str> {
    let index = if ui.row == 0 { ui.fav_col } else { ui.dock_col };
    ui.visible
        .get(index)
        .and_then(|&i| apps.get(i))
        .map(|app| app.package.as_str())
}

fn focused_package(apps: &[AppEntry], ui: &UiState) -> Option<String> {
    focused_name(apps, ui).map(str::to_owned)
}

fn rebuild_visible(apps: &[AppEntry], ui: &mut UiState) {
    ui.last_artwork_window = None;
    ui.visible.clear();
    ui.visible.extend(
        apps.iter()
            .enumerate()
            .filter(|(_, app)| !ui.hidden.contains(&app.package))
            .map(|(index, _)| index),
    );
}

fn replace_hidden(apps: &[AppEntry], ui: &mut UiState, hidden: Vec<String>) {
    let focused = focused_package(apps, ui);
    ui.hidden = hidden;
    refresh_visibility(apps, ui, focused.as_deref());
}

fn refresh_visibility(apps: &[AppEntry], ui: &mut UiState, focused: Option<&str>) {
    rebuild_visible(apps, ui);
    if let Some(index) =
        focused.and_then(|pkg| ui.visible.iter().position(|&i| apps[i].package == pkg))
    {
        if index < HOME_COLUMNS {
            ui.row = 0;
            ui.fav_col = index;
        } else {
            ui.row = 1;
            ui.dock_col = index;
        }
    }
    clamp_cols(ui, ui.visible.len());
}

fn invalidate_context_artwork(apps: &mut [AppEntry]) {
    for app in apps {
        // Old context names are not valid objects in the new context.
        app.tex = 0;
        app.title_tex = 0;
        reset_artwork_attempt(app);
    }
}

fn jni_string(env: &JNIEnv, value: Option<String>) -> BoundaryResult<jstring> {
    match value {
        Some(value) => Ok(env.new_string(value)?.into_raw()),
        None => Ok(ptr::null_mut()),
    }
}

fn detach_artwork(app: &mut AppEntry) -> [u32; 2] {
    let names = [app.tex, app.title_tex];
    app.tex = 0;
    app.title_tex = 0;
    reset_artwork_attempt(app);
    names
}

#[no_mangle]
pub extern "system" fn Java_com_example_firetvlauncher_GLSurfaceViewActivity_nativeOnSurfaceCreated(
    env: JNIEnv,
    _this: JObject,
) {
    jni_entry(env, "nativeOnSurfaceCreated", (), |_| {
        render::reset_gl();
        if let Ok(mut w) = WALLPAPER.lock() {
            *w = 0;
        }
        let mut apps = APPS.lock().map_err(|_| "app state unavailable")?;
        invalidate_context_artwork(&mut apps);
        Ok(())
    })
}
#[no_mangle]
pub extern "system" fn Java_com_example_firetvlauncher_GLSurfaceViewActivity_nativeSetHidden(
    env: JNIEnv,
    _this: JObject,
    value: JString,
) {
    jni_entry(env, "nativeSetHidden", (), |env| {
        let hidden: Vec<String> = serde_json::from_str(&java_string(env, &value, 1_048_576)?)?;
        if hidden.len() > 4096 || hidden.iter().any(|name| !valid_package(name)) {
            return Err("invalid hidden app list".into());
        }
        let apps = APPS.lock().map_err(|_| "app state unavailable")?;
        let mut ui = UI.lock().map_err(|_| "UI state unavailable")?;
        replace_hidden(&apps, &mut ui, hidden);
        Ok(())
    })
}
#[no_mangle]
pub extern "system" fn Java_com_example_firetvlauncher_GLSurfaceViewActivity_nativeSetDnd(
    env: JNIEnv,
    _this: JObject,
    enabled: jboolean,
) {
    jni_entry(env, "nativeSetDnd", (), |_| {
        if enabled > 1 {
            return Err("invalid DND state".into());
        }
        UI.lock().map_err(|_| "UI state unavailable")?.dnd = enabled != 0;
        Ok(())
    })
}
const MAX_ARTWORK_RETRIES: u8 = 2;
const MAX_ARTWORK_BUDGET: usize = 64 * 1024 * 1024;
static ARTWORK_BUDGET: AtomicUsize = AtomicUsize::new(10 * 1024 * 1024);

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
    app.artwork_required_bytes = 0;
    app.artwork_last_used = None;
}

#[derive(Debug, PartialEq, Eq)]
enum ArtworkRequest {
    Load(usize),
    RetryAfter(Duration),
    None,
}

fn next_artwork_request(
    apps: &[AppEntry],
    wanted: impl IntoIterator<Item = usize>,
    now: Instant,
) -> ArtworkRequest {
    let mut retry_after: Option<Duration> = None;
    for index in wanted {
        let app = &apps[index];
        if !app.artwork_attempted {
            return ArtworkRequest::Load(index);
        }
        if let Some(at) = app.artwork_retry_at {
            if at <= now {
                return ArtworkRequest::Load(index);
            }
            let delay = at.duration_since(now);
            retry_after = Some(retry_after.map_or(delay, |old| old.min(delay)));
        }
    }
    retry_after.map_or(ArtworkRequest::None, ArtworkRequest::RetryAfter)
}

fn additional_bytes(retained_icon: u32, icon_bytes: usize, title_bytes: usize) -> usize {
    if retained_icon == 0 {
        icon_bytes + title_bytes
    } else {
        title_bytes
    }
}

impl AppEntry {
    fn artwork_bytes(&self) -> usize {
        let icon = if self.tex != 0 {
            self.width as usize * self.height as usize * 4
        } else {
            0
        };
        let title = if self.title_tex != 0 {
            self.title_width as usize * self.title_height as usize
        } else {
            0
        };
        icon + title
    }
}

fn touch_artwork(apps: &mut [AppEntry], protected: &[usize], focus: Option<usize>, now: Instant) {
    for index in protected.iter().copied().chain(focus) {
        if apps[index].artwork_bytes() != 0 {
            apps[index].artwork_last_used = Some(now);
        }
    }
}

fn protected_bytes(apps: &[AppEntry], protected: &[usize], focus: Option<usize>) -> usize {
    protected
        .iter()
        .map(|&idx| apps[idx].artwork_bytes())
        .sum::<usize>()
        + focus
            .filter(|idx| protected.binary_search(idx).is_err())
            .map_or(0, |idx| apps[idx].artwork_bytes())
}

// Reserve room before uploading. A pressure callback may ask for less
// than the pinned payload: keep it and reject new admissions until it fits.
fn make_artwork_room(
    apps: &mut [AppEntry],
    protected: &[usize],
    focus: Option<usize>,
    budget: usize,
    added: usize,
) -> Vec<u32> {
    let mut total = apps.iter().map(AppEntry::artwork_bytes).sum::<usize>();
    let mut removed = Vec::new();
    let mut candidates = Vec::new();
    if total + added > budget {
        candidates.extend(
            apps.iter()
                .enumerate()
                .filter(|(i, app)| {
                    app.artwork_bytes() != 0
                        && Some(*i) != focus
                        && protected.binary_search(i).is_err()
                })
                .map(|(i, app)| (app.artwork_last_used, i)),
        );
        candidates.sort_unstable();
        for (_, index) in candidates {
            if total + added <= budget {
                break;
            }
            let app = &mut apps[index];
            total -= app.artwork_bytes();
            removed.extend([app.tex, app.title_tex].into_iter().filter(|&tex| tex != 0));
            app.tex = 0;
            app.title_tex = 0;
            reset_artwork_attempt(app);
        }
    }
    removed
}

#[no_mangle]
pub extern "system" fn Java_com_example_firetvlauncher_GLSurfaceViewActivity_nativeSetArtworkBudget(
    env: JNIEnv,
    _this: JObject,
    bytes: jint,
) {
    jni_entry(env, "nativeSetArtworkBudget", (), |_| {
        if bytes <= 0 || bytes as usize > MAX_ARTWORK_BUDGET {
            return Err("invalid artwork byte budget".into());
        }
        ARTWORK_BUDGET.store(bytes as usize, Ordering::Relaxed);
        Ok(())
    })
}

pub fn reduce_transparency() -> bool {
    REDUCE_TRANSPARENCY.load(Ordering::Relaxed)
}

#[no_mangle]
pub extern "system" fn Java_com_example_firetvlauncher_GLSurfaceViewActivity_nativeReduceTransparency(
    _env: JNIEnv,
    _this: JObject,
    reduced: jboolean,
) {
    REDUCE_TRANSPARENCY.store(reduced == 1, Ordering::Relaxed);
}

pub fn wallpaper_tex() -> u32 {
    WALLPAPER.lock().map_or(0, |t| *t)
}

#[no_mangle]
pub extern "system" fn Java_com_example_firetvlauncher_GLSurfaceViewActivity_nativeSetWallpaper(
    env: JNIEnv,
    _this: JObject,
    pixels: JByteBuffer,
    width: jint,
    height: jint,
) -> jboolean {
    jni_entry(env, "nativeSetWallpaper", 0, |env| {
        if !matches!((width, height), (1280, 720) | (1920, 1080)) {
            return Err("invalid wallpaper dimensions".into());
        }
        // GLES copies client pixels synchronously; the worker publishes an immutable buffer.
        let data = artwork_pixels(env, &pixels, width as usize * height as usize * 2)?;
        if !render::ensure_gl() {
            return Err("OpenGL not ready".into());
        }
        let tex = render::upload_wallpaper(data, width, height);
        if tex == 0 {
            return Err("wallpaper upload failed".into());
        }
        let old = {
            let mut w = WALLPAPER
                .lock()
                .map_err(|_| "wallpaper state unavailable")?;
            std::mem::replace(&mut *w, tex)
        };
        render::delete_texture(old);
        Ok(1)
    })
}

fn replace_apps(apps: &mut Vec<AppEntry>, ui: &mut UiState, infos: Vec<AppInfo>) -> Vec<u32> {
    let focused = focused_package(apps, ui);
    let mut old: std::collections::HashMap<String, AppEntry> = apps
        .drain(..)
        .map(|app| (app.package.clone(), app))
        .collect();
    let mut removed = Vec::new();
    for info in infos {
        let mut app = old.remove(&info.package).unwrap_or_else(|| AppEntry {
            package: info.package.clone(),
            label: String::new(),
            updated_at: 0,
            tex: 0,
            title_tex: 0,
            title_width: 0,
            title_height: 0,
            width: 0,
            height: 0,
            artwork_attempted: false,
            artwork_last_used: None,
            artwork_required_bytes: 0,
            artwork_failures: 0,
            artwork_retry_at: None,
        });
        if app.updated_at != info.updated_at {
            if app.tex != 0 {
                removed.push(app.tex);
            }
            if app.title_tex != 0 {
                removed.push(app.title_tex);
            }
            app.tex = 0;
            app.title_tex = 0;
            reset_artwork_attempt(&mut app);
        } else if app.label != info.label {
            if app.title_tex != 0 {
                removed.push(app.title_tex);
            }
            app.title_tex = 0;
            reset_artwork_attempt(&mut app);
        }
        app.label = info.label;
        app.updated_at = info.updated_at;
        apps.push(app);
    }
    refresh_visibility(apps, ui, focused.as_deref());
    removed.extend(
        old.into_values()
            .flat_map(|app| [app.tex, app.title_tex])
            .filter(|tex| *tex != 0),
    );
    removed
}

#[no_mangle]
pub extern "system" fn Java_com_example_firetvlauncher_GLSurfaceViewActivity_nativeSetApps(
    env: JNIEnv,
    _this: JObject,
    list: JObject,
) -> jboolean {
    jni_entry(env, "nativeSetApps", 0, |env| {
        let infos = java_list_to_vec(env, &list)?;
        let mut apps = APPS.lock().map_err(|_| "app state unavailable")?;
        let mut ui = UI.lock().map_err(|_| "UI state unavailable")?;
        let removed = replace_apps(&mut apps, &mut ui, infos);
        drop(ui);
        drop(apps);
        for tex in removed {
            render::delete_texture(tex);
        }
        Ok(1)
    })
}
#[no_mangle]
pub extern "system" fn Java_com_example_firetvlauncher_GLSurfaceViewActivity_nativeNextArtwork(
    env: JNIEnv,
    _this: JObject,
    trim: jboolean,
) -> jstring {
    jni_entry(env, "nativeNextArtwork", ptr::null_mut(), |env| {
        let mut apps = APPS.lock().map_err(|_| "app state unavailable")?;
        let mut ui = UI.lock().map_err(|_| "UI state unavailable")?;
        let window = render::visible_tiles(ui.visible.len(), ui.dock_off);
        let focus = ui
            .visible
            .get(if ui.row == 0 { ui.fav_col } else { ui.dock_col })
            .copied();
        let key = (window.start, window.end, focus);
        let window_changed = ui.last_artwork_window.replace(key) != Some(key);
        let protected = &ui.visible[window];
        let now = Instant::now();
        if window_changed {
            for (i, app) in apps.iter_mut().enumerate() {
                if app.artwork_attempted
                    && app.artwork_bytes() == 0
                    && Some(i) != focus
                    && protected.binary_search(&i).is_err()
                {
                    reset_artwork_attempt(app);
                }
            }
        }
        touch_artwork(&mut apps, protected, focus, now);
        let budget = ARTWORK_BUDGET.load(Ordering::Relaxed);
        // Upload already enforces capacity. Recheck the entire cache only on a
        // pressure event, or once when new tiles become eligible for eviction.
        let removed = if trim != 0 || window_changed {
            make_artwork_room(&mut apps, protected, focus, budget, 0)
        } else {
            Vec::new()
        };
        let available = budget.saturating_sub(protected_bytes(&apps, protected, focus));
        let candidates = focus
            .into_iter()
            .chain(protected.iter().copied().filter(|&i| Some(i) != focus))
            .filter(|&i| available > 0 && apps[i].artwork_required_bytes <= available);
        let next = match next_artwork_request(&apps, candidates, now) {
            ArtworkRequest::Load(index) => Some(apps[index].package.clone()),
            ArtworkRequest::RetryAfter(delay) => {
                Some(format!("__retry__:{}", delay.as_millis().max(1)))
            }
            ArtworkRequest::None => None,
        };
        drop(ui);
        drop(apps);
        for tex in removed {
            render::delete_texture(tex);
        }
        jni_string(env, next)
    })
}
// Kotlin owns the buffers, keeps the references live, and does not write
// them again until this synchronous GL-thread call has returned.
fn artwork_pixels<'a>(
    env: &JNIEnv,
    pixels: &'a JByteBuffer,
    bytes: usize,
) -> BoundaryResult<&'a [u8]> {
    if pixels.is_null() || env.get_direct_buffer_capacity(pixels)? != bytes {
        return Err("missing or incorrectly sized direct pixel buffer".into());
    }
    let ptr = env.get_direct_buffer_address(pixels)?;
    Ok(unsafe { std::slice::from_raw_parts(ptr, bytes) })
}

#[no_mangle]
pub extern "system" fn Java_com_example_firetvlauncher_GLSurfaceViewActivity_nativeSetFont(
    env: JNIEnv,
    _this: JObject,
    buffer: JByteBuffer,
) -> jboolean {
    jni_entry(env, "nativeSetFont", 0, |env| {
        let data = artwork_pixels(env, &buffer, 96 + 512 * 192)?;
        let (widths, pixels) = data.split_at(96);
        if widths.iter().any(|w| !(1..=30).contains(w)) {
            return Err("invalid glyph advance".into());
        }
        Ok(render::install_font(widths.try_into()?, pixels) as jboolean)
    })
}

#[no_mangle]
pub extern "system" fn Java_com_example_firetvlauncher_GLSurfaceViewActivity_nativeSetArtwork(
    env: JNIEnv,
    _this: JObject,
    package: JString,
    pixels: JByteBuffer,
    width: jint,
    height: jint,
    title_pixels: JByteBuffer,
    title_width: jint,
    title_height: jint,
) {
    jni_entry(env, "nativeSetArtwork", (), |env| {
        let package = java_string(env, &package, 255)?;
        if !valid_package(&package) {
            return Err("invalid package name".into());
        }

        let payload = (|| -> BoundaryResult<_> {
            if !matches!((width, height), (256, 144) | (192, 108)) {
                return Err("invalid icon dimensions".into());
            }
            let icon = artwork_pixels(env, &pixels, (width * height * 4) as usize)?;
            let title = if title_pixels.is_null() {
                if (title_width, title_height) != (0, 0) {
                    return Err("title size without pixels".into());
                }
                None
            } else {
                if !(1..=768).contains(&title_width) || title_height != 56 {
                    return Err("invalid title dimensions".into());
                }
                Some(artwork_pixels(
                    env,
                    &title_pixels,
                    (title_width * title_height) as usize,
                )?)
            };
            Ok((icon, title))
        })();

        let mut apps = APPS.lock().map_err(|_| "app state unavailable")?;
        let Some(index) = apps.iter().position(|app| app.package == package) else {
            return Ok(());
        };
        let ui = UI.lock().map_err(|_| "UI state unavailable")?;
        let protected = &ui.visible[render::visible_tiles(ui.visible.len(), ui.dock_off)];
        let focus = ui
            .visible
            .get(if ui.row == 0 { ui.fav_col } else { ui.dock_col })
            .copied();
        if Some(index) != focus && protected.binary_search(&index).is_err() {
            return Ok(());
        }
        let (icon, title) = match payload {
            Ok(payload) => payload,
            Err(error) => {
                artwork_failed(&mut apps[index], Instant::now());
                return Err(error);
            }
        };
        // A label-only refresh keeps the existing icon. Only admit and upload
        // the new alpha mask, even if the full tile would exceed the budget.
        let retained = apps[index].tex;
        let bytes = additional_bytes(retained, icon.len(), title.map_or(0, |pixels| pixels.len()));
        let budget = ARTWORK_BUDGET.load(Ordering::Relaxed);
        apps[index].artwork_required_bytes = bytes;
        if protected_bytes(&apps, protected, focus) + bytes > budget {
            return Ok(());
        }
        let removed = make_artwork_room(&mut apps, protected, focus, budget, bytes);
        drop(ui);
        drop(apps);
        for tex in removed {
            render::delete_texture(tex);
        }

        // Only the render thread mutates app indices or GL objects.
        // Do not hold the app lock during a driver upload.
        let upload = (|| -> BoundaryResult<(u32, u32)> {
            if !render::ensure_gl() {
                return Err("OpenGL not ready".into());
            }
            let tex = if retained != 0 {
                retained
            } else {
                render::upload_texture(icon, width, height)
            };
            if tex == 0 {
                return Err("icon upload failed".into());
            }
            let title_tex = if let Some(title) = title {
                let id = render::upload_title(title, title_width, title_height);
                if id == 0 {
                    if retained == 0 {
                        render::delete_texture(tex);
                    }
                    return Err("title upload failed".into());
                }
                id
            } else {
                0
            };
            Ok((tex, title_tex))
        })();

        let mut apps = APPS.lock().map_err(|_| "app state unavailable")?;
        let app = &mut apps[index];
        match upload {
            Ok((tex, title_tex)) => {
                let old = [app.tex, app.title_tex];
                (app.tex, app.title_tex) = (tex, title_tex);
                if retained == 0 {
                    (app.width, app.height) = (width, height);
                }
                (app.title_width, app.title_height) = (title_width, title_height);
                app.artwork_last_used = Some(Instant::now());
                artwork_succeeded(app);
                drop(apps);
                for tex in old {
                    if tex != retained {
                        render::delete_texture(tex);
                    }
                }
                Ok(())
            }
            Err(error) => {
                artwork_failed(app, Instant::now());
                Err(error)
            }
        }
    })
}

#[no_mangle]
pub extern "system" fn Java_com_example_firetvlauncher_GLSurfaceViewActivity_nativeClearArtwork(
    env: JNIEnv,
    _this: JObject,
) {
    jni_entry(env, "nativeClearArtwork", (), |_| {
        let names: Vec<_> = APPS
            .lock()
            .map_err(|_| "app state unavailable")?
            .iter_mut()
            .flat_map(detach_artwork)
            .filter(|&id| id != 0)
            .collect();
        for id in names {
            render::delete_texture(id);
        }
        Ok(())
    })
}
#[no_mangle]
pub extern "system" fn Java_com_example_firetvlauncher_GLSurfaceViewActivity_nativeInvalidateArtwork(
    env: JNIEnv,
    _this: JObject,
    package: JString,
) {
    jni_entry(env, "nativeInvalidateArtwork", (), |env| {
        let package = java_string(env, &package, 255)?;
        if !valid_package(&package) {
            return Err("invalid package name".into());
        }
        let names = APPS
            .lock()
            .map_err(|_| "app state unavailable")?
            .iter_mut()
            .find(|app| app.package == package)
            .map(detach_artwork);
        for id in names.into_iter().flatten() {
            render::delete_texture(id);
        }
        Ok(())
    })
}
#[no_mangle]
pub extern "system" fn Java_com_example_firetvlauncher_GLSurfaceViewActivity_nativeOnResize(
    env: JNIEnv,
    _this: JObject,
    width: jint,
    height: jint,
) {
    jni_entry(env, "nativeOnResize", (), |_| {
        let mut view = VIEW.lock().map_err(|_| "surface size unavailable")?;
        if width < 0 || height < 0 {
            *view = (0, 0);
            return Err("invalid surface dimensions".into());
        }
        *view = (width, height);
        Ok(())
    })
}
#[no_mangle]
pub extern "system" fn Java_com_example_firetvlauncher_GLSurfaceViewActivity_nativeSetClock(
    env: JNIEnv,
    _this: JObject,
    value: JString,
) {
    jni_entry(env, "nativeSetClock", (), |env| {
        let value = java_string(env, &value, 32)?;
        if !value
            .bytes()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || b": ,|".contains(&c))
        {
            return Err("invalid clock text".into());
        }
        *CLOCK.lock().map_err(|_| "clock state unavailable")? = value;
        Ok(())
    })
}
fn handle_dpad(apps: &[AppEntry], ui: &mut UiState, direction: jint) -> Option<String> {
    let mut result: Option<String> = None;
    let count = ui.visible.len();
    clamp_cols(ui, count);

    if ui.control_open {
        let section = render::control_section(ui.control_idx);
        let items = render::CONTROL_GROUPS[section].1;
        let pos = items.iter().position(|&i| i == ui.control_idx).unwrap_or(0);
        let section_count = render::CONTROL_GROUPS.len();
        match direction {
            0 if !ui.control_tabs => {
                if pos >= 2 {
                    ui.control_idx = items[pos - 2];
                } else {
                    ui.control_tabs = true;
                }
            }
            1 | 4 if ui.control_tabs => ui.control_tabs = false,
            1 if pos / 2 + 1 < items.len().div_ceil(2) => {
                ui.control_idx = items[(pos + 2).min(items.len() - 1)];
            }
            2 | 3 if ui.control_tabs => {
                let next = if direction == 2 {
                    (section + section_count - 1) % section_count
                } else {
                    (section + 1) % section_count
                };
                ui.control_idx = render::CONTROL_GROUPS[next].1[0];
            }
            2 if pos % 2 > 0 => ui.control_idx = items[pos - 1],
            3 if pos % 2 == 0 && pos + 1 < items.len() => ui.control_idx = items[pos + 1],
            4 => {
                let idx = ui.control_idx;
                if idx == 6 && focused_package(apps, ui).is_none() {
                    return None;
                }
                let mut action = render::CONTROLS[idx].0.to_string();
                match action.as_str() {
                    "__manage__" => {
                        action = focused_package(apps, ui).map_or_else(
                            || "__library__".to_string(),
                            |pkg| format!("__manage__:{pkg}"),
                        );
                        ui.control_open = false;
                    }
                    "__show_all__" => replace_hidden(apps, ui, Vec::new()),
                    "__hide__" => {
                        if let Some(pkg) = focused_package(apps, ui) {
                            if !ui.hidden.iter().any(|h| h == &pkg) {
                                ui.hidden.push(pkg.clone());
                            }
                            action = format!("__hide__:{pkg}");
                            rebuild_visible(apps, ui);
                            clamp_cols(ui, ui.visible.len());
                        }
                    }
                    "__power__" | "__library__" | "__search__" => {
                        ui.control_open = false;
                    }
                    _ => {}
                }
                result = Some(action);
            }
            5 if !ui.control_tabs => ui.control_tabs = true,
            5..=7 => {
                ui.control_open = false;
            }
            8 => {
                ui.control_open = false;
                ui.nav_focus = false;
                ui.row = 0;
                ui.fav_col = 0;
                ui.dock_col = 0;
            }
            _ => {}
        }
    } else if ui.nav_focus {
        match direction {
            1 | 5 => ui.nav_focus = false,
            2 => ui.nav_idx = ui.nav_idx.saturating_sub(1),
            3 => ui.nav_idx = (ui.nav_idx + 1).min(render::NAV_LABELS.len()),
            4 => match ui.nav_idx {
                0 => {
                    ui.row = 0;
                    ui.nav_focus = false;
                }
                1 if count > HOME_COLUMNS => {
                    ui.row = 1;
                    if ui.dock_col < HOME_COLUMNS {
                        ui.dock_col = (HOME_COLUMNS + ui.fav_col).min(count - 1);
                    }
                    ui.nav_focus = false;
                }
                1 | 2 => result = Some("__library__".to_string()),
                3 => result = Some("__search__".to_string()),
                4 => result = Some("__settings__".to_string()),
                _ => {}
            },
            6 | 7 => {
                ui.control_open = true;
                ui.control_tabs = false;
            }
            8 => {
                ui.nav_focus = false;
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
                    {
                        let c = ui.dock_col;
                        set_anim(ui, 1, c);
                    }
                    if ui.dock_col < HOME_COLUMNS * 2 {
                        ui.fav_col = ui.dock_col - HOME_COLUMNS;
                        ui.row = 0;
                    } else {
                        ui.dock_col -= HOME_COLUMNS;
                    }
                } else {
                    ui.nav_idx = ui.row;
                    ui.nav_focus = true;
                }
            }
            1 => {
                if ui.row == 0 && count > HOME_COLUMNS {
                    {
                        let c = ui.fav_col;
                        set_anim(ui, 0, c);
                    }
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
                    } else if ui.row == 1 && !ui.dock_col.is_multiple_of(HOME_COLUMNS) {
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
                    } else if ui.row == 1
                        && ui.dock_col + 1 < count
                        && !(ui.dock_col + 1).is_multiple_of(HOME_COLUMNS)
                    {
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
                ui.control_tabs = false;
            }
            8 => {
                {
                    let (r, c) = if ui.row == 0 {
                        (0, ui.fav_col)
                    } else {
                        (1, ui.dock_col)
                    };
                    set_anim(ui, r, c);
                }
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
    jni_entry(env, "nativeOnDpad", ptr::null_mut(), |env| {
        if !(0..=8).contains(&direction) || pressed > 1 {
            return Err("invalid remote input".into());
        }
        if pressed == 0 {
            return Ok(ptr::null_mut());
        }
        let result = {
            let apps = APPS.lock().map_err(|_| "app state unavailable")?;
            let mut ui = UI.lock().map_err(|_| "UI state unavailable")?;
            let previous = (
                ui.row,
                ui.fav_col,
                ui.dock_col,
                ui.control_idx,
                ui.control_tabs,
                ui.nav_focus,
                ui.nav_idx,
            );
            let result = handle_dpad(&apps, &mut ui, direction);
            if direction <= 3
                && previous
                    == (
                        ui.row,
                        ui.fav_col,
                        ui.dock_col,
                        ui.control_idx,
                        ui.control_tabs,
                        ui.nav_focus,
                        ui.nav_idx,
                    )
            {
                // No action and no movement: Kotlin can skip requesting a frame.
                return Ok(ptr::null_mut());
            }
            result.or_else(|| (direction <= 3).then(String::new))
        };
        jni_string(env, result)
    })
}
#[no_mangle]
pub extern "system" fn Java_com_example_firetvlauncher_GLSurfaceViewActivity_nativeRenderFrame(
    env: JNIEnv,
    _this: JObject,
) -> jint {
    jni_entry(env, "nativeRenderFrame", -1, |_| {
        let (w, h) = *VIEW.lock().map_err(|_| "surface size unavailable")?;
        match render::render_frame_gl(w, h) {
            Some(true) => Ok(1),
            Some(false) => Ok(0),
            None => Err("renderer unavailable".into()),
        }
    })
}
#[cfg(test)]
mod tests {
    use super::*;

    fn app(package: &str) -> AppEntry {
        AppEntry {
            package: package.into(),
            label: package.into(),
            updated_at: 0,
            tex: 0,
            title_tex: 0,
            title_width: 0,
            title_height: 0,
            width: 0,
            height: 0,
            artwork_attempted: false,
            artwork_last_used: None,
            artwork_required_bytes: 0,
            artwork_failures: 0,
            artwork_retry_at: None,
        }
    }

    #[test]
    fn recreated_context_forgets_old_names_and_allows_immediate_reload() {
        let mut apps = vec![app("com.example.player")];
        apps[0].tex = 14;
        apps[0].title_tex = 15;
        artwork_failed(&mut apps[0], Instant::now());
        invalidate_context_artwork(&mut apps);
        assert_eq!(apps[0].package, "com.example.player");
        assert_eq!((apps[0].tex, apps[0].title_tex), (0, 0));
        assert_eq!(
            next_artwork_request(&apps, [0], Instant::now()),
            ArtworkRequest::Load(0)
        );
    }

    #[test]
    fn hiding_the_last_app_can_be_undone() {
        let apps = vec![app("one")];
        let mut ui = UiState::default();
        rebuild_visible(&apps, &mut ui);
        handle_dpad(&apps, &mut ui, 6);
        ui.control_idx = 6;
        assert_eq!(
            handle_dpad(&apps, &mut ui, 4).as_deref(),
            Some("__hide__:one")
        );
        assert_eq!(ui.visible.len(), 0);
        ui.control_idx = 4;
        assert_eq!(
            handle_dpad(&apps, &mut ui, 4).as_deref(),
            Some("__show_all__")
        );
        assert_eq!(ui.visible.len(), 1);
    }

    #[test]
    fn navigation_skips_hidden_apps_and_clamps_after_hiding() {
        let apps = vec![app("one"), app("two"), app("three")];
        let mut ui = UiState::default();
        ui.hidden.push("two".into());
        rebuild_visible(&apps, &mut ui);
        handle_dpad(&apps, &mut ui, 3);
        assert_eq!(handle_dpad(&apps, &mut ui, 4).as_deref(), Some("three"));
        handle_dpad(&apps, &mut ui, 6);
        ui.control_idx = 6;
        assert_eq!(
            handle_dpad(&apps, &mut ui, 4).as_deref(),
            Some("__hide__:three")
        );
        assert_eq!(ui.fav_col, 0);
        assert_eq!(focused_package(&apps, &ui).as_deref(), Some("one"));
    }

    #[test]
    fn options_track_package_after_reorder_and_removal() {
        let mut apps = vec![app("a"), app("b"), app("c")];
        let mut ui = UiState::default();
        rebuild_visible(&apps, &mut ui);
        handle_dpad(&apps, &mut ui, 3);
        for (ids, expected) in [
            (vec!["b", "a", "c"], "__manage__:b"),
            (vec!["a", "c"], "__manage__:a"),
            (vec![], "__library__"),
        ] {
            replace_apps(
                &mut apps,
                &mut ui,
                ids.into_iter()
                    .map(|id| AppInfo {
                        package: id.into(),
                        label: id.into(),
                        updated_at: 1,
                    })
                    .collect(),
            );
            handle_dpad(&apps, &mut ui, 6);
            assert_eq!(handle_dpad(&apps, &mut ui, 4).as_deref(), Some(expected));
            assert!(!ui.control_open);
        }
    }

    #[test]
    fn dnd_action_does_not_assume_system_access_succeeded() {
        let mut ui = UiState {
            control_open: true,
            control_idx: 2,
            ..UiState::default()
        };
        assert_eq!(handle_dpad(&[], &mut ui, 4).as_deref(), Some("__dnd__"));
        assert!(!ui.dnd);
    }

    #[test]
    fn refresh_keeps_the_focused_package_and_reuses_its_texture() {
        let mut apps = vec![app("alpha"), app("bravo"), app("charlie")];
        apps[1].tex = 42;
        apps[1].artwork_attempted = true;
        apps[2].tex = 99;
        let mut ui = UiState {
            fav_col: 1,
            ..UiState::default()
        };
        rebuild_visible(&apps, &mut ui);
        let infos = ["aardvark", "alpha", "bravo"]
            .into_iter()
            .map(|name| AppInfo {
                package: name.into(),
                label: name.into(),
                updated_at: 0,
            })
            .collect();
        assert_eq!(replace_apps(&mut apps, &mut ui, infos), vec![99]);
        assert_eq!(focused_package(&apps, &ui).as_deref(), Some("bravo"));
        assert_eq!(apps[ui.fav_col].tex, 42);
        assert!(apps[ui.fav_col].artwork_attempted);
    }

    #[test]
    fn grid_navigation_stops_at_edges_and_handles_incomplete_rows() {
        let apps: Vec<AppEntry> = (0..14).map(|i| app(&format!("app{i}"))).collect();
        let mut ui = UiState::default();
        rebuild_visible(&apps, &mut ui);
        handle_dpad(&apps, &mut ui, 2);
        assert_eq!(focused_package(&apps, &ui).as_deref(), Some("app0"));
        for _ in 0..5 {
            handle_dpad(&apps, &mut ui, 3);
        }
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
        rebuild_visible(&apps, &mut ui);
        handle_dpad(&apps, &mut ui, 1);
        assert_eq!(focused_package(&apps, &ui).as_deref(), Some("app6"));
        let infos = (1..8)
            .map(|i| AppInfo {
                package: format!("app{i}"),
                label: format!("app{i}"),
                updated_at: 0,
            })
            .collect();
        replace_apps(&mut apps, &mut ui, infos);
        assert_eq!(ui.row, 0);
        assert_eq!(focused_package(&apps, &ui).as_deref(), Some("app6"));
    }

    #[test]
    fn restoring_hidden_apps_keeps_focus_on_the_same_package() {
        let apps: Vec<AppEntry> = (0..9).map(|i| app(&format!("app{i}"))).collect();
        let mut ui = UiState::default();
        ui.hidden.push("app0".into());
        rebuild_visible(&apps, &mut ui);
        for _ in 0..5 {
            handle_dpad(&apps, &mut ui, 3);
        }
        assert_eq!(focused_package(&apps, &ui).as_deref(), Some("app6"));
        handle_dpad(&apps, &mut ui, 6);
        ui.control_idx = 4;
        assert_eq!(
            handle_dpad(&apps, &mut ui, 4).as_deref(),
            Some("__show_all__")
        );
        assert_eq!(ui.row, 1);
        assert_eq!(focused_package(&apps, &ui).as_deref(), Some("app6"));
    }

    #[test]
    fn settings_action_keeps_control_center_open_for_return_navigation() {
        let apps = vec![app("one")];
        let mut ui = UiState::default();
        rebuild_visible(&apps, &mut ui);
        // Open App Actions, move to its tab, select Launcher, then enter the grid.
        for direction in [6, 0, 3, 1] {
            handle_dpad(&apps, &mut ui, direction);
        }
        assert_eq!(
            handle_dpad(&apps, &mut ui, 4).as_deref(),
            Some("__settings__")
        );
        assert!(ui.control_open);
        assert_eq!(focused_package(&apps, &ui).as_deref(), Some("one"));
        assert_eq!(
            handle_dpad(&apps, &mut ui, 4).as_deref(),
            Some("__settings__")
        );
        handle_dpad(&apps, &mut ui, 5);
        assert!(ui.control_open && ui.control_tabs);
        handle_dpad(&apps, &mut ui, 5);
        assert!(!ui.control_open);
        assert_eq!(focused_package(&apps, &ui).as_deref(), Some("one"));
    }

    #[test]
    fn navigation_enters_apps_and_restores_tab_focus_after_menu() {
        let apps: Vec<AppEntry> = (0..10).map(|i| app(&format!("app{i}"))).collect();
        let mut ui = UiState::default();
        rebuild_visible(&apps, &mut ui);
        for key in [0, 3, 4] {
            handle_dpad(&apps, &mut ui, key);
        }
        assert!(!ui.nav_focus);
        assert_eq!(focused_package(&apps, &ui).as_deref(), Some("app6"));
        for key in [0, 0, 3, 3, 6, 5, 5] {
            handle_dpad(&apps, &mut ui, key);
        }
        assert!(ui.nav_focus && !ui.control_open);
        assert_eq!(
            handle_dpad(&apps, &mut ui, 4).as_deref(),
            Some("__library__")
        );
        handle_dpad(&apps, &mut ui, 1);
        assert_eq!(handle_dpad(&apps, &mut ui, 4).as_deref(), Some("app0"));
    }

    #[test]
    fn control_groups_keep_every_existing_action_reachable() {
        let mut ids: Vec<_> = render::CONTROL_GROUPS
            .iter()
            .flat_map(|(_, items)| items.iter().copied())
            .collect();
        ids.sort_unstable();
        assert_eq!(ids, (0..render::CONTROLS.len()).collect::<Vec<_>>());
    }

    #[test]
    fn changing_a_label_invalidates_its_rendered_title() {
        let mut apps = vec![app("alpha")];
        apps[0].tex = 42;
        apps[0].title_tex = 43;
        apps[0].artwork_attempted = true;
        let mut ui = UiState::default();
        let removed = replace_apps(
            &mut apps,
            &mut ui,
            vec![AppInfo {
                package: "alpha".into(),
                label: "新しい名前".into(),
                updated_at: 0,
            }],
        );
        assert_eq!(removed, vec![43]);
        assert_eq!(apps[0].tex, 42);
        assert_eq!(
            additional_bytes(apps[0].tex, 192 * 108 * 4, 101 * 56),
            101 * 56
        );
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
        let removed = replace_apps(
            &mut apps,
            &mut ui,
            vec![
                AppInfo {
                    package: "alpha".into(),
                    label: "alpha".into(),
                    updated_at: 2,
                },
                AppInfo {
                    package: "bravo".into(),
                    label: "bravo".into(),
                    updated_at: 0,
                },
            ],
        );
        assert_eq!(removed, vec![42, 43]);
        assert_eq!(apps[0].tex, 0);
        assert!(!apps[0].artwork_attempted);
        assert_eq!(apps[1].tex, 44);
        assert!(apps[1].artwork_attempted);
    }

    #[test]
    fn artwork_budget_evicts_oldest_unpinned_and_counts_titles() {
        let now = Instant::now();
        let mut apps = vec![app("one"), app("two"), app("three"), app("four")];
        for (index, app) in apps.iter_mut().enumerate() {
            app.tex = index as u32 + 1;
            app.width = 192;
            app.height = 108;
            app.artwork_last_used = Some(now + Duration::from_millis(index as u64));
        }
        apps[1].title_tex = 5;
        apps[1].title_width = 384;
        apps[1].title_height = 56;
        let icon_bytes = 192 * 108 * 4;
        assert_eq!(apps[1].artwork_bytes(), icon_bytes + 384 * 56);
        let removed = make_artwork_room(&mut apps, &[0], Some(2), icon_bytes * 4, 0);
        assert_eq!(removed, vec![2, 5]);
        assert_eq!(apps[0].tex, 1);
        assert_eq!(apps[2].tex, 3);
        assert_eq!(apps[3].tex, 4);
        assert_eq!(
            make_artwork_room(&mut apps, &[0], Some(2), icon_bytes, 0),
            vec![4]
        );
        assert_eq!(protected_bytes(&apps, &[0], Some(2)), icon_bytes * 2);
    }

    #[test]
    fn visible_index_cache_tracks_hide_restore_and_package_changes() {
        let mut apps = vec![app("one"), app("two"), app("three")];
        let mut ui = UiState::default();
        rebuild_visible(&apps, &mut ui);
        handle_dpad(&apps, &mut ui, 3);
        handle_dpad(&apps, &mut ui, 6);
        ui.control_idx = 6;
        assert_eq!(
            handle_dpad(&apps, &mut ui, 4).as_deref(),
            Some("__hide__:two")
        );
        assert_eq!(ui.visible, [0, 2]);
        replace_hidden(&apps, &mut ui, Vec::new());
        assert_eq!(ui.visible, [0, 1, 2]);
        replace_apps(
            &mut apps,
            &mut ui,
            vec![AppInfo {
                package: "three".into(),
                label: "three".into(),
                updated_at: 0,
            }],
        );
        assert_eq!(ui.visible, [0]);
        assert_eq!(focused_package(&apps, &ui).as_deref(), Some("three"));
    }

    #[test]
    fn artwork_retries_are_delayed_bounded_and_reset_after_success() {
        let mut apps = vec![app("one"), app("two")];
        let now = Instant::now();
        artwork_failed(&mut apps[0], now);
        assert_eq!(
            next_artwork_request(&apps, [0, 1], now),
            ArtworkRequest::Load(1)
        );
        assert_eq!(
            next_artwork_request(&apps, [0], now),
            ArtworkRequest::RetryAfter(Duration::from_millis(500))
        );
        let second = now + Duration::from_millis(500);
        assert_eq!(
            next_artwork_request(&apps, [0], second),
            ArtworkRequest::Load(0)
        );
        artwork_failed(&mut apps[0], second);
        assert_eq!(
            next_artwork_request(&apps, [0], second),
            ArtworkRequest::RetryAfter(Duration::from_millis(1000))
        );
        artwork_failed(&mut apps[0], second + Duration::from_millis(1000));
        assert_eq!(
            next_artwork_request(&apps, [0], second + Duration::from_secs(10)),
            ArtworkRequest::None
        );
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
