#!/usr/bin/env python3
"""Compile and link the actual launcher shaders on a host with Mesa EGL and GLES2."""
import ctypes as c
import os
from pathlib import Path
import re

os.environ.setdefault("EGL_PLATFORM", "surfaceless")
os.environ.setdefault("MESA_GLES_VERSION_OVERRIDE", "2.0")
egl = c.CDLL("libEGL.so.1")
gl = c.CDLL("libGLESv2.so.2")
ints = c.POINTER(c.c_int)
ptr = c.c_void_p


def api(lib, name, result, *args):
    fn = getattr(lib, name)
    fn.restype = result
    fn.argtypes = args
    return fn


def require(ok, message):
    if not ok:
        raise RuntimeError(message)


display = api(egl, "eglGetDisplay", ptr, ptr)(None)
initialize = api(egl, "eglInitialize", c.c_uint, ptr, ints, ints)
require(initialize(display, None, None), "EGL initialization failed")
terminate = api(egl, "eglTerminate", c.c_uint, ptr)
try:
    attrs = (c.c_int * 5)(0x3033, 1, 0x3040, 4, 0x3038)
    config, count = ptr(), c.c_int()
    choose = api(egl, "eglChooseConfig", c.c_uint, ptr, ints, c.POINTER(ptr), c.c_int, ints)
    require(choose(display, attrs, c.byref(config), 1, c.byref(count)) and count.value == 1,
            "No GLES2 pbuffer configuration")
    create_surface = api(egl, "eglCreatePbufferSurface", ptr, ptr, ptr, ints)
    surface = create_surface(display, config, (c.c_int * 5)(0x3057, 16, 0x3056, 16, 0x3038))
    create_context = api(egl, "eglCreateContext", ptr, ptr, ptr, ptr, ints)
    context = create_context(display, config, None, (c.c_int * 3)(0x3098, 2, 0x3038))
    current = api(egl, "eglMakeCurrent", c.c_uint, ptr, ptr, ptr, ptr)
    require(context and surface and current(display, surface, surface, context),
            "Failed to make the GLES2 context current")

    get_string = api(gl, "glGetString", c.c_char_p, c.c_uint)
    version = get_string(0x1F02).decode()
    require(version.startswith("OpenGL ES 2.0"), f"Expected GLES2, got {version}")
    print(version)
    source = (Path(__file__).resolve().parents[1] / "src/render.rs").read_text()
    shaders = dict(re.findall(r'const (VS|FS): &str = "(.*?)";', source, re.S))

    def shader(kind, text):
        name = api(gl, "glCreateShader", c.c_uint, c.c_uint)(kind)
        add_source = api(gl, "glShaderSource", None, c.c_uint, c.c_int,
                         c.POINTER(c.c_char_p), ints)
        add_source(name, 1, c.byref(c.c_char_p(text.encode())), None)
        api(gl, "glCompileShader", None, c.c_uint)(name)
        check(name, 0x8B81, "Shader")
        return name

    def check(name, flag, obj):
        status = c.c_int()
        api(gl, f"glGet{obj}iv", None, c.c_uint, c.c_uint, ints)(name, flag, c.byref(status))
        if not status.value:
            log = c.create_string_buffer(4096)
            api(gl, f"glGet{obj}InfoLog", None, c.c_uint, c.c_int, ints, ptr)(
                name, len(log), None, log)
            raise RuntimeError(log.value.decode())

    for force_mediump in (False, True):
        program = api(gl, "glCreateProgram", c.c_uint)()
        attach = api(gl, "glAttachShader", None, c.c_uint, c.c_uint)
        for stage, kind in (("VS", 0x8B31), ("FS", 0x8B30)):
            text = shaders[stage]
            if force_mediump:
                text = text.replace("#ifdef GL_FRAGMENT_PRECISION_HIGH", "#if 0")
            compiled = shader(kind, text)
            attach(program, compiled)
            api(gl, "glDeleteShader", None, c.c_uint)(compiled)
        api(gl, "glLinkProgram", None, c.c_uint)(program)
        check(program, 0x8B82, "Program")
        api(gl, "glDeleteProgram", None, c.c_uint)(program)
        print(f"Compile and link passed ({'mediump fallback' if force_mediump else 'device precision'})")
finally:
    terminate(display)
