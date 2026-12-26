//! Fits a new window to its screen (DSP-2): never larger than the space the
//! taskbar, or the menu bar and Dock, leave free, and always wholly in it.
//!
//! Seura doesn't remember where its windows were, so opening one in the
//! middle of the main screen's free space also covers a second screen that's
//! gone, or a scaling that changed. Tauri's own `preventOverflow` isn't
//! enough: it holds to the smallest size on a screen that's smaller still,
//! and leaves out the title bar on macOS.
//!
//! Everything here is in logical pixels.

use tauri::{Manager, Monitor, Runtime, WebviewWindowBuilder};

/// A width and a height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}

/// The part of a screen that windows may cover.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Area {
    x: f64,
    y: f64,
    size: Size,
}

/// What the system draws around a window's contents.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Frame {
    /// The title bar's height.
    title: f64,
    /// The invisible edge left of the contents, which counts as part of the
    /// window but may hang off the screen (Windows).
    edge: f64,
}

/// Where a window goes, and its sizes inside the frame.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Fit {
    size: Size,
    smallest: Size,
    /// The top left corner of the window, its frame included.
    x: f64,
    y: f64,
}

fn fit(wanted: Size, smallest: Size, area: Area, frame: Frame) -> Fit {
    let room = Size {
        width: area.size.width,
        height: (area.size.height - frame.title).max(0.0),
    };
    let within = |size: Size| Size {
        width: size.width.min(room.width),
        height: size.height.min(room.height),
    };
    let size = within(wanted);
    Fit {
        size,
        smallest: within(smallest),
        // Whole pixels, so the system doesn't round the window's size up.
        x: area.x + ((room.width - size.width) / 2.0).floor() - frame.edge,
        y: area.y + ((room.height - size.height) / 2.0).floor(),
    }
}

/// Opens the window at the size wanted, or as much of it as fits, in the
/// middle of the main screen's free space.
pub fn fitted<'a, R: Runtime, M: Manager<R>>(
    window: WebviewWindowBuilder<'a, R, M>,
    screen: Option<&Monitor>,
    wanted: Size,
    smallest: Size,
) -> WebviewWindowBuilder<'a, R, M> {
    let Some(screen) = screen else {
        let frame = frame(1.0);
        return window
            .inner_size(wanted.width, tauri_height(wanted.height, frame))
            .min_inner_size(smallest.width, tauri_height(smallest.height, frame))
            .center();
    };
    let scale = screen.scale_factor();
    let free = screen.work_area();
    let area = Area {
        x: f64::from(free.position.x) / scale,
        y: f64::from(free.position.y) / scale,
        size: Size {
            width: f64::from(free.size.width) / scale,
            height: f64::from(free.size.height) / scale,
        },
    };
    let frame = frame(scale);
    let fit = fit(wanted, smallest, area, frame);
    window
        .inner_size(fit.size.width, tauri_height(fit.size.height, frame))
        .min_inner_size(fit.smallest.width, tauri_height(fit.smallest.height, frame))
        .position(fit.x, fit.y)
}

/// What to ask Tauri for, so that this much is left for the contents. On
/// macOS, its "inner" height has the title bar in it: Tauri lets a window's
/// contents run under the title bar, then keeps the page below it.
fn tauri_height(contents: f64, frame: Frame) -> f64 {
    if cfg!(target_os = "macos") {
        contents + frame.title
    } else {
        contents
    }
}

/// The frame of a window on a screen with this scaling. The title bar grows
/// with the system's text size, so it's asked for each time.
#[cfg(target_os = "windows")]
#[allow(unsafe_code, reason = "the frame's size comes from a Win32 call")]
fn frame(scale: f64) -> Frame {
    use windows::Win32::{
        Foundation::RECT,
        UI::{
            HiDpi::AdjustWindowRectExForDpi,
            WindowsAndMessaging::{WINDOW_EX_STYLE, WS_OVERLAPPEDWINDOW},
        },
    };
    let mut around = RECT::default();
    let dpi = (scale * 96.0).round() as u32;
    // SAFETY: `around` is a valid RECT for the call to write to, and the
    // call keeps no reference to it.
    let known = unsafe {
        AdjustWindowRectExForDpi(
            &mut around,
            WS_OVERLAPPEDWINDOW,
            false,
            WINDOW_EX_STYLE::default(),
            dpi,
        )
    };
    if known.is_err() {
        // What Windows 11 has at the usual text size.
        return Frame {
            title: 32.0,
            edge: 8.0,
        };
    }
    Frame {
        title: f64::from(-around.top) / scale,
        edge: f64::from(-around.left) / scale,
    }
}

/// The frame of a window. A title bar is 28 points tall, and 32 since
/// macOS 26; with the larger, the contents get a few points more on the
/// older ones.
#[cfg(not(target_os = "windows"))]
fn frame(_scale: f64) -> Frame {
    Frame {
        title: 32.0,
        edge: 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WANTED: Size = Size {
        width: 1440.0,
        height: 900.0,
    };
    const SMALLEST: Size = Size {
        width: 1280.0,
        height: 640.0,
    };
    const FRAME: Frame = Frame {
        title: 32.0,
        edge: 8.0,
    };

    fn area(x: f64, y: f64, width: f64, height: f64) -> Area {
        Area {
            x,
            y,
            size: Size { width, height },
        }
    }

    #[test]
    fn dsp_2_opens_at_the_size_wanted_where_it_fits() {
        let fit = fit(WANTED, SMALLEST, area(0.0, 0.0, 1920.0, 1032.0), FRAME);
        assert_eq!(fit.size, WANTED);
        assert_eq!(fit.smallest, SMALLEST);
        assert_eq!((fit.x, fit.y), (232.0, 50.0));
    }

    /// 1920 × 1080 at 150%, less a 48-pixel taskbar: exactly the smallest
    /// window.
    #[test]
    fn dsp_2_the_smallest_window_fits_the_smallest_screen() {
        let fit = fit(WANTED, SMALLEST, area(0.0, 0.0, 1280.0, 672.0), FRAME);
        assert_eq!(fit.size, SMALLEST);
        assert_eq!(fit.smallest, SMALLEST);
        assert_eq!((fit.x, fit.y), (-8.0, 0.0));
    }

    /// A 13-inch MacBook Air: 1440 × 900, less the menu bar and the Dock.
    #[test]
    fn dsp_2_stays_below_the_menu_bar_and_above_the_dock() {
        let mac = Frame {
            title: 32.0,
            edge: 0.0,
        };
        let fit = fit(WANTED, SMALLEST, area(0.0, 25.0, 1440.0, 800.0), mac);
        assert_eq!((fit.size.width, fit.size.height), (1440.0, 768.0));
        assert_eq!(fit.smallest, SMALLEST);
        assert_eq!((fit.x, fit.y), (0.0, 25.0));
    }

    /// The Mac it was measured on, with its Dock showing.
    #[test]
    fn dsp_2_opens_on_a_whole_pixel() {
        let mac = Frame {
            title: 32.0,
            edge: 0.0,
        };
        let fit = fit(WANTED, SMALLEST, area(0.0, 33.0, 1728.0, 1001.0), mac);
        assert_eq!(fit.size, WANTED);
        assert_eq!((fit.x, fit.y), (144.0, 67.0));
    }

    #[test]
    fn dsp_2_a_screen_below_the_minimum_gets_a_window_that_fits_it() {
        let fit = fit(WANTED, SMALLEST, area(60.0, 0.0, 964.0, 728.0), FRAME);
        assert_eq!((fit.size.width, fit.size.height), (964.0, 696.0));
        assert_eq!((fit.smallest.width, fit.smallest.height), (964.0, 640.0));
        assert_eq!((fit.x, fit.y), (52.0, 0.0));
    }
}
