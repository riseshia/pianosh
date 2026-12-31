//! Open the window where it was closed, and as large.
//!
//! The official plugin for this takes any visible corner of the window for enough, even one that nobody could drag it by,
//! and does not fit the size to another screen.

/// How much of the title bar has to be on a screen to drag the window by it, beside the buttons. In logical pixels, as all
/// sizes that are not said to be physical.
const GRIP: (f64, f64) = (240.0, 32.0);
/// How long the window has to keep still. While it is maximized, the system tells of the new position before it says that
/// the window is maximized.
const REST: std::time::Duration = std::time::Duration::from_millis(300);

/// Where the window is when it is neither maximized nor minimized.
#[derive(Clone, Copy, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
struct Place {
    /// Of the outer corner, in physical pixels, for only these are the same on all screens.
    x: i32,
    y: i32,
    /// Without the frame.
    width: f64,
    height: f64,
    maximized: bool,
}

/// In physical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Area {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

/// Without the taskbar.
#[derive(Clone, Copy, Debug)]
struct Screen {
    area: Area,
    scale: f64,
}

impl Area {
    /// The width and the height of what is in both.
    fn shared(&self, other: &Self) -> (f64, f64) {
        let length =
            |a: f64, a_length: f64, b: f64, b_length: f64| ((a + a_length).min(b + b_length) - a.max(b)).max(0.0);
        (
            length(self.x, self.width, other.x, other.width),
            length(self.y, self.height, other.y, other.height),
        )
    }
}

impl Place {
    fn read(file: &std::path::Path) -> Option<Self> {
        let text = std::fs::read_to_string(file).ok()?;
        let place: Self = serde_json::from_str(&text).ok()?;
        (place.width >= 1.0 && place.height >= 1.0).then_some(place)
    }

    /// The physical position and size on the screens that there are now, of which the first is the main one. `frame` is how
    /// much larger the window is than what is in it.
    fn on(
        &self,
        screens: &[Screen],
        frame: (f64, f64),
    ) -> Option<(tauri::PhysicalPosition<i32>, tauri::PhysicalSize<u32>)> {
        let outer = |screen: &Screen| Area {
            x: self.x.into(),
            y: self.y.into(),
            width: (self.width + frame.0) * screen.scale,
            height: (self.height + frame.1) * screen.scale,
        };
        let common = |screen: &Screen| {
            let (width, height) = outer(screen).shared(&screen.area);
            width * height
        };
        let mut screen = screens.first()?;
        for other in screens {
            if common(other) > common(screen) {
                screen = other;
            }
        }
        let (Screen { area, scale }, wanted) = (*screen, outer(screen));
        // The frame at the sides and below is invisible on Windows, and a window at the edge of the screen has it outside.
        let edge = frame.0 / 2.0 * scale;
        let width = wanted.width.min(area.width + 2.0 * edge);
        let height = wanted.height.min(area.height + edge);
        let title = Area {
            height: GRIP.1 * scale,
            ..wanted
        };
        let grip = title.shared(&area);
        let is_in_reach = grip.0 >= GRIP.0 * scale && grip.1 >= title.height;
        let (x, y) = if is_in_reach && (width, height) == (wanted.width, wanted.height) {
            (wanted.x, wanted.y)
        } else {
            (
                wanted.x.min(area.x + area.width + edge - width).max(area.x - edge),
                wanted.y.min(area.y + area.height + edge - height).max(area.y),
            )
        };
        let position = tauri::PhysicalPosition::new(x.round() as i32, y.round() as i32);
        let inner = |length: f64, frame: f64| (length - frame * scale).max(1.0).round() as u32;
        Some((
            position,
            tauri::PhysicalSize::new(inner(width, frame.0), inner(height, frame.1)),
        ))
    }

    /// After the window came to rest in this state.
    fn after(self, seen: Seen) -> Self {
        match seen {
            Seen::Elsewhere => self,
            Seen::Maximized => Self {
                maximized: true,
                ..self
            },
            Seen::At(place) => place,
        }
    }
}

enum Seen {
    /// Minimized or full screen, neither of which is how the app should open.
    Elsewhere,
    Maximized,
    At(Place),
}

fn see(window: &tauri::WebviewWindow) -> tauri::Result<Seen> {
    if window.is_minimized()? || window.is_fullscreen()? {
        return Ok(Seen::Elsewhere);
    }
    if window.is_maximized()? {
        return Ok(Seen::Maximized);
    }
    let position = window.outer_position()?;
    let size = window.inner_size()?.to_logical(window.scale_factor()?);
    Ok(Seen::At(Place {
        x: position.x,
        y: position.y,
        width: size.width,
        height: size.height,
        maximized: false,
    }))
}

/// Returns where the window is now.
fn put(window: &tauri::WebviewWindow, saved: Option<Place>) -> tauri::Result<Option<Place>> {
    let Seen::At(first) = see(window)? else {
        return Ok(None);
    };
    let place = saved.unwrap_or(first);
    let main = window.primary_monitor()?;
    let screens: Vec<_> = main
        .into_iter()
        .chain(window.available_monitors()?)
        .map(|monitor| {
            let area = monitor.work_area();
            Screen {
                area: Area {
                    x: area.position.x.into(),
                    y: area.position.y.into(),
                    width: area.size.width.into(),
                    height: area.size.height.into(),
                },
                scale: monitor.scale_factor(),
            }
        })
        .collect();
    let (scale, inner, outer) = (window.scale_factor()?, window.inner_size()?, window.outer_size()?);
    let frame = |outer: u32, inner: u32| f64::from(outer.saturating_sub(inner)) / scale;
    let frame = (frame(outer.width, inner.width), frame(outer.height, inner.height));
    if let Some((position, size)) = place.on(&screens, frame) {
        window.set_position(position)?;
        // A screen with another scale changes the size of a window that comes to it, and may push it.
        window.set_size(size)?;
        window.set_position(position)?;
    }
    let Seen::At(there) = see(window)? else {
        return Ok(None);
    };
    if place.maximized {
        window.maximize()?;
    }
    Ok(Some(there.after(if place.maximized {
        Seen::Maximized
    } else {
        Seen::Elsewhere
    })))
}

/// Shows the window, which was made hidden so that it is not seen at another place first, and remembers from then on where
/// it is. If anything of that fails, the window is where the system puts it.
pub fn open(window: &tauri::WebviewWindow, file: std::path::PathBuf) -> tauri::Result<()> {
    let placed = put(window, Place::read(&file));
    window.show()?;
    let Ok(Some(mut place)) = placed else {
        return Ok(());
    };
    let seen = window.clone();
    let mut kept = None;
    let record = move || {
        place = see(&seen).map_or(place, |now| place.after(now));
        if kept != Some(place) && crate::library::write(&file, &place).is_ok() {
            kept = Some(place);
        }
    };
    let record = std::sync::Arc::new(std::sync::Mutex::new(record));
    let (sender, moves) = std::sync::mpsc::channel();
    let last = record.clone();
    window.on_window_event(move |event| match event {
        tauri::WindowEvent::Moved(_) | tauri::WindowEvent::Resized(_) => {
            let _ = sender.send(());
        }
        tauri::WindowEvent::CloseRequested { .. } => crate::library::lock(&last)(),
        _ => {}
    });
    let window = window.clone();
    std::thread::spawn(move || {
        while moves.recv().is_ok() {
            while moves.recv_timeout(REST).is_ok() {}
            let record = record.clone();
            let _ = window.run_on_main_thread(move || crate::library::lock(&record)());
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Area, Place, Screen, Seen};

    /// As on Windows: 8 at each side and below, invisible, and a title bar.
    const FRAME: (f64, f64) = (16.0, 39.0);

    fn screen(x: f64, y: f64, width: f64, height: f64, scale: f64) -> Screen {
        Screen {
            area: Area { x, y, width, height },
            scale,
        }
    }

    fn place(x: i32, y: i32, width: f64, height: f64) -> Place {
        Place {
            x,
            y,
            width,
            height,
            maximized: false,
        }
    }

    /// Position and size without the frame.
    fn on(place: Place, screens: &[Screen]) -> (i32, i32, u32, u32) {
        let (position, size) = place.on(screens, FRAME).unwrap();
        (position.x, position.y, size.width, size.height)
    }

    #[test]
    fn a_window_in_reach_stays_where_it_was() {
        let screens = [
            screen(0.0, 0.0, 1920.0, 1040.0, 1.0),
            screen(-2560.0, 0.0, 2560.0, 1400.0, 1.0),
        ];
        // In the middle, at the left half, over both screens, partly below and to the right.
        for (x, y, width, height) in [
            (200, 60, 1360, 880),
            (-8, 0, 944, 1009),
            (-600, 100, 1360, 880),
            (1500, 900, 1360, 880),
            (-2568, 0, 1264, 1369),
        ] {
            let at = place(x, y, width.into(), height.into());
            assert_eq!(on(at, &screens), (x, y, width, height));
        }
    }

    #[test]
    fn a_window_of_a_screen_that_is_gone_comes_to_the_main_one() {
        let screens = [screen(0.0, 0.0, 1920.0, 1040.0, 1.0)];
        assert_eq!(on(place(2500, 100, 1360.0, 880.0), &screens), (552, 100, 1360, 880));
        assert_eq!(on(place(-2000, -900, 1360.0, 880.0), &screens), (-8, 0, 1360, 880));
        assert_eq!(
            on(place(i32::MAX, i32::MIN, 1360.0, 880.0), &screens),
            (552, 0, 1360, 880)
        );
    }

    #[test]
    fn a_title_bar_out_of_reach_is_brought_back() {
        let screens = [screen(0.0, 0.0, 1920.0, 1040.0, 1.0)];
        // Above the screen, below the taskbar, and only the buttons or a bit of the left end to be seen.
        assert_eq!(on(place(100, -30, 1360.0, 880.0), &screens), (100, 0, 1360, 880));
        assert_eq!(on(place(100, 1030, 1360.0, 880.0), &screens), (100, 129, 1360, 880));
        assert_eq!(on(place(-1250, 50, 1360.0, 880.0), &screens), (-8, 50, 1360, 880));
        assert_eq!(on(place(1850, 50, 1360.0, 880.0), &screens), (552, 50, 1360, 880));
    }

    #[test]
    fn a_window_is_not_larger_than_the_screen() {
        // A first start on a small laptop, whose system has put the window somewhere.
        let laptop = [screen(0.0, 0.0, 1366.0, 728.0, 1.0)];
        assert_eq!(on(place(26, 26, 1360.0, 880.0), &laptop), (-2, 0, 1360, 697));
        // The same at a scale of 150 %, where 1280 x 680 are left.
        let dense = [screen(0.0, 0.0, 1920.0, 1020.0, 1.5)];
        assert_eq!(on(place(26, 26, 1360.0, 880.0), &dense), (-12, 0, 1920, 974));
    }

    #[test]
    fn a_window_looks_as_large_at_another_scale() {
        let screens = [
            screen(0.0, 0.0, 1920.0, 1040.0, 1.0),
            screen(1920.0, 0.0, 3840.0, 2080.0, 2.0),
        ];
        assert_eq!(on(place(2200, 100, 1360.0, 880.0), &screens), (2200, 100, 2720, 1760));
    }

    #[test]
    fn without_a_screen_nothing_is_moved() {
        assert_eq!(place(0, 0, 1360.0, 880.0).on(&[], FRAME), None);
    }

    #[test]
    fn a_window_keeps_its_place_while_it_is_maximized_or_minimized() {
        let small = place(100, 100, 900.0, 600.0);
        let maximized = small.after(Seen::Maximized);
        assert_eq!(
            maximized,
            Place {
                maximized: true,
                ..small
            }
        );
        assert_eq!(small.after(Seen::Elsewhere), small);
        // Minimized while it was maximized.
        assert_eq!(maximized.after(Seen::Elsewhere), maximized);
        assert_eq!(maximized.after(Seen::At(small)), small);
    }

    #[test]
    fn only_a_whole_file_is_used() {
        let file = std::env::temp_dir().join(format!("pianosh-{}-window.json", std::process::id()));
        let _ = std::fs::remove_file(&file);
        assert_eq!(Place::read(&file), None);
        let saved = Place {
            maximized: true,
            ..place(-8, 0, 944.5, 1009.0)
        };
        crate::library::write(&file, &saved).unwrap();
        assert_eq!(Place::read(&file), Some(saved));
        for text in [
            "",
            "{",
            "null",
            r#"{"x":1,"y":1,"width":900,"height":600}"#,
            r#"{"x":1,"y":1,"width":0,"height":600,"maximized":false}"#,
            r#"{"x":1,"y":1,"width":900,"height":-600,"maximized":false}"#,
            r#"{"x":1e99,"y":1,"width":900,"height":600,"maximized":false}"#,
        ] {
            std::fs::write(&file, text).unwrap();
            assert_eq!(Place::read(&file), None, "{text}");
        }
    }
}
