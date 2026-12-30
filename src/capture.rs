use crate::source::{Shot, validate_size};
use anyhow::{Result, ensure};
use std::{ptr::null_mut, thread::sleep, time::Duration};
use windows_sys::Win32::{
    Graphics::{Dwm::DwmFlush, Gdi::*},
    UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::*},
};

#[derive(Clone, Copy, PartialEq)]
pub struct Monitor {
    window: isize,
    left: i32,
    top: i32,
    pub width: usize,
    pub height: usize,
    pub dpi: u32,
}

impl Monitor {
    pub fn of(window: isize) -> Result<Self> {
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let dpi = unsafe {
            ensure!(IsWindow(window as _) != 0, "Spec's window is unavailable.");
            let monitor = MonitorFromWindow(window as _, MONITOR_DEFAULTTONEAREST);
            ensure!(
                !monitor.is_null() && GetMonitorInfoW(monitor, &mut info) != 0,
                "Windows cannot identify this monitor. Try opening a screenshot instead."
            );
            GetDpiForWindow(window as _)
        };
        let rect = info.rcMonitor;
        let width = rect.right.abs_diff(rect.left) as usize;
        let height = rect.bottom.abs_diff(rect.top) as usize;
        validate_size(width, height)?;
        Ok(Self {
            window,
            left: rect.left,
            top: rect.top,
            width,
            height,
            dpi: if dpi == 0 { 96 } else { dpi },
        })
    }

    pub fn capture(self) -> Result<Shot> {
        ensure!(
            Self::of(self.window)? == self,
            "Display changed. Confirm the monitor again."
        );
        unsafe {
            ensure!(
                ShowWindowAsync(self.window as _, SW_HIDE) != 0,
                "Cannot hide Spec for capture."
            );
        }
        let _restore = Restore(self.window);
        for _ in 0..30 {
            sleep(Duration::from_millis(20));
            if unsafe { IsWindowVisible(self.window as _) } == 0 {
                break;
            }
        }
        ensure!(
            unsafe { IsWindowVisible(self.window as _) } == 0,
            "Spec is still visible. Try again."
        );
        unsafe {
            DwmFlush();
        }
        self.read_pixels()
    }

    fn read_pixels(self) -> Result<Shot> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: self.width as i32,
                // A negative height requests top-down rows. 32 bits needs no row padding.
                biHeight: -(self.height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut surface = Surface::default();
        let mut bits = null_mut();
        unsafe {
            surface.screen = GetDC(null_mut());
            ensure!(
                !surface.screen.is_null(),
                "Windows denied access to the display."
            );
            surface.memory = CreateCompatibleDC(surface.screen);
            ensure!(
                !surface.memory.is_null(),
                "Could not allocate a capture surface."
            );
            surface.bitmap = CreateDIBSection(
                surface.screen,
                &info,
                DIB_RGB_COLORS,
                &mut bits,
                null_mut(),
                0,
            );
            ensure!(
                !surface.bitmap.is_null() && !bits.is_null(),
                "Cannot allocate the monitor bitmap."
            );
            surface.previous = SelectObject(surface.memory, surface.bitmap);
            ensure!(
                !surface.previous.is_null(),
                "Cannot select the monitor bitmap."
            );
            let copied = BitBlt(
                surface.memory,
                0,
                0,
                self.width as i32,
                self.height as i32,
                surface.screen,
                self.left,
                self.top,
                SRCCOPY | CAPTUREBLT,
            );
            ensure!(
                copied != 0 && GdiFlush() != 0,
                "Windows could not capture this monitor. Try importing a screenshot."
            );
            // The validated, flushed DIB stays selected and alive until Shot has copied it.
            let pixels = std::slice::from_raw_parts(bits.cast(), self.width * self.height * 4);
            Shot::screen(self.width, self.height, self.dpi, pixels)
        }
    }
}

struct Restore(isize);

impl Drop for Restore {
    fn drop(&mut self) {
        unsafe {
            ShowWindowAsync(self.0 as _, SW_SHOW);
        }
    }
}

#[derive(Default)]
struct Surface {
    screen: HDC,
    memory: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            if !self.previous.is_null() {
                SelectObject(self.memory, self.previous);
            }
            if !self.bitmap.is_null() {
                DeleteObject(self.bitmap);
            }
            if !self.memory.is_null() {
                DeleteDC(self.memory);
            }
            if !self.screen.is_null() {
                ReleaseDC(null_mut(), self.screen);
            }
        }
    }
}
