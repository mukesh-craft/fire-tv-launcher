use crate::font;
use crate::{AppEntry, UiState};
use std::ffi::CString;
use std::mem;
use std::os::raw::{c_char, c_void};
use std::ptr;
use std::sync::Mutex;
use std::time::Instant;
#[cfg(target_os = "android")]
use std::sync::OnceLock;

pub const DESIGN_W: f32 = 1920.0;
pub const DESIGN_H: f32 = 1080.0;
pub const CONTROL_ACTIONS: [&str; 8] = [
    "__power__", "__wifi__", "__dnd__", "__audio__", "__show_all__", "__firefox__", "__hide__", "__settings__",
];
pub const CONTROL_LABELS: [&str; 8] = [
    "Power Off", "Wi-Fi Settings", "Do Not Disturb", "Audio Output", "Show Hidden Apps", "Firefox", "Hide Focused App", "Fire TV Settings",
];
pub const CONTROL_GLYPHS: [&str; 8] = ["P", "W", "D", "A", "R", "F", "H", "X"];

const FONT_TEX: u32 = u32::MAX;

#[repr(C)]
#[derive(Clone, Copy)]
struct Vert {
    pos: [f32; 2],
    uv: [f32; 2],
    local: [f32; 2],
    size: [f32; 2],
    params: [f32; 3],
    color: [f32; 4],
}

struct GlState {
    program: u32,
    vbo: u32,
    font_tex: u32,
    dummy_tex: u32,
    u_viewport: i32,
}

static GLSTATE: Mutex<Option<GlState>> = Mutex::new(None);

#[cfg(target_os = "android")]
extern "system" {
    fn eglGetProcAddress(name: *const c_char) -> *mut c_void;
}

#[cfg(target_os = "android")]
#[link(name = "dl")]
extern "C" {
    fn dlopen(name: *const c_char, flags: i32) -> *mut c_void;
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
}

fn load_gl() {
    gl::load_with(|name| {
        #[cfg(target_os = "android")]
        {
            let c = CString::new(name).unwrap();
            unsafe {
                let proc = eglGetProcAddress(c.as_ptr());
                if !proc.is_null() {
                    proc as *const c_void
                } else {
                    // EGL implementations need not expose core GLES functions.
                    static GLES_LIBRARY: OnceLock<usize> = OnceLock::new();
                    let handle = *GLES_LIBRARY.get_or_init(|| dlopen(c"libGLESv2.so".as_ptr(), 2) as usize);
                    if handle == 0 { ptr::null() } else { dlsym(handle as *mut c_void, c.as_ptr()) as *const c_void }
                }
            }
        }
        #[cfg(not(target_os = "android"))]
        {
            let _ = name;
            ptr::null()
        }
    });
}

fn compile_shader(kind: u32, src: &str) -> u32 {
    unsafe {
        let shader = gl::CreateShader(kind);
        let c = CString::new(src).unwrap();
        gl::ShaderSource(shader, 1, &c.as_ptr(), ptr::null());
        gl::CompileShader(shader);
        let mut ok: i32 = 0;
        gl::GetShaderiv(shader, gl::COMPILE_STATUS, &mut ok);
        if ok == 0 {
            let mut len: i32 = 0;
            gl::GetShaderiv(shader, gl::INFO_LOG_LENGTH, &mut len);
            let mut log = vec![0u8; len.max(1) as usize];
            gl::GetShaderInfoLog(shader, len, ptr::null_mut(), log.as_mut_ptr().cast::<c_char>());
            eprintln!("shader error: {}", String::from_utf8_lossy(&log));
            gl::DeleteShader(shader);
            return 0;
        }
        shader
    }
}

fn make_texture(rgba: &[u8], w: i32, h: i32) -> u32 {
    unsafe {
        for _ in 0..8 {
            if gl::GetError() == gl::NO_ERROR { break; }
        }
        let mut tex: u32 = 0;
        gl::GenTextures(1, &mut tex);
        gl::BindTexture(gl::TEXTURE_2D, tex);
        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, gl::LINEAR as i32);
        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MAG_FILTER, gl::LINEAR as i32);
        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_S, gl::CLAMP_TO_EDGE as i32);
        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_T, gl::CLAMP_TO_EDGE as i32);
        gl::TexImage2D(gl::TEXTURE_2D, 0, gl::RGBA as i32, w, h, 0, gl::RGBA, gl::UNSIGNED_BYTE, rgba.as_ptr().cast::<c_void>());
        if gl::GetError() != gl::NO_ERROR {
            gl::DeleteTextures(1, &tex);
            return 0;
        }
        tex
    }
}

pub fn upload_texture(rgba: &[u8], w: i32, h: i32) -> u32 {
    make_texture(rgba, w, h)
}

// GL objects belong to an EGL context and must not be reused after it is lost.
pub fn reset_gl() {
    *GLSTATE.lock().unwrap() = None;
}

pub fn delete_texture(tex: u32) {
    if tex != 0 {
        unsafe { gl::DeleteTextures(1, &tex) };
    }
}

fn ensure_gl_locked(slot: &mut Option<GlState>) -> bool {
    if slot.is_some() {
        return true;
    }
    load_gl();
    if !(gl::CreateShader::is_loaded() && gl::ShaderSource::is_loaded()
        && gl::CompileShader::is_loaded() && gl::GetShaderiv::is_loaded()
        && gl::GetShaderInfoLog::is_loaded() && gl::DeleteShader::is_loaded()
        && gl::CreateProgram::is_loaded() && gl::AttachShader::is_loaded()
        && gl::BindAttribLocation::is_loaded() && gl::LinkProgram::is_loaded()
        && gl::GetProgramiv::is_loaded() && gl::GetProgramInfoLog::is_loaded()
        && gl::DeleteProgram::is_loaded() && gl::GenBuffers::is_loaded()
        && gl::DeleteBuffers::is_loaded() && gl::GetUniformLocation::is_loaded()
        && gl::GenTextures::is_loaded() && gl::BindTexture::is_loaded()
        && gl::TexParameteri::is_loaded() && gl::TexImage2D::is_loaded()
        && gl::DeleteTextures::is_loaded() && gl::GetError::is_loaded()
        && gl::Enable::is_loaded() && gl::BlendFunc::is_loaded() && gl::Disable::is_loaded()
        && gl::Viewport::is_loaded() && gl::ClearColor::is_loaded() && gl::Clear::is_loaded()
        && gl::UseProgram::is_loaded() && gl::Uniform2f::is_loaded()
        && gl::BindBuffer::is_loaded() && gl::BufferData::is_loaded()
        && gl::EnableVertexAttribArray::is_loaded() && gl::VertexAttribPointer::is_loaded()
        && gl::DrawArrays::is_loaded()) {
        eprintln!("OpenGL ES functions are unavailable");
        return false;
    }
    const VS: &str = "
        attribute vec2 a_pos;
        attribute vec2 a_uv;
        attribute vec2 a_local;
        attribute vec2 a_size;
        attribute vec3 a_params;
        attribute vec4 a_color;
        uniform vec2 u_viewport;
        varying vec2 v_uv;
        varying vec2 v_local;
        varying vec2 v_size;
        varying vec4 v_color;
        varying vec3 v_params;
        void main() {
            v_uv = a_uv;
            v_local = a_local;
            v_size = a_size;
            v_params = a_params;
            v_color = a_color;
            vec2 ndc = vec2(a_pos.x / u_viewport.x * 2.0 - 1.0, 1.0 - a_pos.y / u_viewport.y * 2.0);
            gl_Position = vec4(ndc, 0.0, 1.0);
        }
    ";
    const FS: &str = "
        precision mediump float;
        varying vec2 v_uv;
        varying vec2 v_local;
        varying vec2 v_size;
        varying vec4 v_color;
        varying vec3 v_params;
        uniform sampler2D u_tex;
        void main() {
            float radius = v_params.x;
            float mode = v_params.y;
            vec3 col = v_color.rgb;
            float alpha = v_color.a;
            if (mode < 0.5) {
                vec4 t = texture2D(u_tex, v_uv);
                col = t.rgb;
                alpha = v_color.a * t.a;
            } else if (mode < 1.5) {
            } else if (mode < 2.5) {
                vec4 t = texture2D(u_tex, v_uv);
                col = v_color.rgb;
                alpha = v_color.a * t.a;
            } else {
                vec4 t = texture2D(u_tex, v_uv);
                float bottom = smoothstep(-v_size.y * 0.10, v_size.y * 0.50, v_local.y);
                float top = smoothstep(-v_size.y * 0.50, -v_size.y * 0.12, v_local.y);
                float f = mix(1.02, 0.34, bottom) * mix(0.72, 1.0, top);
                col = t.rgb * f;
                alpha = 1.0;
            }
            if (mode < 2.5) {
                vec2 half_size = v_size * 0.5;
                vec2 q = abs(v_local) - half_size + vec2(radius);
                float sdf = length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0) - radius;
                float aa = 1.0 - smoothstep(-0.75, 0.75, sdf);
                if (aa * alpha < 0.003) {
                    discard;
                }
                alpha *= aa;
                if (mode < 1.5) {
                    float border = smoothstep(-3.0, 0.0, sdf);
                    float topness = 1.0 - smoothstep(-half_size.y, half_size.y, v_local.y);
                    float diag = 1.0 - smoothstep(0.0, 0.85, abs((v_local.x + v_local.y) / max(v_size.x, v_size.y)));
                    float sheen = border * (0.10 + 0.16 * topness) + diag * 0.045 * (1.0 - border);
                    col += vec3(sheen) * (1.0 - col);
                    col = mix(col, vec3(1.0), border * 0.10);
                }
            }
            gl_FragColor = vec4(col, alpha);
        }
    ";
    unsafe {
        let vs = compile_shader(gl::VERTEX_SHADER, VS);
        let fs = compile_shader(gl::FRAGMENT_SHADER, FS);
        if vs == 0 || fs == 0 {
            if vs != 0 { gl::DeleteShader(vs); }
            if fs != 0 { gl::DeleteShader(fs); }
            return false;
        }
        let program = gl::CreateProgram();
        if program == 0 {
            gl::DeleteShader(vs);
            gl::DeleteShader(fs);
            return false;
        }
        gl::AttachShader(program, vs);
        gl::AttachShader(program, fs);
        gl::BindAttribLocation(program, 0, c"a_pos".as_ptr());
        gl::BindAttribLocation(program, 1, c"a_uv".as_ptr());
        gl::BindAttribLocation(program, 2, c"a_local".as_ptr());
        gl::BindAttribLocation(program, 3, c"a_size".as_ptr());
        gl::BindAttribLocation(program, 4, c"a_params".as_ptr());
        gl::BindAttribLocation(program, 5, c"a_color".as_ptr());
        gl::LinkProgram(program);
        gl::DeleteShader(vs);
        gl::DeleteShader(fs);
        let mut linked = 0;
        gl::GetProgramiv(program, gl::LINK_STATUS, &mut linked);
        if linked == 0 {
            let mut len = 0;
            gl::GetProgramiv(program, gl::INFO_LOG_LENGTH, &mut len);
            let mut log = vec![0u8; len.max(1) as usize];
            gl::GetProgramInfoLog(program, len, ptr::null_mut(), log.as_mut_ptr().cast::<c_char>());
            eprintln!("program link error: {}", String::from_utf8_lossy(&log));
            gl::DeleteProgram(program);
            return false;
        }
        let mut vbo: u32 = 0;
        gl::GenBuffers(1, &mut vbo);
        let u_vp = gl::GetUniformLocation(program, c"u_viewport".as_ptr());
        let (font_px, fw, fh) = font::font_atlas();
        let font_tex = make_texture(&font_px, fw as i32, fh as i32);
        let dummy_tex = make_texture(&[255u8, 255, 255, 255], 1, 1);
        if vbo == 0 || font_tex == 0 || dummy_tex == 0 {
            if vbo != 0 { gl::DeleteBuffers(1, &vbo); }
            delete_texture(font_tex);
            delete_texture(dummy_tex);
            gl::DeleteProgram(program);
            return false;
        }
        *slot = Some(GlState { program, vbo, font_tex, dummy_tex, u_viewport: u_vp });
    }
    true
}

pub fn ensure_gl() -> bool {
    let mut slot = GLSTATE.lock().unwrap();
    ensure_gl_locked(&mut slot)
}

type Batch = Vec<(u32, Vec<Vert>)>;

fn rgba(r: f32, g: f32, b: f32, a: f32) -> [f32; 4] {
    [r / 255.0, g / 255.0, b / 255.0, a]
}

fn push_quad(batch: &mut Batch, tex: u32, x: f32, y: f32, w: f32, h: f32, uv: [f32; 4], radius: f32, mode: f32, color: [f32; 4]) {
    let hw = w * 0.5;
    let hh = h * 0.5;
    let corners = [
        ([x, y], [uv[0], uv[1]], [-hw, -hh]),
        ([x + w, y], [uv[2], uv[1]], [hw, -hh]),
        ([x + w, y + h], [uv[2], uv[3]], [hw, hh]),
        ([x, y], [uv[0], uv[1]], [-hw, -hh]),
        ([x + w, y + h], [uv[2], uv[3]], [hw, hh]),
        ([x, y + h], [uv[0], uv[3]], [-hw, hh]),
    ];
    let verts = match batch.last_mut() {
        Some((t, v)) if *t == tex => v,
        _ => {
            batch.push((tex, Vec::new()));
            &mut batch.last_mut().unwrap().1
        }
    };
    for (pos, uvp, local) in corners {
        verts.push(Vert { pos, uv: uvp, local, size: [w, h], params: [radius, mode, 0.0], color });
    }
}

fn solid(batch: &mut Batch, x: f32, y: f32, w: f32, h: f32, radius: f32, color: [f32; 4]) {
    push_quad(batch, 0, x, y, w, h, [0.0, 0.0, 0.0, 0.0], radius, 1.0, color);
}

fn draw_text(batch: &mut Batch, x: f32, y: f32, scale: f32, color: [f32; 4], align: u8, text: &str) {
    let w = font::text_width(text, scale);
    let mut cx = match align {
        1 => x - w * 0.5,
        2 => x - w,
        _ => x,
    };
    for ch in text.chars() {
        if ch != ' ' {
            let idx = if (' '..='~').contains(&ch) { (ch as u32) - 32 } else { 0 };
            let col = (idx % 16) as f32;
            let row = (idx / 16) as f32;
            let u0 = col * 8.0 / 128.0;
            let v0 = row * 8.0 / 48.0;
            push_quad(batch, FONT_TEX, cx, y, 8.0 * scale, 8.0 * scale, [u0, v0, u0 + 8.0 / 128.0, v0 + 8.0 / 48.0], 0.0, 2.0, color);
        }
        cx += 6.0 * scale;
    }
}

fn draw_app_label(batch: &mut Batch, app: &AppEntry, x: f32, y: f32, scale: f32, color: [f32; 4], align: u8) {
    if app.title_tex == 0 || app.title_width <= 0 || app.title_height <= 0 {
        draw_text(batch, x, y, scale, color, align, &app.label.to_uppercase());
        return;
    }
    let h = 8.0 * scale;
    let w = h * app.title_width as f32 / app.title_height as f32;
    let left = match align { 1 => x - w * 0.5, 2 => x - w, _ => x };
    push_quad(batch, app.title_tex, left, y, w, h, [0.0, 0.0, 1.0, 1.0], 0.0, 0.0, color);
}

fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

fn target_for_row(row: usize) -> f32 {
    match row {
        0 => 1.14,
        2 => 1.07,
        _ => 1.20,
    }
}

fn scale_for(ui: &UiState, row: usize, pos: usize, focused: bool) -> f32 {
    let target = target_for_row(row);
    let p = match ui.anim_started {
        Some(t) => ease_out(t.elapsed().as_secs_f32() / 0.18),
        None => 1.0,
    };
    if focused {
        1.0 + (target - 1.0) * p
    } else if row == ui.anim_from_row && pos == ui.anim_from_idx {
        let old = target_for_row(ui.anim_from_row);
        old - (old - 1.0) * p
    } else {
        1.0
    }
}

fn draw_card(batch: &mut Batch, tex: u32, cx: f32, cy: f32, w: f32, h: f32, radius: f32, scale: f32) {
    let sw = w * scale;
    let sh = h * scale;
    let lift = (scale - 1.0) * 90.0;
    let y = cy - sh * 0.5 - lift;
    let x = cx - sw * 0.5;
    // soft shadow: three expanding dark layers
    for i in 1..=3 {
        let e = i as f32 * 7.0;
        solid(batch, x - e, y - e + i as f32 * 8.0, sw + e * 2.0, sh + e * 2.0, radius + e, rgba(0.0, 0.0, 0.0, 0.16 - i as f32 * 0.035));
    }
    // bright rim
    let rim_a = if scale > 1.01 { 0.55 } else { 0.18 };
    solid(batch, x - 2.0, y - 2.0, sw + 4.0, sh + 4.0, radius + 2.0, rgba(255.0, 255.0, 255.0, rim_a));
    if tex == 0 {
        solid(batch, x, y, sw, sh, radius, rgba(30.0, 35.0, 48.0, 1.0));
    } else {
        push_quad(batch, tex, x, y, sw, sh, [0.0, 0.0, 1.0, 1.0], radius, 0.0, [1.0, 1.0, 1.0, 1.0]);
    }
}

fn visible_indices(apps: &[AppEntry], hidden: &[String]) -> Vec<usize> {
    apps.iter().enumerate().filter(|(_, a)| !hidden.iter().any(|h| h == &a.package)).map(|(i, _)| i).collect()
}

fn focused_global(ui: &UiState, visible: &[usize]) -> Option<usize> {
    if visible.is_empty() {
        return None;
    }
    if ui.row == 0 {
        let favs = &visible[..visible.len().min(8)];
        favs.get(ui.fav_col).copied().or_else(|| visible.first().copied())
    } else {
        visible.get(ui.dock_col).copied().or_else(|| visible.first().copied())
    }
}

pub fn render_frame_gl(apps: &[AppEntry], ui: &mut UiState, view_w: i32, view_h: i32, clock: &str) -> Option<bool> {
    if view_w <= 0 || view_h <= 0 {
        return Some(false);
    }
    let mut slot = GLSTATE.lock().unwrap();
    if !ensure_gl_locked(&mut slot) { return None; }
    let st = slot.as_ref().unwrap();
    unsafe {
        gl::Enable(gl::BLEND);
        gl::BlendFunc(gl::SRC_ALPHA, gl::ONE_MINUS_SRC_ALPHA);
        gl::Disable(gl::DEPTH_TEST);
        gl::Viewport(0, 0, view_w, view_h);
        gl::ClearColor(11.0 / 255.0, 14.0 / 255.0, 22.0 / 255.0, 1.0);
        gl::Clear(gl::COLOR_BUFFER_BIT);
        gl::UseProgram(st.program);
        gl::Uniform2f(st.u_viewport, DESIGN_W, DESIGN_H);
    }
    let mut batch: Batch = Vec::new();
    let visible = visible_indices(apps, &ui.hidden);
    let focused = focused_global(ui, &visible);

    let now = Instant::now();
    let elapsed = ui.last_frame.map(|last| now.duration_since(last).as_secs_f32()).unwrap_or(1.0 / 60.0);
    ui.last_frame = Some(now);
    let frame_seconds = if elapsed > 0.25 { 1.0 / 60.0 } else { elapsed.clamp(1.0 / 240.0, 0.1) };
    let panel_step = 1.0 - (1.0f32 - 0.18).powf(frame_seconds * 60.0);
    let scroll_step = 1.0 - (1.0f32 - 0.16).powf(frame_seconds * 60.0);

    // Panel animation
    let panel_target = if ui.control_open { 1.0f32 } else { 0.0f32 };
    ui.panel_t += (panel_target - ui.panel_t) * panel_step;
    if (panel_target - ui.panel_t).abs() < 0.005 {
        ui.panel_t = panel_target;
    }
    if ui.panel_t < 0.001 && !ui.control_open {
        ui.panel_t = 0.0;
    }
    let mut animating = ui.panel_t != panel_target || ui.anim_started
        .is_some_and(|started| started.elapsed().as_secs_f32() < 0.18);

    if let Some(fi) = focused {
        let tex = apps[fi].tex;
        if tex != 0 {
            push_quad(&mut batch, tex, 0.0, 0.0, DESIGN_W, DESIGN_H, [0.0, 0.0, 1.0, 1.0], 0.0, 3.0, [1.0, 1.0, 1.0, 1.0]);
        } else {
            solid(&mut batch, 0.0, 0.0, DESIGN_W, DESIGN_H, 0.0, rgba(11.0, 14.0, 22.0, 1.0));
        }
        draw_app_label(&mut batch, &apps[fi], 90.0, 118.0, 6.0, rgba(255.0, 255.0, 255.0, 0.96), 0);
        draw_text(&mut batch, 92.0, 190.0, 2.0, rgba(235.0, 238.0, 245.0, 0.72), 0, "SELECT TO OPEN - MENU CONTROL CENTER");
    } else {
        solid(&mut batch, 0.0, 0.0, DESIGN_W, DESIGN_H, 0.0, rgba(11.0, 14.0, 22.0, 1.0));
    }

    // Top-right clock pill
    let clock_text = if clock.is_empty() { "9:41 AM" } else { clock };
    let pill_w = (font::text_width(clock_text, 3.0) + 56.0).max(250.0);
    let pill_x = DESIGN_W - 64.0 - pill_w;
    solid(&mut batch, pill_x - 1.5, 47.0, pill_w + 3.0, 67.0, 34.0, rgba(255.0, 255.0, 255.0, 0.16));
    solid(&mut batch, pill_x, 48.0, pill_w, 64.0, 32.0, rgba(16.0, 18.0, 24.0, 0.55));
    draw_text(&mut batch, pill_x + pill_w * 0.5, 68.0, 3.0, rgba(255.0, 255.0, 255.0, 0.95), 1, clock_text);

    if visible.is_empty() {
        draw_text(&mut batch, DESIGN_W * 0.5, 470.0, 5.0, rgba(255.0, 255.0, 255.0, 0.9), 1, "NO APPS FOUND");
        draw_text(&mut batch, DESIGN_W * 0.5, 545.0, 2.0, rgba(220.0, 225.0, 235.0, 0.65), 1, "PRESS MENU FOR SETTINGS");
    }

    // Favorites shelf row
    let favs: Vec<usize> = visible.iter().copied().take(8).collect();
    if !favs.is_empty() {
        draw_text(&mut batch, 90.0, 618.0, 2.0, rgba(230.0, 234.0, 242.0, 0.78), 0, "FAVORITES");
        let step = 296.0f32;
        let view_w_f = 1740.0f32;
        let total = favs.len() as f32 * step;
        let max_off = (total - view_w_f).max(0.0);
        let target_off = ((ui.fav_col as f32) * step - 420.0).clamp(0.0, max_off);
        ui.fav_off += (target_off - ui.fav_off) * scroll_step;
        if (target_off - ui.fav_off).abs() < 0.2 { ui.fav_off = target_off; } else { animating = true; }
        for (pos, &gi) in favs.iter().enumerate() {
            let x = 90.0 - ui.fav_off + pos as f32 * step;
            if x + 300.0 < 0.0 || x > DESIGN_W {
                continue;
            }
            let is_f = ui.row == 0 && pos == ui.fav_col;
            let s = scale_for(ui, 0, pos, is_f);
            draw_card(&mut batch, apps[gi].tex, x + 140.0, 726.0, 280.0, 158.0, 28.0, s);
            if is_f {
                draw_app_label(&mut batch, &apps[gi], x + 140.0, 826.0, 2.0, rgba(255.0, 255.0, 255.0, 0.92), 1);
            }
        }
    }

    // Dock (frosted bar + large tiles)
    solid(&mut batch, 46.0, 874.0, 1828.0, 166.0, 38.0, rgba(255.0, 255.0, 255.0, 0.14));
    solid(&mut batch, 48.0, 876.0, 1824.0, 164.0, 36.0, rgba(17.0, 19.0, 25.0, 0.66));
    if !visible.is_empty() {
        let step = 224.0f32;
        let view_w_d = 1780.0f32;
        let total = visible.len() as f32 * step;
        let max_off = (total - view_w_d).max(0.0);
        let target_off = ((ui.dock_col as f32) * step - 560.0).clamp(0.0, max_off);
        ui.dock_off += (target_off - ui.dock_off) * scroll_step;
        if (target_off - ui.dock_off).abs() < 0.2 { ui.dock_off = target_off; } else { animating = true; }
        for (pos, &gi) in visible.iter().enumerate() {
            let x = 72.0 - ui.dock_off + pos as f32 * step;
            if x + 240.0 < 0.0 || x > DESIGN_W {
                continue;
            }
            let is_f = ui.row == 1 && pos == ui.dock_col;
            let s = scale_for(ui, 1, pos, is_f);
            draw_card(&mut batch, apps[gi].tex, x + 102.0, 958.0, 204.0, 108.0, 22.0, s);
        }
    }
    draw_text(&mut batch, DESIGN_W * 0.5, 1050.0, 1.5, rgba(220.0, 225.0, 235.0, 0.55), 1, "MENU CONTROL CENTER   SELECT OPEN   BACK EXIT");

    // Control Center panel (slides from right, ref image 1)
    if ui.panel_t > 0.001 {
        let t = ui.panel_t;
        let pw = 560.0f32;
        let px = DESIGN_W - pw * t;
        solid(&mut batch, px - 14.0, -20.0, 14.0, DESIGN_H + 40.0, 0.0, rgba(0.0, 0.0, 0.0, 0.35 * t));
        solid(&mut batch, px, -20.0, pw + 20.0, DESIGN_H + 40.0, 0.0, rgba(26.0, 28.0, 35.0, 0.94 * t));
        draw_text(&mut batch, px + 36.0, 52.0, 3.0, rgba(255.0, 255.0, 255.0, 0.96 * t), 0, "CONTROL CENTER");
        let mut y = 132.0f32;
        for (idx, (label, glyph)) in CONTROL_LABELS.iter().zip(CONTROL_GLYPHS.iter()).enumerate() {
            let is_f = idx == ui.control_idx;
            let s = scale_for(ui, 2, idx, is_f);
            let row_h = if idx == 0 { 118.0 } else { 92.0 };
            let lift_cy = (s - 1.0) * 40.0;
            let rx = px + 32.0;
            let ry = y - (s - 1.0) * 10.0;
            if is_f {
                solid(&mut batch, rx - 3.0, ry - 3.0, pw - 64.0 + 6.0, row_h + 6.0, 30.0, rgba(255.0, 255.0, 255.0, 0.85 * t));
                solid(&mut batch, rx, ry, pw - 64.0, row_h, 28.0, rgba(255.0, 255.0, 255.0, 0.16 * t));
            } else {
                solid(&mut batch, rx, ry, pw - 64.0, row_h, 28.0, rgba(255.0, 255.0, 255.0, 0.07 * t));
            }
            let cy = ry + row_h * 0.5 - lift_cy * 0.2;
            let d = if idx == 0 { 64.0 } else { 56.0 };
            let circle_col = if is_f { rgba(255.0, 255.0, 255.0, 0.95 * t) } else { rgba(255.0, 255.0, 255.0, 0.14 * t) };
            solid(&mut batch, rx + 24.0, cy - d * 0.5, d, d, d * 0.5, circle_col);
            let glyph_col = if is_f { rgba(20.0, 22.0, 28.0, 0.95 * t) } else { rgba(255.0, 255.0, 255.0, 0.9 * t) };
            draw_text(&mut batch, rx + 24.0 + d * 0.5, cy - 0.5 * (7.0 * 3.0) * 0.5 - 2.0, 3.0, glyph_col, 1, glyph);
            let txt_col = if is_f { rgba(255.0, 255.0, 255.0, 0.98 * t) } else { rgba(235.0, 238.0, 245.0, 0.82 * t) };
            let label_y = cy - 7.0 * 1.5;
            if idx == 0 {
                draw_text(&mut batch, rx + 112.0, label_y, 3.0, txt_col, 0, "POWER OFF");
            } else {
                draw_text(&mut batch, rx + 104.0, label_y, 3.0, txt_col, 0, label);
            }
            let suffix: Option<&str> = match idx {
                2 => Some(if ui.dnd { "ON" } else { "OFF" }),
                _ => None,
            };
            if let Some(suf) = suffix {
                let sc = if suf == "ON" { rgba(140.0, 200.0, 255.0, 0.95 * t) } else { rgba(200.0, 205.0, 215.0, 0.7 * t) };
                draw_text(&mut batch, rx + pw - 64.0 - 24.0, label_y + 4.0, 2.0, sc, 2, suf);
            }
            y += row_h + (if idx == 0 { 22.0 } else { 14.0 });
        }
        draw_text(&mut batch, px + pw * 0.5, y + 8.0, 1.5, rgba(220.0, 225.0, 235.0, 0.6 * t), 1, "BACK TO CLOSE");
    }

    // Flush batches
    unsafe {
        gl::BindBuffer(gl::ARRAY_BUFFER, st.vbo);
        for (tex, verts) in batch.iter() {
            if verts.is_empty() {
                continue;
            }
            gl::BufferData(gl::ARRAY_BUFFER, (verts.len() * mem::size_of::<Vert>()) as isize, verts.as_ptr().cast::<c_void>(), gl::DYNAMIC_DRAW);
            let stride = mem::size_of::<Vert>() as i32;
            for loc in 0..6u32 {
                gl::EnableVertexAttribArray(loc);
            }
            gl::VertexAttribPointer(0, 2, gl::FLOAT, gl::FALSE, stride, mem::offset_of!(Vert, pos) as *const c_void);
            gl::VertexAttribPointer(1, 2, gl::FLOAT, gl::FALSE, stride, mem::offset_of!(Vert, uv) as *const c_void);
            gl::VertexAttribPointer(2, 2, gl::FLOAT, gl::FALSE, stride, mem::offset_of!(Vert, local) as *const c_void);
            gl::VertexAttribPointer(3, 2, gl::FLOAT, gl::FALSE, stride, mem::offset_of!(Vert, size) as *const c_void);
            gl::VertexAttribPointer(4, 3, gl::FLOAT, gl::FALSE, stride, mem::offset_of!(Vert, params) as *const c_void);
            gl::VertexAttribPointer(5, 4, gl::FLOAT, gl::FALSE, stride, mem::offset_of!(Vert, color) as *const c_void);
            let bind_tex = if *tex == FONT_TEX { st.font_tex } else if *tex == 0 { st.dummy_tex } else { *tex };
            gl::BindTexture(gl::TEXTURE_2D, bind_tex);
            gl::DrawArrays(gl::TRIANGLES, 0, verts.len() as i32);
        }
        gl::BindBuffer(gl::ARRAY_BUFFER, 0);
    }
    Some(animating)
}
