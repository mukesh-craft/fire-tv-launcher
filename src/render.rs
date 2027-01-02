use crate::font;
use crate::{AppEntry, UiState, HOME_COLUMNS};
use std::ffi::CString;
use std::mem;
use std::os::raw::{c_char, c_void};
use std::ptr;
use std::sync::Mutex;
#[cfg(target_os = "android")]
use std::sync::OnceLock;
use std::time::Instant;

pub const DESIGN_W: f32 = 1920.0;
pub const DESIGN_H: f32 = 1080.0;
pub const GRID_TOP: f32 = 1052.0;
pub const GRID_STEP: f32 = 228.0;
pub const TILE_HEIGHT: f32 = 144.0;
pub fn row_center(row: usize) -> f32 {
    if row == 0 {
        897.0
    } else {
        GRID_TOP + (row - 1) as f32 * GRID_STEP + TILE_HEIGHT * 0.5
    }
}

pub const CONTROLS: [(&str, &str, &str); 11] = [
    ("__manage__", "App Options", "A"),
    ("__search__", "Search Apps", "S"),
    ("__dnd__", "Do Not Disturb", "D"),
    ("__audio__", "Sound", "V"),
    ("__show_all__", "Show Hidden Apps", "R"),
    ("__firefox__", "Browser", "B"),
    ("__hide__", "Hide Focused App", "H"),
    ("__library__", "Library", "L"),
    ("__wifi__", "Wi-Fi Settings", "W"),
    ("__power__", "Power Off", "P"),
    ("__settings__", "Settings", "S"),
];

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
            let Ok(c) = CString::new(name) else {
                return ptr::null();
            };
            unsafe {
                let proc = eglGetProcAddress(c.as_ptr());
                if !proc.is_null() {
                    proc as *const c_void
                } else {
                    // EGL implementations need not expose core GLES functions.
                    static GLES_LIBRARY: OnceLock<usize> = OnceLock::new();
                    let handle =
                        *GLES_LIBRARY.get_or_init(|| dlopen(c"libGLESv2.so".as_ptr(), 2) as usize);
                    if handle == 0 {
                        ptr::null()
                    } else {
                        dlsym(handle as *mut c_void, c.as_ptr()) as *const c_void
                    }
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
        if shader == 0 {
            return 0;
        }
        let Ok(c) = CString::new(src) else {
            gl::DeleteShader(shader);
            return 0;
        };
        gl::ShaderSource(shader, 1, &c.as_ptr(), ptr::null());
        gl::CompileShader(shader);
        let mut ok: i32 = 0;
        gl::GetShaderiv(shader, gl::COMPILE_STATUS, &mut ok);
        if ok == 0 {
            let mut len: i32 = 0;
            gl::GetShaderiv(shader, gl::INFO_LOG_LENGTH, &mut len);
            let mut log = vec![0u8; len.clamp(1, 16_384) as usize];
            gl::GetShaderInfoLog(
                shader,
                log.len() as i32,
                ptr::null_mut(),
                log.as_mut_ptr().cast::<c_char>(),
            );
            eprintln!("shader error: {}", String::from_utf8_lossy(&log));
            gl::DeleteShader(shader);
            return 0;
        }
        shader
    }
}

fn make_texture(rgba: &[u8], w: i32, h: i32) -> u32 {
    texture(rgba, w, h, gl::RGBA)
}

pub fn upload_title(alpha: &[u8], w: i32, h: i32) -> u32 {
    texture(alpha, w, h, gl::ALPHA)
}

fn texture(pixels: &[u8], w: i32, h: i32, format: u32) -> u32 {
    let channels = if format == gl::ALPHA { 1 } else { 4 };
    if w <= 0
        || h <= 0
        || (w as usize)
            .checked_mul(h as usize)
            .and_then(|n| n.checked_mul(channels))
            != Some(pixels.len())
    {
        return 0;
    }
    unsafe {
        for _ in 0..8 {
            if gl::GetError() == gl::NO_ERROR {
                break;
            }
        }
        let mut tex: u32 = 0;
        gl::GenTextures(1, &mut tex);
        gl::BindTexture(gl::TEXTURE_2D, tex);
        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, gl::LINEAR as i32);
        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MAG_FILTER, gl::LINEAR as i32);
        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_S, gl::CLAMP_TO_EDGE as i32);
        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_T, gl::CLAMP_TO_EDGE as i32);
        gl::PixelStorei(gl::UNPACK_ALIGNMENT, 1);
        gl::TexImage2D(
            gl::TEXTURE_2D,
            0,
            format as i32,
            w,
            h,
            0,
            format,
            gl::UNSIGNED_BYTE,
            pixels.as_ptr().cast::<c_void>(),
        );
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
    FRAME
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .advances = None;
    let mut slot = GLSTATE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    *slot = None;
    GLSTATE.clear_poison();
}

pub fn delete_texture(tex: u32) {
    if tex != 0 && gl::DeleteTextures::is_loaded() {
        unsafe { gl::DeleteTextures(1, &tex) };
    }
}

fn ensure_gl_locked(slot: &mut Option<GlState>) -> bool {
    if slot.is_some() {
        return true;
    }
    load_gl();
    if !(gl::CreateShader::is_loaded()
        && gl::ShaderSource::is_loaded()
        && gl::CompileShader::is_loaded()
        && gl::GetShaderiv::is_loaded()
        && gl::GetShaderInfoLog::is_loaded()
        && gl::DeleteShader::is_loaded()
        && gl::CreateProgram::is_loaded()
        && gl::AttachShader::is_loaded()
        && gl::BindAttribLocation::is_loaded()
        && gl::LinkProgram::is_loaded()
        && gl::GetProgramiv::is_loaded()
        && gl::GetProgramInfoLog::is_loaded()
        && gl::DeleteProgram::is_loaded()
        && gl::GenBuffers::is_loaded()
        && gl::DeleteBuffers::is_loaded()
        && gl::GetUniformLocation::is_loaded()
        && gl::GenTextures::is_loaded()
        && gl::BindTexture::is_loaded()
        && gl::TexParameteri::is_loaded()
        && gl::TexImage2D::is_loaded()
        && gl::DeleteTextures::is_loaded()
        && gl::PixelStorei::is_loaded()
        && gl::GetError::is_loaded()
        && gl::Enable::is_loaded()
        && gl::BlendFunc::is_loaded()
        && gl::Disable::is_loaded()
        && gl::Viewport::is_loaded()
        && gl::ClearColor::is_loaded()
        && gl::Clear::is_loaded()
        && gl::UseProgram::is_loaded()
        && gl::Uniform2f::is_loaded()
        && gl::BindBuffer::is_loaded()
        && gl::BufferData::is_loaded()
        && gl::EnableVertexAttribArray::is_loaded()
        && gl::VertexAttribPointer::is_loaded()
        && gl::DrawArrays::is_loaded())
    {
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
            } else if (mode < 3.5) {
                vec2 d = v_uv - vec2(0.77,0.30);
                float glow = max(0.0, 1.0 - dot(d,d)*1.65);
                vec3 base = mix(vec3(0.045,0.075,0.13),vec3(0.015,0.025,0.05),v_uv.y);
                col = base + (v_color.rgb*0.55 + vec3(0.02,0.13,0.15))*glow*glow;
                alpha = v_color.a;
            } else {
                vec4 t = texture2D(u_tex, v_uv);
                float bottom = smoothstep(0.45, 1.0, v_uv.y);
                float top = smoothstep(0.35, 0.0, v_uv.y);
                float f = mix(1.0, 0.36, bottom) * mix(0.62, 1.0, 1.0 - top);
                col = t.rgb * f;
                alpha = v_color.a * t.a;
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
            if vs != 0 {
                gl::DeleteShader(vs);
            }
            if fs != 0 {
                gl::DeleteShader(fs);
            }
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
            let mut log = vec![0u8; len.clamp(1, 16_384) as usize];
            gl::GetProgramInfoLog(
                program,
                log.len() as i32,
                ptr::null_mut(),
                log.as_mut_ptr().cast::<c_char>(),
            );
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
        if vbo == 0 || u_vp < 0 || font_tex == 0 || dummy_tex == 0 {
            if vbo != 0 {
                gl::DeleteBuffers(1, &vbo);
            }
            delete_texture(font_tex);
            delete_texture(dummy_tex);
            gl::DeleteProgram(program);
            return false;
        }
        // The renderer owns this EGL context. Vertex format and buffer name
        // are stable until context recreation; only the contents change.
        gl::BindBuffer(gl::ARRAY_BUFFER, vbo);
        let stride = mem::size_of::<Vert>() as i32;
        for loc in 0..6u32 {
            gl::EnableVertexAttribArray(loc);
        }
        gl::VertexAttribPointer(
            0,
            2,
            gl::FLOAT,
            gl::FALSE,
            stride,
            mem::offset_of!(Vert, pos) as *const c_void,
        );
        gl::VertexAttribPointer(
            1,
            2,
            gl::FLOAT,
            gl::FALSE,
            stride,
            mem::offset_of!(Vert, uv) as *const c_void,
        );
        gl::VertexAttribPointer(
            2,
            2,
            gl::FLOAT,
            gl::FALSE,
            stride,
            mem::offset_of!(Vert, local) as *const c_void,
        );
        gl::VertexAttribPointer(
            3,
            2,
            gl::FLOAT,
            gl::FALSE,
            stride,
            mem::offset_of!(Vert, size) as *const c_void,
        );
        gl::VertexAttribPointer(
            4,
            3,
            gl::FLOAT,
            gl::FALSE,
            stride,
            mem::offset_of!(Vert, params) as *const c_void,
        );
        gl::VertexAttribPointer(
            5,
            4,
            gl::FLOAT,
            gl::FALSE,
            stride,
            mem::offset_of!(Vert, color) as *const c_void,
        );
        gl::BindBuffer(gl::ARRAY_BUFFER, 0);
        *slot = Some(GlState {
            program,
            vbo,
            font_tex,
            dummy_tex,
            u_viewport: u_vp,
        });
    }
    true
}

pub fn ensure_gl() -> bool {
    GLSTATE
        .lock()
        .is_ok_and(|mut slot| ensure_gl_locked(&mut slot))
}

// Retain CPU storage across frames. Consecutive draws with one texture
// share a range, preserving alpha blending order.
#[derive(Default)]
struct Batch {
    vertices: Vec<Vert>,
    draws: Vec<(u32, i32)>,
    advances: Option<[u8; 96]>,
}

static FRAME: Mutex<Batch> = Mutex::new(Batch {
    vertices: Vec::new(),
    draws: Vec::new(),
    advances: None,
});

pub fn install_font(widths: [u8; 96], pixels: &[u8]) -> bool {
    let Ok(mut batch) = FRAME.lock() else {
        return false;
    };
    let Ok(mut slot) = GLSTATE.lock() else {
        return false;
    };
    if !ensure_gl_locked(&mut slot) {
        return false;
    }
    let Some(state) = slot.as_mut() else {
        return false;
    };
    let id = upload_title(pixels, 512, 192);
    if id == 0 {
        return false;
    }
    delete_texture(state.font_tex);
    state.font_tex = id;
    batch.advances = Some(widths);
    true
}

impl Batch {
    fn advance(&self, ch: char, scale: f32) -> f32 {
        self.advances.as_ref().map_or(6. * scale, |widths| {
            let idx = if (' '..='~').contains(&ch) {
                ch as usize - 32
            } else {
                0
            };
            widths[idx] as f32 * scale / 2.8
        })
    }
    fn width(&self, text: &str, scale: f32) -> f32 {
        if self.advances.is_none() {
            return font::text_width(text, scale);
        }
        text.chars().map(|ch| self.advance(ch, scale)).sum()
    }
}

fn rgba(r: f32, g: f32, b: f32, a: f32) -> [f32; 4] {
    [r / 255.0, g / 255.0, b / 255.0, a]
}

// Quad geometry and shader parameters are kept explicit at draw sites.
#[allow(clippy::too_many_arguments)]
fn push_quad(
    batch: &mut Batch,
    tex: u32,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    uv: [f32; 4],
    radius: f32,
    mode: f32,
    color: [f32; 4],
) {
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
    match batch.draws.last_mut() {
        Some((t, count)) if *t == tex => *count += 6,
        _ => batch.draws.push((tex, 6)),
    }
    for (pos, uvp, local) in corners {
        batch.vertices.push(Vert {
            pos,
            uv: uvp,
            local,
            size: [w, h],
            params: [radius, mode, 0.0],
            color,
        });
    }
}

fn solid(batch: &mut Batch, x: f32, y: f32, w: f32, h: f32, radius: f32, color: [f32; 4]) {
    push_quad(
        batch,
        0,
        x,
        y,
        w,
        h,
        [0.0, 0.0, 0.0, 0.0],
        radius,
        1.0,
        color,
    );
}

fn draw_text(
    batch: &mut Batch,
    x: f32,
    y: f32,
    scale: f32,
    color: [f32; 4],
    align: u8,
    text: &str,
) {
    let w = batch.width(text, scale);
    let size = if batch.advances.is_some() {
        32. * scale / 2.8
    } else {
        8. * scale
    };
    let mut cx = match align {
        1 => x - w * 0.5,
        2 => x - w,
        _ => x,
    };
    for ch in text.chars() {
        if ch != ' ' {
            let idx = if (' '..='~').contains(&ch) {
                (ch as u32) - 32
            } else {
                0
            };
            let col = (idx % 16) as f32;
            let row = (idx / 16) as f32;
            let u0 = col * 8.0 / 128.0;
            let v0 = row * 8.0 / 48.0;
            push_quad(
                batch,
                FONT_TEX,
                cx,
                y - (size - 8. * scale) * 0.5,
                size,
                size,
                [u0, v0, u0 + 8.0 / 128.0, v0 + 8.0 / 48.0],
                0.0,
                2.0,
                color,
            );
        }
        cx += batch.advance(ch, scale);
    }
}

fn draw_text_stretched(
    batch: &mut Batch,
    x: f32,
    y: f32,
    sx: f32,
    sy: f32,
    color: [f32; 4],
    text: &str,
) {
    let size_x = if batch.advances.is_some() {
        32. * sx / 2.8
    } else {
        8. * sx
    };
    let size_y = if batch.advances.is_some() {
        32. * sy / 2.8
    } else {
        8. * sy
    };
    let mut cx = x;
    for ch in text.chars() {
        if ch != ' ' {
            let idx = if (' '..='~').contains(&ch) {
                (ch as u32) - 32
            } else {
                0
            };
            let col = (idx % 16) as f32;
            let row = (idx / 16) as f32;
            let u0 = col * 8.0 / 128.0;
            let v0 = row * 8.0 / 48.0;
            push_quad(
                batch,
                FONT_TEX,
                cx - (size_x - 8. * sx) * 0.5,
                y - (size_y - 8. * sy) * 0.5,
                size_x,
                size_y,
                [u0, v0, u0 + 8.0 / 128.0, v0 + 8.0 / 48.0],
                0.0,
                2.0,
                color,
            );
        }
        cx += batch.advance(ch, sx);
    }
}

fn draw_app_label(
    batch: &mut Batch,
    app: &AppEntry,
    x: f32,
    y: f32,
    scale: f32,
    color: [f32; 4],
    align: u8,
) {
    if app.title_tex == 0 || app.title_width <= 0 || app.title_height <= 0 {
        // Bound fallback geometry until the platform has shaped the title.
        if app.label.is_ascii() && app.label.len() <= 28 {
            draw_text(batch, x, y, scale, color, align, &app.label);
        } else {
            draw_text(batch, x, y, scale, color, align, "...");
        }
        return;
    }
    let h = 8.0 * scale;
    let w = h * app.title_width as f32 / app.title_height as f32;
    let left = match align {
        1 => x - w * 0.5,
        2 => x - w,
        _ => x,
    };
    push_quad(
        batch,
        app.title_tex,
        left,
        y,
        w,
        h,
        [0.0, 0.0, 1.0, 1.0],
        0.0,
        2.0,
        color,
    );
}

fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

fn target_for_row(row: usize) -> f32 {
    match row {
        0 => 1.16,
        2 => 1.07,
        _ => 1.14,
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

#[allow(clippy::too_many_arguments)]
fn draw_card(
    batch: &mut Batch,
    tex: u32,
    cx: f32,
    cy: f32,
    w: f32,
    h: f32,
    radius: f32,
    scale: f32,
    focused: bool,
    opacity: f32,
) {
    let sw = w * scale;
    let sh = h * scale;
    let y = cy - sh * 0.5;
    let x = cx - sw * 0.5;
    // soft shadow: three expanding dark layers
    for i in 1..=if focused { 3 } else { 1 } {
        let e = i as f32 * 7.0;
        solid(
            batch,
            x - e,
            y - e + i as f32 * 8.0,
            sw + e * 2.0,
            sh + e * 2.0,
            radius + e,
            rgba(0.0, 0.0, 0.0, (0.16 - i as f32 * 0.035) * opacity),
        );
    }
    let (rim, color) = if focused {
        (5.0, rgba(156., 255., 237., opacity))
    } else {
        (1.5, rgba(190., 218., 244., 0.16 * opacity))
    };
    solid(
        batch,
        x - rim,
        y - rim,
        sw + rim * 2.,
        sh + rim * 2.,
        radius + rim,
        color,
    );
    if tex == 0 {
        solid(batch, x, y, sw, sh, radius, rgba(30.0, 35.0, 48.0, opacity));
    } else {
        push_quad(
            batch,
            tex,
            x,
            y,
            sw,
            sh,
            [0.0, 0.0, 1.0, 1.0],
            radius,
            0.0,
            [1.0, 1.0, 1.0, opacity],
        );
    }
}

pub(crate) fn visible_tiles(len: usize, offset: f32) -> std::ops::Range<usize> {
    let rows = len.div_ceil(HOME_COLUMNS);
    // Row centers are ordered; find the intersecting window without
    // visiting every earlier row when the grid is scrolled.
    let boundary = |before: &dyn Fn(f32) -> bool| {
        let (mut lo, mut hi) = (0, rows);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if before(row_center(mid) - offset) {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        lo
    };
    let first = boundary(&|center| center + 120.0 < 0.0);
    let end = boundary(&|center| center - 120.0 <= DESIGN_H);
    if first >= end {
        0..0
    } else {
        first * HOME_COLUMNS..(end * HOME_COLUMNS).min(len)
    }
}

fn focused_global(ui: &UiState, visible: &[usize]) -> Option<usize> {
    if visible.is_empty() {
        return None;
    }
    if ui.row == 0 {
        let favs = &visible[..visible.len().min(HOME_COLUMNS)];
        favs.get(ui.fav_col)
            .copied()
            .or_else(|| visible.first().copied())
    } else {
        visible
            .get(ui.dock_col)
            .copied()
            .or_else(|| visible.first().copied())
    }
}

fn prepare_frame(batch: &mut Batch, apps: &[AppEntry], ui: &mut UiState, clock: &str) -> bool {
    batch.vertices.clear();
    batch.draws.clear();
    let visible = &ui.visible;
    let focused = focused_global(ui, visible);

    let now = Instant::now();
    let elapsed = ui
        .last_frame
        .map(|last| now.duration_since(last).as_secs_f32())
        .unwrap_or(1.0 / 60.0);
    ui.last_frame = Some(now);
    let frame_seconds = if elapsed > 0.25 {
        1.0 / 60.0
    } else {
        elapsed.clamp(1.0 / 240.0, 0.1)
    };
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
    let idle = ui.last_key.is_none_or(|t| t.elapsed().as_secs() >= 20);
    let preview_target = if ui.control_open || focused.is_none() {
        0.0
    } else if idle {
        1.0
    } else {
        0.0
    };
    ui.preview_t += (preview_target - ui.preview_t) * panel_step;
    if (preview_target - ui.preview_t).abs() < 0.005 {
        ui.preview_t = preview_target;
    }
    if ui.preview_t < 0.001 && preview_target == 0.0 {
        ui.preview_t = 0.0;
    }
    let mut animating = ui.panel_t != panel_target
        || ui.preview_t != preview_target
        || ui
            .anim_started
            .is_some_and(|started| started.elapsed().as_secs_f32() < 0.18);

    // The top row and subsequent grid share the same vertical scroll position.
    let target_off = if ui.row == 1 {
        260.0 + ((ui.dock_col - HOME_COLUMNS) / HOME_COLUMNS) as f32 * GRID_STEP
    } else {
        0.0
    };
    ui.dock_off += (target_off - ui.dock_off) * scroll_step;
    if (target_off - ui.dock_off).abs() < 0.2 {
        ui.dock_off = target_off;
    } else {
        animating = true;
    }
    let offset = ui.dock_off;
    let bg_tint = focused.map_or([0.05, 0.09, 0.14, 1.0], |i| {
        let a = apps[i].avg;
        [a[0], a[1], a[2], 1.0]
    });
    push_quad(
        batch,
        0,
        0.,
        0.,
        DESIGN_W,
        DESIGN_H,
        [0., 0., 1., 1.],
        0.,
        3.,
        bg_tint,
    );
    if let Some(index) = focused {
        let app = &apps[index];
        let y = 420. - offset;
        if y > -200. {
            let reveal = ui
                .anim_started
                .map_or(1., |at| ease_out(at.elapsed().as_secs_f32() / 0.18));
            let ink = rgba(155., 245., 226., 1.);
            let slide = (1.0 - reveal) * 26.0;
            solid(batch, 110. + slide, y - 108., 52., 5., 2., ink);
            draw_text(batch, 110. + slide, y - 78., 2.8, ink, 0, "NOW IN FOCUS");
            let size = if app.title_tex == 0 { 4.5 } else { 9. };
            draw_app_label(
                batch,
                app,
                108. + slide,
                y - 22.,
                size,
                rgba(249., 253., 255., 1.),
                0,
            );
            draw_text(
                batch,
                110. + slide,
                y + 94.,
                2.6,
                rgba(191., 210., 229., 1.),
                0,
                "SELECT TO OPEN    /    MENU FOR OPTIONS",
            );
            if app.tex != 0 {
                draw_card(
                    batch,
                    app.tex,
                    1470. + (1.0 - reveal) * 56.0,
                    y - (1.0 - reveal) * 14.0,
                    640.,
                    360.,
                    44.,
                    0.94 + 0.06 * reveal,
                    false,
                    0.45 + 0.55 * reveal,
                );
            }
        }
    }

    // Idle preview (GlassOS opening screen): full-bleed artwork, giant condensed title.
    if ui.preview_t > 0.01 {
        if let Some(index) = focused {
            let wall = crate::wallpaper_tex();
            let ptex = if wall != 0 { wall } else { apps[index].tex };
            if ptex != 0 {
                push_quad(
                    batch,
                    ptex,
                    0.,
                    0.,
                    DESIGN_W,
                    DESIGN_H,
                    [0., 0., 1., 1.],
                    0.,
                    4.,
                    [1., 1., 1., ui.preview_t],
                );
            }
        }
        if ui.preview_t > 0.5 {
            if let Some(index) = focused {
                let app = &apps[index];
                let mut title = app.label.to_uppercase();
                if title.trim().is_empty() {
                    title = app
                        .package
                        .rsplit('.')
                        .next()
                        .unwrap_or("APP")
                        .to_uppercase();
                }
                let mut sx = 9.0f32;
                let w = batch.width(&title, sx);
                if w > 1500.0 {
                    sx *= 1500.0 / w;
                }
                draw_text_stretched(
                    batch,
                    54.,
                    26.,
                    sx,
                    15.0,
                    rgba(255., 255., 255., 0.98 * ui.preview_t),
                    &title,
                );
                draw_text(
                    batch,
                    58.,
                    232.,
                    2.6,
                    rgba(245., 248., 252., 0.92 * ui.preview_t),
                    0,
                    "TV APP",
                );
            }
        }
    }

    // Top-right clock pill
    if !clock.is_empty() && offset < 100. {
        let clock_text = clock;
        let pill_w = (batch.width(clock_text, 3.0) + 36.0).max(176.0);
        let pill_x = DESIGN_W - 56.0 - pill_w;
        solid(
            batch,
            pill_x - 1.5,
            47.0,
            pill_w + 3.0,
            67.0,
            34.0,
            rgba(255.0, 255.0, 255.0, 0.16),
        );
        solid(
            batch,
            pill_x,
            48.0,
            pill_w,
            64.0,
            32.0,
            rgba(16.0, 18.0, 24.0, 0.55),
        );
        draw_text(
            batch,
            pill_x + pill_w * 0.5,
            68.0,
            3.0,
            rgba(255.0, 255.0, 255.0, 0.95),
            1,
            clock_text,
        );
    }

    if visible.is_empty() {
        draw_text(
            batch,
            DESIGN_W * 0.5,
            470.0,
            5.0,
            rgba(255.0, 255.0, 255.0, 0.9),
            1,
            "NO APPS FOUND",
        );
        draw_text(
            batch,
            DESIGN_W * 0.5,
            545.0,
            2.0,
            rgba(220.0, 225.0, 235.0, 0.65),
            1,
            "PRESS MENU FOR SETTINGS",
        );
    }

    if !visible.is_empty() {
        solid(
            batch,
            40.0,
            784.0 - offset,
            1828.0,
            228.0,
            51.0,
            rgba(255.0, 255.0, 255.0, 0.14),
        );
        solid(
            batch,
            42.0,
            786.0 - offset,
            1824.0,
            224.0,
            49.0,
            rgba(17.0, 19.0, 25.0, 0.42),
        );
        // Draw the selected tile last so its expanded focus state stays above its neighbours.
        let window = visible_tiles(visible.len(), offset);
        for selected in [false, true] {
            for (pos, &gi) in visible
                .iter()
                .enumerate()
                .take(window.end)
                .skip(window.start)
            {
                let row = usize::from(pos >= HOME_COLUMNS);
                let col = pos % HOME_COLUMNS;
                let cy = row_center(pos / HOME_COLUMNS) - offset;
                let is_f = if row == 0 {
                    ui.row == 0 && pos == ui.fav_col
                } else {
                    ui.row == 1 && pos == ui.dock_col
                };
                if is_f != selected {
                    continue;
                }
                let cx = 214.0 + col as f32 * 297.0;
                draw_card(
                    batch,
                    apps[gi].tex,
                    cx,
                    cy,
                    256.0,
                    TILE_HEIGHT,
                    27.0,
                    scale_for(ui, row, pos, is_f)
                        * if row == 0 {
                            1.0 + ui.preview_t * 0.12
                        } else {
                            1.0
                        },
                    is_f,
                    1.,
                );
                if apps[gi].tex == 0 {
                    let name = &apps[gi].label;
                    // Package IDs are ASCII and remain legible when no title mask fits.
                    let text = if name.is_ascii() && !name.trim().is_empty() {
                        name.as_str()
                    } else {
                        apps[gi].package.rsplit('.').next().unwrap_or("APP")
                    };
                    draw_text(
                        batch,
                        cx,
                        cy - 8.,
                        2.,
                        rgba(225., 241., 249., 1.),
                        1,
                        text.get(..text.len().min(19)).unwrap_or("APP"),
                    );
                }
                if is_f && row == 1 {
                    draw_app_label(
                        batch,
                        &apps[gi],
                        cx,
                        cy + 100.0,
                        2.0,
                        rgba(255.0, 255.0, 255.0, 0.92),
                        1,
                    );
                }
            }
        }
    }

    // Control Center panel (slides from right, ref image 1)
    if ui.panel_t > 0.001 {
        let t = ui.panel_t;
        let pw = 560.0f32;
        let px = DESIGN_W - pw * t;
        solid(
            batch,
            px - 14.0,
            -20.0,
            14.0,
            DESIGN_H + 40.0,
            0.0,
            rgba(0.0, 0.0, 0.0, 0.35 * t),
        );
        solid(
            batch,
            px,
            -20.0,
            pw + 20.0,
            DESIGN_H + 40.0,
            0.0,
            rgba(12., 28., 45., 0.98 * t),
        );
        draw_text(
            batch,
            px + 36.0,
            52.0,
            3.0,
            rgba(255.0, 255.0, 255.0, 0.96 * t),
            0,
            "CONTROL CENTER",
        );
        let mut y = 132.0f32;
        for (idx, &(action, label, glyph)) in CONTROLS.iter().enumerate() {
            let is_f = idx == ui.control_idx;
            let s = scale_for(ui, 2, idx, is_f);
            let row_h = 70.0;
            let lift_cy = (s - 1.0) * 40.0;
            let rx = px + 32.0;
            let ry = y - (s - 1.0) * 10.0;
            if is_f {
                solid(
                    batch,
                    rx - 3.0,
                    ry - 3.0,
                    pw - 64.0 + 6.0,
                    row_h + 6.0,
                    30.0,
                    rgba(155., 245., 226., 0.98 * t),
                );
                solid(
                    batch,
                    rx,
                    ry,
                    pw - 64.0,
                    row_h,
                    28.0,
                    rgba(255.0, 255.0, 255.0, 0.16 * t),
                );
            } else {
                solid(
                    batch,
                    rx,
                    ry,
                    pw - 64.0,
                    row_h,
                    28.0,
                    rgba(255.0, 255.0, 255.0, 0.07 * t),
                );
            }
            let cy = ry + row_h * 0.5 - lift_cy * 0.2;
            let d = 46.0;
            let circle_col = if is_f {
                rgba(255.0, 255.0, 255.0, 0.95 * t)
            } else {
                rgba(255.0, 255.0, 255.0, 0.14 * t)
            };
            solid(batch, rx + 24.0, cy - d * 0.5, d, d, d * 0.5, circle_col);
            let glyph_col = if is_f {
                rgba(20.0, 22.0, 28.0, 0.95 * t)
            } else {
                rgba(255.0, 255.0, 255.0, 0.9 * t)
            };
            draw_text(
                batch,
                rx + 24.0 + d * 0.5,
                cy - 10.5,
                3.0,
                glyph_col,
                1,
                glyph,
            );
            let txt_col = if is_f {
                rgba(9., 25., 41., t)
            } else {
                rgba(235.0, 238.0, 245.0, 0.82 * t)
            };
            let label_y = cy - 7.0 * 1.5;
            draw_text(batch, rx + 94.0, label_y, 3.0, txt_col, 0, label);
            let suffix = (action == "__dnd__").then_some(if ui.dnd { "ON" } else { "OFF" });
            if let Some(suf) = suffix {
                let sc = if is_f {
                    txt_col
                } else if suf == "ON" {
                    rgba(140.0, 200.0, 255.0, 0.95 * t)
                } else {
                    rgba(200.0, 205.0, 215.0, 0.7 * t)
                };
                draw_text(batch, rx + pw - 64.0 - 24.0, label_y + 4.0, 2.0, sc, 2, suf);
            }
            y += row_h + 11.0;
        }
        draw_text(
            batch,
            px + pw * 0.5,
            y + 8.0,
            1.5,
            rgba(220.0, 225.0, 235.0, 0.6 * t),
            1,
            "BACK TO CLOSE",
        );
    }

    animating
}

// Use a 16:9 viewport within the surface. Integer rounding avoids
// scaling differences between 720p, 1080p and 2160p.
fn fit_viewport(width: i32, height: i32) -> Option<(i32, i32, i32, i32)> {
    let scale = (width / 16).min(height / 9);
    if scale <= 0 {
        return None;
    }
    let (w, h) = (scale * 16, scale * 9);
    Some(((width - w) / 2, (height - h) / 2, w, h))
}

pub fn render_frame_gl(view_w: i32, view_h: i32) -> Option<bool> {
    let Some((x, y, w, h)) = fit_viewport(view_w, view_h) else {
        return Some(false);
    };

    // Only the GL thread changes textures. Input may update focus while
    // the driver consumes the prepared frame.
    let mut batch = FRAME
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let animating = {
        let apps = crate::APPS.lock().ok()?;
        let mut ui = crate::UI.lock().ok()?;
        let clock = crate::CLOCK.lock().ok()?;
        prepare_frame(&mut batch, &apps, &mut ui, &clock)
    };
    let mut slot = GLSTATE.lock().ok()?;
    if !ensure_gl_locked(&mut slot) {
        return None;
    }
    let st = slot.as_ref()?;
    unsafe {
        gl::Enable(gl::BLEND);
        gl::BlendFunc(gl::SRC_ALPHA, gl::ONE_MINUS_SRC_ALPHA);
        gl::Disable(gl::DEPTH_TEST);
        gl::Disable(gl::SCISSOR_TEST);
        gl::Viewport(x, y, w, h);
        gl::ClearColor(11.0 / 255.0, 14.0 / 255.0, 22.0 / 255.0, 1.0);
        gl::Clear(gl::COLOR_BUFFER_BIT);
        gl::UseProgram(st.program);
        gl::Uniform2f(st.u_viewport, DESIGN_W, DESIGN_H);
    }
    // Flush batches
    unsafe {
        gl::BindBuffer(gl::ARRAY_BUFFER, st.vbo);
        let verts = &batch.vertices;
        gl::BufferData(
            gl::ARRAY_BUFFER,
            (verts.len() * mem::size_of::<Vert>()) as isize,
            verts.as_ptr().cast::<c_void>(),
            gl::DYNAMIC_DRAW,
        );
        let mut first = 0;
        for &(tex, count) in &batch.draws {
            let bind_tex = if tex == FONT_TEX {
                st.font_tex
            } else if tex == 0 {
                st.dummy_tex
            } else {
                tex
            };
            gl::BindTexture(gl::TEXTURE_2D, bind_tex);
            gl::DrawArrays(gl::TRIANGLES, first, count);
            first += count;
        }
        gl::BindBuffer(gl::ARRAY_BUFFER, 0);
    }
    let error = unsafe { gl::GetError() };
    if error != gl::NO_ERROR {
        eprintln!("OpenGL frame failed (0x{error:04x})");
        return None;
    }
    Some(animating)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn visible_window_matches_tile_bounds_throughout_scroll() {
        for len in [0, 1, 6, 7, 100, 4096] {
            for offset in [
                -1400.0, 0.0, 260.0, 1017.0, 1017.01, 1600.0, 130_000.0, 200_000.0,
            ] {
                let expected: Vec<_> = (0..len)
                    .filter(|pos| {
                        let y = row_center(pos / HOME_COLUMNS) - offset;
                        y + 120.0 >= 0.0 && y - 120.0 <= DESIGN_H
                    })
                    .collect();
                assert_eq!(visible_tiles(len, offset).collect::<Vec<_>>(), expected);
            }
        }
    }

    #[test]
    fn panel_settles_without_idle_redraw() {
        let mut batch = Batch::default();
        let mut ui = UiState {
            control_open: true,
            ..Default::default()
        };
        assert!(prepare_frame(&mut batch, &[], &mut ui, "12:30"));
        for _ in 0..60 {
            ui.last_frame = Some(Instant::now() - std::time::Duration::from_millis(17));
            prepare_frame(&mut batch, &[], &mut ui, "12:30");
        }
        assert!(!prepare_frame(&mut batch, &[], &mut ui, "12:30"));
        assert_eq!(ui.panel_t, 1.);
        assert!(batch
            .vertices
            .iter()
            .all(|v| v.pos.iter().all(|p| p.is_finite())));
    }

    #[test]
    fn fire_tv_frames_fit_without_stretch_or_crop() {
        for (w, h) in [(1280, 720), (1920, 1080), (3840, 2160)] {
            assert_eq!(fit_viewport(w, h), Some((0, 0, w, h)));
        }
        assert_eq!(fit_viewport(1440, 1080), Some((0, 135, 1440, 810)));
        assert_eq!(fit_viewport(2560, 1080), Some((320, 0, 1920, 1080)));
        assert_eq!(fit_viewport(-1, 1080), None);
        assert_eq!(fit_viewport(0, 0), None);
    }
}
