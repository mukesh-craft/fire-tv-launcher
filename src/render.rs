mod backdrop;

use self::backdrop::Backdrop;
use crate::font;
use crate::{AppEntry, UiState, HOME_COLUMNS};
use std::ffi::CString;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::mem;
use std::os::raw::{c_char, c_void};
use std::ptr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
#[cfg(target_os = "android")]
use std::sync::OnceLock;
use std::time::Instant;

pub const DESIGN_W: f32 = 1920.0;
pub const DESIGN_H: f32 = 1080.0;
const SAFE_X: f32 = 80.0;
const SAFE_Y: f32 = 60.0;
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

pub const NAV_LABELS: [&str; 4] = ["Home", "Apps", "Library", "Search"];

pub const CONTROL_GROUPS: [(&str, &[usize]); 3] = [
    ("Quick controls", &[8, 2, 3, 9]),
    ("App actions", &[0, 6, 4, 1]),
    ("Launcher", &[10, 7, 5]),
];

pub fn control_section(index: usize) -> usize {
    CONTROL_GROUPS
        .iter()
        .position(|(_, items)| items.contains(&index))
        .unwrap_or(0)
}

pub const CONTROLS: [(&str, &str); 11] = [
    ("__manage__", "App options"),
    ("__search__", "Search apps"),
    ("__dnd__", "Do Not Disturb"),
    ("__audio__", "Sound"),
    ("__show_all__", "Show hidden apps"),
    ("__firefox__", "Browser"),
    ("__hide__", "Hide focused app"),
    ("__library__", "Library"),
    ("__wifi__", "Wi-Fi settings"),
    ("__power__", "Power off"),
    ("__settings__", "Settings"),
];

const FONT_TEX: u32 = u32::MAX;
const SCENE_TEX: u32 = u32::MAX - 1;
// A GL texture name can be reused after eviction; include successful uploads
// in the capture key even if the geometry and texture names match.
static TEXTURE_EPOCH: AtomicUsize = AtomicUsize::new(0);

#[repr(C)]
#[derive(Clone, Copy)]
struct Vert {
    pos: [f32; 2],
    uv: [f32; 2],
    local: [f32; 2],
    size: [f32; 2],
    params: [f32; 2],
    color: [f32; 4],
}

struct GlState {
    program: u32,
    vbo: u32,
    font_tex: u32,
    dummy_tex: u32,
    u_viewport: i32,
    backdrop: Backdrop,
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
    texture(rgba, w, h, gl::RGBA, gl::UNSIGNED_BYTE, 4)
}

pub fn upload_title(alpha: &[u8], w: i32, h: i32) -> u32 {
    texture(alpha, w, h, gl::ALPHA, gl::UNSIGNED_BYTE, 1)
}

pub fn upload_wallpaper(rgb565: &[u8], w: i32, h: i32) -> u32 {
    texture(rgb565, w, h, gl::RGB, gl::UNSIGNED_SHORT_5_6_5, 2)
}

fn texture(pixels: &[u8], w: i32, h: i32, format: u32, kind: u32, bytes_per_pixel: usize) -> u32 {
    if w <= 0
        || h <= 0
        || (w as usize)
            .checked_mul(h as usize)
            .and_then(|n| n.checked_mul(bytes_per_pixel))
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
            kind,
            pixels.as_ptr().cast::<c_void>(),
        );
        if gl::GetError() != gl::NO_ERROR {
            gl::DeleteTextures(1, &tex);
            return 0;
        }
        TEXTURE_EPOCH.fetch_add(1, Ordering::Relaxed);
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

const VS: &str = "
        attribute vec2 a_pos;
        attribute vec2 a_uv;
        attribute vec2 a_local;
        attribute vec2 a_size;
        attribute vec2 a_params;
        attribute vec4 a_color;
        #ifdef GL_FRAGMENT_PRECISION_HIGH
        #define SHARED_PRECISION highp
        #else
        #define SHARED_PRECISION mediump
        #endif
        uniform vec2 u_viewport;
        varying SHARED_PRECISION vec2 v_uv;
        varying SHARED_PRECISION vec2 v_local;
        varying SHARED_PRECISION vec2 v_size;
        varying SHARED_PRECISION vec4 v_color;
        varying SHARED_PRECISION vec2 v_params;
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
        #ifdef GL_FRAGMENT_PRECISION_HIGH
        #define SHARED_PRECISION highp
        #else
        #define SHARED_PRECISION mediump
        #endif
        precision SHARED_PRECISION float;
        varying SHARED_PRECISION vec2 v_uv;
        varying SHARED_PRECISION vec2 v_local;
        varying SHARED_PRECISION vec2 v_size;
        varying SHARED_PRECISION vec4 v_color;
        varying SHARED_PRECISION vec2 v_params;
        uniform sampler2D u_tex;
        vec3 ambient(vec2 uv, vec3 tint) {
            vec2 d = uv - vec2(0.77, 0.30);
            float glow = max(0.0, 1.0 - dot(d,d)*1.65);
            vec3 base = mix(vec3(0.045,0.075,0.13), vec3(0.015,0.025,0.05), uv.y);
            return base + (tint*0.55 + vec3(0.02,0.13,0.15))*glow*glow;
        }
        vec3 wallpaper(vec2 uv) {
            float bottom = smoothstep(0.45, 1.0, uv.y);
            float top = 1.0 - smoothstep(0.0, 0.35, uv.y);
            return texture2D(u_tex, uv).rgb * mix(1.0, 0.58, bottom) * mix(0.78, 1.0, 1.0 - top);
        }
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
                col = ambient(v_uv, v_color.rgb);
            } else if (mode < 4.5) {
                col = wallpaper(v_uv);
            }
            if (mode < 2.5 || mode >= 4.5) {
                vec2 half_size = v_size * 0.5;
                vec2 q = abs(v_local) - half_size + vec2(radius);
                vec2 edge = max(q, vec2(0.0));
                float edge_len = length(edge);
                float sdf = edge_len + min(max(q.x, q.y), 0.0) - radius;
                float aa = 1.0 - smoothstep(-0.75, 0.75, sdf);
                if (aa * alpha < 0.003) {
                    discard;
                }
                alpha *= aa;
                if (mode >= 4.5) {
                    // Distance and normal of the rounded silhouette. Along a
                    // flat edge only the perpendicular coordinate should bend.
                    vec2 axis = q.x > q.y ? vec2(1.0, 0.0) : vec2(0.0, 1.0);
                    vec2 outward = sign(v_local) * (edge_len > 0.01 ? edge / edge_len : axis);
                    float depth = max(-sdf, 0.0);
                    float width = min(radius * 0.84, 38.0);
                    float slope = 0.94 * (1.0 - smoothstep(0.0, width, depth));
                    vec3 normal = vec3(outward * slope, sqrt(1.0 - slope * slope));
                    vec3 ray = refract(vec3(0.0, 0.0, -1.0), normal, 0.67);
                    vec2 bend = (ray.xy / max(-ray.z, 0.4)) * vec2(0.047, 0.083);
                    vec2 bent = clamp(v_uv + bend, 0.0, 1.0);
                    vec3 scene;
                    if (mode >= 6.5) {
                        // Framebuffers are bottom-up; image uploads are top-down.
                        scene = texture2D(u_tex, vec2(bent.x, 1.0 - bent.y)).rgb;
                    } else if (mode >= 5.5) {
                        scene = wallpaper(bent);
                    } else {
                        scene = ambient(bent, vec3(0.05, 0.09, 0.14));
                    }

                    // A grazing rim, directional light, and a darker inner edge
                    // give the silhouette depth without a second texture fetch.
                    float facing = 1.0 - normal.z;
                    float fresnel = facing * facing;
                    float upper = clamp(dot(outward, vec2(-0.53, -0.85)), 0.0, 1.0);
                    float rim = 1.0 - smoothstep(0.0, 3.6, depth);
                    float interior = smoothstep(2.0, 7.0, depth) * (1.0 - smoothstep(7.0, 19.0, depth));
                    vec2 light_delta = v_local / max(half_size, vec2(1.0)) - v_color.xy;
                    float highlight = max(0.0, 1.0 - dot(light_delta, light_delta) * 0.45);
                    float shine = rim * (0.10 + 0.30 * upper + 0.18 * highlight)
                        + fresnel * (0.11 + 0.48 * upper);
                    col = mix(scene, vec3(0.031, 0.052, 0.085), v_color.z) * (1.0 - interior * 0.16)
                        + shine * vec3(0.79, 0.89, 1.0);
                } else if (mode < 1.5) {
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
            2,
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
            backdrop: Backdrop::default(),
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
    capture_end: Option<usize>,
    capture_vertices: usize,
    split_draw: bool,
}

static FRAME: Mutex<Batch> = Mutex::new(Batch {
    vertices: Vec::new(),
    draws: Vec::new(),
    advances: None,
    capture_end: None,
    capture_vertices: 0,
    split_draw: false,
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
    let previous = if std::mem::take(&mut batch.split_draw) {
        None
    } else {
        batch.draws.last_mut()
    };
    match previous {
        Some((t, count)) if *t == tex => *count += 6,
        _ => batch.draws.push((tex, 6)),
    }
    for (pos, uvp, local) in corners {
        batch.vertices.push(Vert {
            pos,
            uv: uvp,
            local,
            size: [w, h],
            params: [radius, mode],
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

#[derive(Clone, Copy)]
struct Material {
    wallpaper: u32,
    tint: [f32; 4],
    opaque: bool,
    light: [f32; 2],
    density: f32,
}

impl Material {
    fn panel(self, batch: &mut Batch, rect: [f32; 4], radius: f32, opacity: f32) {
        let [x, y, w, h] = rect;
        solid(
            batch,
            x - 3.,
            y + 9.,
            w + 6.,
            h + 6.,
            radius + 3.,
            rgba(0., 0., 0., opacity * 0.32),
        );
        if self.opaque {
            solid(batch, x, y, w, h, radius, rgba(22., 33., 51., opacity));
            return;
        }
        let mode = match self.wallpaper {
            0 => 5.0,
            SCENE_TEX => 7.0,
            _ => 6.0,
        };
        push_quad(
            batch,
            self.wallpaper,
            x,
            y,
            w,
            h,
            [
                x / DESIGN_W,
                y / DESIGN_H,
                (x + w) / DESIGN_W,
                (y + h) / DESIGN_H,
            ],
            radius,
            mode,
            [self.light[0], self.light[1], self.density, opacity],
        );
    }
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

#[derive(Clone, Copy)]
struct LabelStyle {
    height: f32,
    max_width: f32,
}
const DRAWER_LABEL: LabelStyle = LabelStyle {
    height: 40.0,
    max_width: 246.0,
};
fn label_dimensions(width: i32, height: i32, style: LabelStyle) -> (f32, f32) {
    let scale = (style.height / height as f32).min(style.max_width / width as f32);
    (width as f32 * scale, height as f32 * scale)
}

fn draw_app_label(
    batch: &mut Batch,
    app: &AppEntry,
    x: f32,
    y: f32,
    style: LabelStyle,
    color: [f32; 4],
    align: u8,
) {
    let LabelStyle { height, max_width } = style;
    if app.title_tex == 0 || app.title_width <= 0 || app.title_height <= 0 {
        let fallback = if app.label.is_ascii() && !app.label.trim().is_empty() {
            &app.label
        } else {
            app.package.rsplit('.').next().unwrap_or("App")
        };
        let scale = height / 11.0;
        let mut end = fallback.len().min(60);
        let limit = max_width - batch.width("...", scale) - 4.0 * scale;
        while end > 0 && batch.width(&fallback[..end], scale) > limit {
            end -= 1;
        }
        if end == fallback.len() {
            draw_text(batch, x, y, scale, color, align, fallback);
        } else {
            let mut text = String::with_capacity(end + 3);
            text.push_str(&fallback[..end]);
            text.push_str("...");
            draw_text(batch, x, y, scale, color, align, &text);
        }
        return;
    }
    let (w, h) = label_dimensions(app.title_width, app.title_height, style);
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

fn draw_navigation(batch: &mut Batch, ui: &UiState, material: Material, time: &str) {
    let w = 164.0;
    let nav_material = if ui.nav_focus && ui.nav_idx < NAV_LABELS.len() && !ui.control_open {
        Material {
            light: [-0.75 + 0.5 * ui.nav_idx as f32, -0.72],
            ..material
        }
    } else {
        material
    };
    nav_material.panel(batch, [SAFE_X, SAFE_Y, w * 4. + 24., 64.], 32., 1.);
    for (idx, label) in NAV_LABELS.iter().enumerate() {
        let x = SAFE_X + 12. + w * idx as f32;
        let focused = ui.nav_focus && ui.nav_idx == idx && !ui.control_open;
        let active = ui.row == idx;
        if focused {
            solid(batch, x, SAFE_Y + 9., w, 50., 25., rgba(0., 0., 0., 0.37));
            solid(batch, x, SAFE_Y + 7., w, 50., 25., [1.0; 4]);
        } else if active {
            solid(
                batch,
                x,
                SAFE_Y + 7.,
                w,
                50.,
                25.,
                rgba(220., 237., 255., 0.20),
            );
        }
        draw_text(
            batch,
            x + w * 0.5,
            SAFE_Y + 20.,
            3.,
            if focused {
                rgba(12., 25., 41., 1.)
            } else {
                [1.; 4]
            },
            1,
            label,
        );
    }
    let pill_w = (batch.width(time, 3.) + 82.).max(204.);
    let x = DESIGN_W - SAFE_X - pill_w;
    material.panel(batch, [x, SAFE_Y, pill_w, 64.], 32., 1.);
    let focused = ui.nav_focus && ui.nav_idx == NAV_LABELS.len() && !ui.control_open;
    if focused {
        solid(batch, x + 5., SAFE_Y + 5., pill_w - 10., 54., 27., [1.; 4]);
    }
    let color = if focused {
        rgba(12., 25., 41., 1.)
    } else {
        [1.; 4]
    };
    draw_text(
        batch,
        x + (pill_w - 44.) * 0.5,
        SAFE_Y + 20.,
        3.,
        color,
        1,
        time,
    );
    control_symbol(batch, 10, x + pill_w - 34., SAFE_Y + 32., 0.6, color);
}

fn line(batch: &mut Batch, a: [f32; 2], b: [f32; 2], width: f32, color: [f32; 4]) {
    let d = [b[0] - a[0], b[1] - a[1]];
    let len = (d[0] * d[0] + d[1] * d[1]).sqrt();
    let center = [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
    solid(
        batch,
        center[0] - (len + width) * 0.5,
        center[1] - width * 0.5,
        len + width,
        width,
        width * 0.5,
        color,
    );
    let start = batch.vertices.len() - 6;
    for vertex in &mut batch.vertices[start..] {
        let [x, y] = vertex.local;
        vertex.pos = [
            center[0] + (x * d[0] - y * d[1]) / len,
            center[1] + (x * d[1] + y * d[0]) / len,
        ];
    }
}

fn control_symbol(batch: &mut Batch, idx: usize, x: f32, y: f32, scale: f32, color: [f32; 4]) {
    let paths: &[&[(i8, i8)]] = match idx {
        0 => &[
            &[(-12, -8), (12, -8)],
            &[(-12, 0), (12, 0)],
            &[(-12, 8), (12, 8)],
        ],
        1 => &[
            &[
                (-11, -3),
                (-7, -10),
                (2, -12),
                (9, -7),
                (10, 2),
                (4, 9),
                (-5, 9),
                (-11, 3),
                (-11, -3),
            ],
            &[(8, 7), (14, 13)],
        ],
        2 => &[&[
            (10, 7),
            (4, 12),
            (-5, 11),
            (-12, 4),
            (-12, -5),
            (-6, -12),
            (0, -14),
            (-3, -7),
            (-2, 0),
            (3, 5),
            (10, 7),
        ]],
        3 => &[
            &[
                (-13, -4),
                (-7, -4),
                (1, -11),
                (1, 11),
                (-7, 4),
                (-13, 4),
                (-13, -4),
            ],
            &[(7, -5), (9, 0), (7, 5)],
            &[(11, -9), (15, 0), (11, 9)],
        ],
        4 => &[
            &[
                (-12, 0),
                (-3, -8),
                (3, -8),
                (12, 0),
                (3, 8),
                (-3, 8),
                (-12, 0),
            ],
            &[(-2, 0), (2, 0)],
        ],
        5 => &[
            &[
                (-12, -4),
                (-5, -11),
                (5, -11),
                (12, -4),
                (12, 4),
                (5, 11),
                (-5, 11),
                (-12, 4),
                (-12, -4),
            ],
            &[(-12, 0), (12, 0)],
            &[(-2, -11), (-6, 0), (-2, 11)],
            &[(2, -11), (6, 0), (2, 11)],
        ],
        6 => &[
            &[
                (-12, 0),
                (-3, -8),
                (3, -8),
                (12, 0),
                (3, 8),
                (-3, 8),
                (-12, 0),
            ],
            &[(-11, 11), (11, -11)],
        ],
        7 => &[
            &[(-11, -10), (-11, 10)],
            &[(-4, -10), (-4, 10)],
            &[(3, -10), (3, 10)],
            &[(8, -9), (13, 10)],
        ],
        8 => &[
            &[(-14, -5), (-8, -9), (0, -11), (8, -9), (14, -5)],
            &[(-9, 0), (-4, -3), (4, -3), (9, 0)],
            &[(-4, 5), (0, 3), (4, 5)],
            &[(-1, 10), (1, 10)],
        ],
        9 => &[
            &[
                (-7, -7),
                (-11, -3),
                (-12, 4),
                (-8, 10),
                (0, 13),
                (8, 10),
                (12, 4),
                (11, -3),
                (7, -7),
            ],
            &[(0, -14), (0, 0)],
        ],
        _ => &[
            &[(-12, -8), (12, -8)],
            &[(-12, 0), (12, 0)],
            &[(-12, 8), (12, 8)],
            &[(-6, -12), (-6, -4)],
            &[(5, -4), (5, 4)],
            &[(-3, 4), (-3, 12)],
        ],
    };
    for path in paths {
        for pair in path.windows(2) {
            let at = |v: (i8, i8)| [x + v.0 as f32 * scale, y + v.1 as f32 * scale];
            line(batch, at(pair[0]), at(pair[1]), 2.8 * scale, color);
        }
    }
}

const CONTROL_W: f32 = 704.;
const CONTROL_H: f32 = 664.;

fn control_light(ui: &UiState) -> [f32; 2] {
    let section = control_section(ui.control_idx);
    let (x, y) = if ui.control_tabs {
        (136. + section as f32 * 216., 153.)
    } else {
        let index = CONTROL_GROUPS[section]
            .1
            .iter()
            .position(|&idx| idx == ui.control_idx)
            .unwrap_or(0);
        (
            188. + (index % 2) as f32 * 328.,
            286. + (index / 2) as f32 * 168.,
        )
    };
    [x * 2. / CONTROL_W - 1., y * 2. / CONTROL_H - 1.]
}

fn draw_controls(
    batch: &mut Batch,
    ui: &UiState,
    material: Material,
    time: &str,
    date: &str,
    has_app: bool,
) {
    let t = ui.panel_t;
    let w = CONTROL_W;
    let x = DESIGN_W - SAFE_X - w + (1. - t) * 49.;
    let y = SAFE_Y + 82.;
    let section = control_section(ui.control_idx);

    solid(
        batch,
        0.,
        0.,
        DESIGN_W,
        DESIGN_H,
        0.,
        rgba(4., 9., 19., 0.47 * t),
    );
    material.panel(batch, [x, y, w, CONTROL_H], 53., t);

    let white = rgba(250., 253., 255., t);
    let ink = rgba(12., 25., 41., t);
    draw_text(batch, x + 36., y + 40., 4.5, white, 0, "Control Center");
    draw_text(batch, x + w - 36., y + 39., 3.3, white, 2, time);
    draw_text(
        batch,
        x + w - 36.,
        y + 81.,
        2.5,
        rgba(211., 225., 245., t),
        2,
        date,
    );

    // One segmented track. Selection, remote focus, and toggle state remain
    // distinct; icons/labels stay sharp above the optical layer.
    solid(
        batch,
        x + 28.,
        y + 120.,
        w - 56.,
        66.,
        33.,
        rgba(3., 10., 22., t * 0.41),
    );
    for (idx, &(label, _)) in CONTROL_GROUPS.iter().enumerate() {
        let left = x + 34. + idx as f32 * 213.;
        let focused = ui.control_tabs && idx == section;
        if idx == section {
            let fill = if focused {
                white
            } else {
                rgba(193., 226., 255., t * 0.25)
            };
            solid(batch, left, y + 126., 210., 54., 27., fill);
        }
        // The startup atlas is wider than the Android font. Keep its longest
        // category label inside the segment too, including breathing room.
        let scale = 2.85_f32.min(184.0 / batch.width(label, 1.0));
        draw_text(
            batch,
            left + 105.,
            y + 153. - 4. * scale,
            scale,
            if focused { ink } else { white },
            1,
            label,
        );
    }

    for (pos, &idx) in CONTROL_GROUPS[section].1.iter().enumerate() {
        let left = x + 28. + (pos % 2) as f32 * 328.;
        let top = y + 213. + (pos / 2) as f32 * 168.;
        let focused = !ui.control_tabs && idx == ui.control_idx;
        let active = idx == 2 && ui.dnd;
        let disabled = idx == 6 && !has_app;
        if focused {
            solid(
                batch,
                left - 2.,
                top + 3.,
                324.,
                159.,
                35.,
                rgba(2., 7., 16., t * 0.42),
            );
            solid(batch, left, top, 320., 154., 33., white);
        } else {
            let border = if active {
                rgba(167., 217., 255., t * 0.46)
            } else {
                rgba(210., 232., 255., t * 0.14)
            };
            let fill = if active {
                rgba(35., 80., 119., t * 0.86)
            } else {
                rgba(20., 32., 51., t * 0.65)
            };
            solid(batch, left, top, 320., 154., 33., border);
            solid(batch, left + 1.5, top + 1.5, 317., 151., 31.5, fill);
        }
        let mut color = if focused { ink } else { white };
        if disabled {
            color[3] *= 0.55;
        }
        control_symbol(batch, idx, left + 160., top + 49., 1.32, color);
        draw_text(
            batch,
            left + 160.,
            top + 84.,
            3.1,
            color,
            1,
            CONTROLS[idx].1,
        );
        if idx == 2 {
            draw_text(
                batch,
                left + 160.,
                top + 118.,
                2.1,
                color,
                1,
                if active { "On" } else { "Off" },
            );
        }
    }
    solid(
        batch,
        x + 36.,
        y + 564.,
        w - 72.,
        1.5,
        0.75,
        rgba(210., 228., 255., 0.19 * t),
    );
    draw_text(
        batch,
        x + w * 0.5,
        y + 593.,
        2.65,
        rgba(212., 228., 246., t),
        1,
        if ui.control_tabs {
            "Back to close"
        } else {
            "Back to categories"
        },
    );
}

fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

fn target_for_row(row: usize) -> f32 {
    match row {
        0 => 1.10,
        2 => 1.07,
        _ => 1.10,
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
    let radius = radius * scale;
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
    let first = boundary(&|center| center + 128.0 < 0.0);
    let end = boundary(&|center| center - 128.0 <= DESIGN_H);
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
    batch.capture_end = None;
    batch.capture_vertices = 0;
    batch.split_draw = false;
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
    let mut animating = ui.panel_t != panel_target
        || ui
            .anim_started
            .is_some_and(|started| now.duration_since(started).as_secs_f32() < 0.18);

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
    let wall = crate::wallpaper_tex();
    let material = Material {
        wallpaper: wall,
        tint: [0.05, 0.09, 0.14, 1.0],
        opaque: crate::reduce_transparency(),
        light: [-0.46, -0.75],
        density: 0.37,
    };
    // One opaque backdrop. Focus, scroll, and time never change the image.
    push_quad(
        batch,
        wall,
        0.,
        0.,
        DESIGN_W,
        DESIGN_H,
        [0., 0., 1., 1.],
        0.,
        if wall == 0 { 3. } else { 4. },
        material.tint,
    );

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
        if 1012.0 - offset > 0.0 {
            material.panel(
                batch,
                [SAFE_X, 784.0 - offset, DESIGN_W - SAFE_X * 2.0, 234.0],
                52.0,
                1.0,
            );
        }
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
                let is_f = !ui.nav_focus
                    && if row == 0 {
                        ui.row == 0 && pos == ui.fav_col
                    } else {
                        ui.row == 1 && pos == ui.dock_col
                    };
                if is_f != selected {
                    continue;
                }
                let cx = 232.0 + col as f32 * 291.2;
                draw_card(
                    batch,
                    apps[gi].tex,
                    cx,
                    cy,
                    256.0,
                    TILE_HEIGHT,
                    27.0,
                    scale_for(ui, row, pos, is_f),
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
                if row == 1 || is_f {
                    draw_app_label(
                        batch,
                        &apps[gi],
                        cx,
                        cy + 88.0,
                        if row == 0 {
                            LabelStyle {
                                height: 34.,
                                ..DRAWER_LABEL
                            }
                        } else {
                            DRAWER_LABEL
                        },
                        if is_f {
                            [1.0; 4]
                        } else {
                            rgba(218., 231., 246., 1.0)
                        },
                        1,
                    );
                }
            }
        }
    }

    let (time, date) = clock.split_once('|').unwrap_or((clock, ""));
    draw_navigation(batch, ui, material, time);
    if ui.panel_t > 0.001 {
        let mut overlay = material;
        if !overlay.opaque {
            let target = control_light(ui);
            for (value, to) in ui.glass_light.iter_mut().zip(target) {
                *value += (to - *value) * (panel_step * 1.9).min(1.0);
                if (to - *value).abs() < 0.015 {
                    *value = to;
                } else {
                    animating = true;
                }
            }
            overlay.light = ui.glass_light;
            batch.capture_end = Some(batch.draws.len());
            batch.capture_vertices = batch.vertices.len();
            batch.split_draw = true;
            overlay.wallpaper = SCENE_TEX;
        }
        overlay.density = 0.68;
        draw_controls(batch, ui, overlay, time, date, focused.is_some());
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

impl Batch {
    fn backdrop_key(&self, draw_end: usize) -> u64 {
        // Vert is repr(C), with 14 tightly packed f32s and no padding. Hash
        // only the underlay so panel motion and focus don't regenerate it.
        const _: () = assert!(mem::size_of::<Vert>() == 14 * mem::size_of::<f32>());
        let underlay = &self.vertices[..self.capture_vertices];
        let bytes = unsafe {
            std::slice::from_raw_parts(underlay.as_ptr().cast::<u8>(), mem::size_of_val(underlay))
        };
        let mut hash = DefaultHasher::new();
        hash.write(bytes);
        self.draws[..draw_end].hash(&mut hash);
        TEXTURE_EPOCH.load(Ordering::Relaxed).hash(&mut hash);
        hash.finish()
    }

    fn use_wallpaper_fallback(&mut self) {
        let wallpaper = self.draws[0].0;
        let mode = if wallpaper == 0 { 5.0 } else { 6.0 };
        for (texture, _) in &mut self.draws {
            if *texture == SCENE_TEX {
                *texture = wallpaper;
            }
        }
        for vertex in &mut self.vertices[self.capture_vertices..] {
            if vertex.params[1] == 7.0 {
                vertex.params[1] = mode;
            }
        }
    }

    fn upload_vertices(&self) {
        unsafe {
            gl::BufferData(
                gl::ARRAY_BUFFER,
                mem::size_of_val(self.vertices.as_slice()) as isize,
                self.vertices.as_ptr().cast::<c_void>(),
                gl::DYNAMIC_DRAW,
            );
        }
    }
}

#[derive(Clone, Copy)]
struct DrawTextures {
    font: u32,
    dummy: u32,
    scene: u32,
}

fn draw_layers(draws: &[(u32, i32)], textures: DrawTextures) {
    unsafe {
        gl::Disable(gl::BLEND);
        let mut first = 0;
        for &(tex, count) in draws {
            let bind_tex = match tex {
                FONT_TEX => textures.font,
                SCENE_TEX => textures.scene,
                0 => textures.dummy,
                _ => tex,
            };
            gl::BindTexture(gl::TEXTURE_2D, bind_tex);
            if first == 0 {
                // The first quad covers the viewport with an opaque backdrop.
                gl::DrawArrays(gl::TRIANGLES, 0, 6);
                gl::Enable(gl::BLEND);
                if count > 6 {
                    gl::DrawArrays(gl::TRIANGLES, 6, count - 6);
                }
            } else {
                gl::DrawArrays(gl::TRIANGLES, first, count);
            }
            first += count;
        }
    }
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
    let st = slot.as_mut()?;
    let mut textures = DrawTextures {
        font: st.font_tex,
        dummy: st.dummy_tex,
        scene: 0,
    };
    unsafe {
        gl::BlendFunc(gl::SRC_ALPHA, gl::ONE_MINUS_SRC_ALPHA);
        gl::Disable(gl::DEPTH_TEST);
        gl::Disable(gl::SCISSOR_TEST);
        gl::UseProgram(st.program);
        gl::Uniform2f(st.u_viewport, DESIGN_W, DESIGN_H);
        gl::BindBuffer(gl::ARRAY_BUFFER, st.vbo);
    }
    if matches!(st.backdrop, Backdrop::Unavailable) && batch.capture_end.take().is_some() {
        batch.use_wallpaper_fallback();
    }
    // The underlay pass reads the same vertex upload as the display pass.
    batch.upload_vertices();
    if let Some(end) = batch.capture_end {
        let key = batch.backdrop_key(end);
        if let Some(scene) = st
            .backdrop
            .render(key, || draw_layers(&batch.draws[..end], textures))
        {
            textures.scene = scene;
        } else {
            // Keep even drivers with unusable FBOs on the native renderer.
            batch.use_wallpaper_fallback();
            batch.upload_vertices();
        }
    }
    unsafe {
        gl::Viewport(x, y, w, h);
        if w != view_w || h != view_h {
            gl::ClearColor(11.0 / 255.0, 14.0 / 255.0, 22.0 / 255.0, 1.0);
            gl::Clear(gl::COLOR_BUFFER_BIT);
        }
    }
    draw_layers(&batch.draws, textures);
    unsafe { gl::BindBuffer(gl::ARRAY_BUFFER, 0) };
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
    #[ignore = "manual release-mode CPU profile; no GL context or Android required"]
    fn host_frame_profile() {
        let apps: Vec<AppEntry> = (0..120)
            .map(|i| AppEntry {
                package: format!("profile.app{i}"),
                label: format!("Application {i}"),
                updated_at: 0,
                tex: i + 1,
                title_tex: i + 121,
                title_width: 184,
                title_height: 56,
                width: 192,
                height: 108,
                artwork_attempted: true,
                artwork_last_used: None,
                artwork_required_bytes: 0,
                artwork_failures: 0,
                artwork_retry_at: None,
            })
            .collect();
        let mut ui = UiState::default();
        ui.visible.extend(0..apps.len());
        let mut batch = Batch::default();
        let mut cycle = |n| {
            for i in 0..n {
                ui.control_open = i / 128 % 4 == 3;
                ui.row = usize::from(i / 128 % 4 != 0);
                ui.dock_col = HOME_COLUMNS + i / 16 % (apps.len() - HOME_COLUMNS);
                std::hint::black_box(prepare_frame(
                    &mut batch,
                    &apps,
                    &mut ui,
                    "09:41|SAT, JAN 2",
                ));
                std::hint::black_box(&batch.vertices);
            }
        };
        cycle(5_000);
        let mut samples = [0.0f64; 7];
        for sample in &mut samples {
            let start = Instant::now();
            cycle(25_000);
            *sample = start.elapsed().as_secs_f64() * 1_000_000. / 25_000.;
        }
        samples.sort_by(f64::total_cmp);
        println!(
            "CPU preparation: {:.2} us/frame median batch, range {:.2}–{:.2} us/frame",
            samples[3], samples[0], samples[6]
        );
        println!(
            "Reusable batch payload capacity: {} bytes",
            batch.vertices.capacity() * mem::size_of::<Vert>()
                + batch.draws.capacity() * mem::size_of::<(u32, i32)>()
        );
    }

    #[test]
    fn capture_tracks_only_the_scene_behind_the_panel() {
        let mut batch = Batch::default();
        let mut ui = UiState::default();
        prepare_frame(&mut batch, &[], &mut ui, "12:30");
        assert!(batch.capture_end.is_none());

        ui.control_open = true;
        ui.panel_t = 1.0;
        prepare_frame(&mut batch, &[], &mut ui, "12:30");
        let end = batch.capture_end.unwrap();
        assert_eq!(
            batch.draws[..end]
                .iter()
                .map(|(_, count)| *count as usize)
                .sum::<usize>(),
            batch.capture_vertices
        );
        assert!(batch.draws[..end].iter().all(|(tex, _)| *tex != SCENE_TEX));
        assert!(batch.draws[end..].iter().any(|(tex, _)| *tex == SCENE_TEX));
        let initial = batch.backdrop_key(end);

        ui.control_tabs = true;
        ui.control_idx = 8;
        prepare_frame(&mut batch, &[], &mut ui, "12:30");
        assert_eq!(initial, batch.backdrop_key(batch.capture_end.unwrap()));
        prepare_frame(&mut batch, &[], &mut ui, "12:31");
        assert_ne!(initial, batch.backdrop_key(batch.capture_end.unwrap()));
        batch.use_wallpaper_fallback();
        assert!(batch.draws.iter().all(|(tex, _)| *tex != SCENE_TEX));
        assert!(batch.vertices.iter().all(|vertex| vertex.params[1] != 7.0));
    }

    #[test]
    fn drawer_masks_keep_readable_height_and_clearance_in_each_column() {
        let (width, height) = label_dimensions(336, 56, DRAWER_LABEL);
        assert!(height >= 38.0);
        assert!(width <= 246.0);
        let (short_width, short_height) = label_dimensions(90, 56, DRAWER_LABEL);
        assert_eq!(short_height, DRAWER_LABEL.height);
        assert!(short_width < width);
    }

    #[test]
    fn wallpaper_fade_uses_ordered_edges() {
        assert!(FS.contains("1.0 - smoothstep(0.0, 0.35, uv.y)"));
        assert!(!FS.contains("smoothstep(0.35, 0.0"));
    }

    #[test]
    fn visible_window_matches_tile_bounds_throughout_scroll() {
        for len in [0, 1, 6, 7, 100, 4096] {
            for offset in [
                -1400.0, 0.0, 260.0, 1017.0, 1017.01, 1600.0, 130_000.0, 200_000.0,
            ] {
                let expected: Vec<_> = (0..len)
                    .filter(|pos| {
                        let y = row_center(pos / HOME_COLUMNS) - offset;
                        y + 128.0 >= 0.0 && y - 128.0 <= DESIGN_H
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
