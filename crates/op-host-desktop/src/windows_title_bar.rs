use std::time::{Duration, Instant};
use windows_sys::Win32::UI::{
    Input::KeyboardAndMouse::GetDoubleClickTime,
    WindowsAndMessaging::{GetSystemMetrics, SM_CXDOUBLECLK, SM_CYDOUBLECLK},
};

pub(crate) struct Press {
    time: Instant,
    left: f32,
    top: f32,
}

impl Press {
    pub(crate) fn new(left: f32, top: f32) -> Self {
        Self {
            time: Instant::now(),
            left,
            top,
        }
    }

    pub(crate) fn is_double_click(&self, previous: Option<Self>) -> bool {
        let Some(first) = previous else { return false };
        let (interval, width, height) = unsafe {
            (
                GetDoubleClickTime(),
                GetSystemMetrics(SM_CXDOUBLECLK),
                GetSystemMetrics(SM_CYDOUBLECLK),
            )
        };
        self.within(
            &first,
            Duration::from_millis(interval.into()),
            width,
            height,
        )
    }

    fn within(&self, first: &Self, interval: Duration, width: i32, height: i32) -> bool {
        self.time.duration_since(first.time) <= interval
            && (self.left - first.left).abs() * 2.0 <= width as f32
            && (self.top - first.top).abs() * 2.0 <= height as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_single_press_or_a_reset_starts_a_new_pair() {
        let press = Press::new(240.0, 24.0);
        assert!(!press.is_double_click(None));
        assert!(Press::new(240.0, 24.0).is_double_click(Some(press)));
    }

    #[test]
    fn respects_time_and_both_dimensions_of_the_double_click_rectangle() {
        let first = Press::new(240.0, 24.0);
        let limit = Duration::from_millis(400);
        let mut next = Press {
            time: first.time + limit,
            left: 242.0,
            top: 21.0,
        };
        assert!(next.within(&first, limit, 4, 6));
        assert!(!next.within(&first, limit, 2, 6));
        assert!(!next.within(&first, limit, 4, 4));
        next.time += Duration::from_millis(1);
        assert!(!next.within(&first, limit, 4, 6));
    }
}
