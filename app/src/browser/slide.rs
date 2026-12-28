//! Compact mode's panels and title bar sliding over the page (Windows). The chrome draws the panel
//! in its final place at once, under the page; a picture of it (`curtain.rs`) does the moving, and
//! the page's hole opens or closes once while the picture covers the spot.
use super::*;
use crate::curtain::Curtain;

/// Between two steps of a slide.
const STEP: std::time::Duration = std::time::Duration::from_millis(8);
/// The chrome gets at least this long to draw the panel before the hole opens.
const DRAWN: std::time::Duration = std::time::Duration::from_millis(40);

#[derive(PartialEq, Clone, Copy)]
enum Phase {
    In,
    /// The hole is open; the picture stays `tuning::COVER_OVERLAP` while the chrome shows up in it.
    Landed,
    Open,
    /// The hole is closed; the picture stays as long while the page draws under it.
    Leaving,
    Out,
}

struct Slide {
    rect: [f32; 4],
    phase: Phase,
    since: Instant,
    /// Where this move started and where it is now: 0 = outside, 1 = in place.
    from: f32,
    at: f32,
    curtain: Option<Curtain>,
}

#[derive(Default)]
pub(super) struct Slides {
    by: HashMap<String, Slide>,
    timer: Timer,
}

/// Panels that slide (not menus and lists, which just appear).
pub(super) fn slides(name: &str) -> bool {
    name.starts_with("auto-") || name == "title"
}

fn ease_out(t: f32) -> f32 {
    1. - (1. - t.clamp(0., 1.)).powi(3)
}

/// One step of a move that began `gone` ago: (place, arrived).
fn step(from: f32, to: f32, gone: f32, anim: f32) -> (f32, bool) {
    let all = anim * (to - from).abs();
    if gone >= all {
        return (to, true);
    }
    (from + (to - from) * ease_out(gone / all), false)
}

impl Browser {
    fn anim(&self) -> f32 {
        self.ui().map_or(0., |ui| ui.global::<crate::Theme>().get_anim() as f32 / 1000.)
    }

    /// The panel in physical px of the main window, rounded the way its hole is.
    fn slide_px(&self, [x, y, w, h]: [f32; 4]) -> Option<([i32; 4], f32)> {
        let (px, py, _, _, s) = self.content_px()?;
        let ui = self.ui()?;
        let r = |v: f32| (v * s).round() as i32;
        Some(([px + r(x - ui.get_cx()), py + r(y - ui.get_cy()), r(w), r(h)], s))
    }

    fn slide_picture(&self, name: &str, rect: [f32; 4]) -> Option<Curtain> {
        let ui = self.ui()?;
        let (px, s) = self.slide_px(rect)?;
        let parent = crate::platform::main_hwnd(ui.window())?;
        let t = Instant::now();
        let shot = ui.window().take_snapshot().ok()?;
        // taking the picture counts as drawing: have the window itself drawn again
        let b = ui.global::<Bridge>();
        b.set_redraw(!b.get_redraw());
        let c = Curtain::new(parent, &shot, px, (self.hole_radius(name) * s).round() as i32);
        let ms = t.elapsed().as_millis();
        if c.is_none() || ms > 60 || crate::platform::test_desktop().is_some() {
            crate::log::line(&format!("slide: {name} picture {} in {ms} ms, window {}x{}", if c.is_some() { "ready" } else { "failed" }, shot.width(), shot.height()));
        }
        c
    }

    /// The chrome shows (`Some`) or hides a sliding panel.
    pub(super) fn slide(&mut self, name: String, rect: Option<[f32; 4]>) {
        let now = Instant::now();
        let known = self.slides.by.get(&name).map(|s| s.phase);
        match (rect, known) {
            (Some(r), None) => {
                let curtain = self.slide_picture(&name, r);
                let s = Slide { rect: r, phase: Phase::In, since: now, from: 0., at: 0., curtain };
                self.slides.by.insert(name, s);
            }
            (Some(r), Some(phase)) => {
                let s = self.slides.by.get_mut(&name).unwrap();
                s.rect = r;
                match phase {
                    // it turns around
                    Phase::Leaving | Phase::Out => (s.phase, s.since, s.from) = (Phase::In, now, s.at),
                    // resized while open
                    Phase::Landed | Phase::Open => {
                        self.holes.insert(name, r);
                        self.mark(|s| s.layout = true);
                    }
                    Phase::In => {}
                }
            }
            (None, Some(phase @ (Phase::Landed | Phase::Open))) => {
                let rect = self.slides.by[&name].rect;
                let old = self.slides.by.get_mut(&name).and_then(|s| s.curtain.take());
                let curtain = self.slide_picture(&name, rect).or(old.filter(|_| phase == Phase::Landed));
                let s = self.slides.by.get_mut(&name).unwrap();
                (s.phase, s.since, s.from, s.at, s.curtain) = (Phase::Leaving, now, 1., 1., curtain);
                self.slide_place(&name);
                self.holes.remove(&name);
                self.layout();
            }
            (None, Some(Phase::In)) => {
                let s = self.slides.by.get_mut(&name).unwrap();
                (s.phase, s.since, s.from) = (Phase::Out, now, s.at);
            }
            (None, _) => {}
        }
        if !self.slides.by.is_empty() && !self.slides.timer.running() {
            let win = self.win;
            self.slides.timer.start(TimerMode::Repeated, STEP, move || push_win(win, Ev::SlideStep));
        }
    }

    fn slide_place(&self, name: &str) {
        let Some(s) = self.slides.by.get(name) else { return };
        let (Some(c), Some(([x, y, w, h], scale))) = (&s.curtain, self.slide_px(s.rect)) else { return };
        // a side panel floats a little away from the edge: the way out is that much longer
        let off = |len: i32| ((len as f32 + 2. * self.slide_inset() * scale) * (1. - s.at)).round() as i32;
        let (dx, dy) = match name {
            "auto-left" => (-off(w), 0),
            "auto-right" => (off(w), 0),
            "auto-bottom" => (0, off(h)),
            _ => (0, -off(h)),
        };
        c.place(x + dx, y + dy);
    }

    fn slide_inset(&self) -> f32 {
        self.ui().map_or(0., |ui| ui.global::<crate::Metrics>().get_panel_inset())
    }

    pub(super) fn slide_drop(&mut self, name: &str) {
        if self.slides.by.remove(name).is_some() && self.slides.by.values().all(|s| s.phase == Phase::Open) {
            self.slides.timer.stop();
        }
    }

    pub(super) fn slide_step(&mut self) {
        let (now, anim) = (Instant::now(), self.anim());
        for name in self.slides.by.keys().cloned().collect::<Vec<_>>() {
            let s = self.slides.by.get_mut(&name).unwrap();
            let gone = now - s.since;
            match s.phase {
                Phase::In => {
                    let (at, done) = step(s.from, 1., gone.as_secs_f32(), anim);
                    s.at = at;
                    // turned around on the way out: the chrome was told to draw long ago
                    let open = done && gone >= DRAWN;
                    if open {
                        (s.phase, s.since) = (Phase::Landed, now);
                        let r = s.rect;
                        self.slide_place(&name);
                        self.holes.insert(name, r);
                        self.layout();
                    } else {
                        self.slide_place(&name);
                    }
                }
                Phase::Landed if gone >= tuning::COVER_OVERLAP => {
                    s.phase = Phase::Open;
                    s.curtain = None;
                }
                Phase::Leaving if gone >= tuning::COVER_OVERLAP => (s.phase, s.since) = (Phase::Out, now),
                Phase::Out => {
                    let (at, done) = step(s.from, 0., gone.as_secs_f32(), anim);
                    s.at = at;
                    if done {
                        self.slides.by.remove(&name);
                    } else {
                        self.slide_place(&name);
                    }
                }
                _ => {}
            }
        }
        if self.slides.by.values().all(|s| s.phase == Phase::Open) {
            self.slides.timer.stop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_there_and_back() {
        assert_eq!(step(0., 1., 0., 0.15), (0., false));
        assert_eq!(step(0., 1., 0.15, 0.15), (1., true));
        let (mid, done) = step(0., 1., 0.05, 0.15);
        assert!(!done && mid > 0.33 && mid < 1.);
        // turning around half way takes half as long
        assert_eq!(step(0.5, 0., 0.08, 0.15), (0., true));
        // animations off
        assert_eq!(step(0., 1., 0., 0.), (1., true));
    }

    #[test]
    fn only_panels_slide() {
        assert!(slides("auto-left") && slides("title"));
        assert!(!slides("pagemenu") && !slides("menu"));
    }
}
