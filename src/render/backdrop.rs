//! One cached, low-resolution copy of the scene under Control Center.
//! The renderer owns the framebuffer and recreates it only with its EGL context.

use std::ptr;

const WIDTH: i32 = 480;
const HEIGHT: i32 = 270;

#[derive(Default)]
pub(super) enum Backdrop {
    #[default]
    Untried,
    Unavailable,
    Ready(Capture),
}

pub(super) struct Capture {
    framebuffer: u32,
    texture: u32,
    generation: Option<u64>,
}

impl Capture {
    fn create() -> Option<Self> {
        if !(gl::GenFramebuffers::is_loaded()
            && gl::BindFramebuffer::is_loaded()
            && gl::FramebufferTexture2D::is_loaded()
            && gl::CheckFramebufferStatus::is_loaded()
            && gl::DeleteFramebuffers::is_loaded())
        {
            return None;
        }

        let mut capture = Self {
            framebuffer: 0,
            texture: 0,
            generation: None,
        };
        unsafe {
            gl::GenTextures(1, &mut capture.texture);
            gl::BindTexture(gl::TEXTURE_2D, capture.texture);
            for param in [gl::TEXTURE_MIN_FILTER, gl::TEXTURE_MAG_FILTER] {
                gl::TexParameteri(gl::TEXTURE_2D, param, gl::LINEAR as i32);
            }
            for param in [gl::TEXTURE_WRAP_S, gl::TEXTURE_WRAP_T] {
                gl::TexParameteri(gl::TEXTURE_2D, param, gl::CLAMP_TO_EDGE as i32);
            }
            gl::TexImage2D(
                gl::TEXTURE_2D,
                0,
                gl::RGB as i32,
                WIDTH,
                HEIGHT,
                0,
                gl::RGB,
                gl::UNSIGNED_SHORT_5_6_5,
                ptr::null(),
            );
            gl::GenFramebuffers(1, &mut capture.framebuffer);
            gl::BindFramebuffer(gl::FRAMEBUFFER, capture.framebuffer);
            gl::FramebufferTexture2D(
                gl::FRAMEBUFFER,
                gl::COLOR_ATTACHMENT0,
                gl::TEXTURE_2D,
                capture.texture,
                0,
            );
            let complete = gl::CheckFramebufferStatus(gl::FRAMEBUFFER) == gl::FRAMEBUFFER_COMPLETE;
            gl::BindFramebuffer(gl::FRAMEBUFFER, 0);
            if gl::GetError() == gl::NO_ERROR
                && complete
                && capture.texture != 0
                && capture.framebuffer != 0
            {
                Some(capture)
            } else {
                capture.release();
                None
            }
        }
    }

    fn release(&self) {
        // Only call this with the same context current. EGL owns cleanup when
        // the context is lost; deleting an old name in the new one is unsafe.
        unsafe { gl::DeleteFramebuffers(1, &self.framebuffer) };
        super::delete_texture(self.texture);
    }
}

impl Backdrop {
    pub(super) fn render(&mut self, generation: u64, draw: impl FnOnce()) -> Option<u32> {
        if matches!(self, Self::Untried) {
            *self = Capture::create().map_or(Self::Unavailable, Self::Ready);
        }
        let Self::Ready(capture) = self else {
            return None;
        };
        if capture.generation != Some(generation) {
            unsafe {
                gl::BindFramebuffer(gl::FRAMEBUFFER, capture.framebuffer);
                gl::Viewport(0, 0, WIDTH, HEIGHT);
            }
            draw();
            unsafe { gl::BindFramebuffer(gl::FRAMEBUFFER, 0) };
            if unsafe { gl::GetError() } != gl::NO_ERROR {
                capture.release();
                *self = Self::Unavailable;
                return None;
            }
            capture.generation = Some(generation);
        }
        Some(capture.texture)
    }
}
