//! The game hangs now and then: the clock stops and nothing on the screen moves any more.
use imgproc::{resize, Img, Interp};

pub const SECONDS: f64 = 45.0;

#[derive(Default)]
pub struct Freeze {
    last: Option<(Img, f64)>,
}

impl Freeze {
    /// Give it every screenshot; true once nothing changed for 45 seconds.
    pub fn frozen(&mut self, grey: &Img, now: f64) -> bool {
        let small = resize(grey, 160, 90, Interp::Linear);
        if let Some((old, since)) = &self.last {
            let moved = small.d.iter().zip(&old.d).filter(|(a, b)| a.abs_diff(**b) > 12).count();
            if (old.w, old.h) == (small.w, small.h) && moved as f64 / small.d.len() as f64 <= 0.002 {
                return now - since >= SECONDS;
            }
        }
        self.last = Some((small, now));
        false
    }
}
