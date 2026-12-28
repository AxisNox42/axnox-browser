//! What the mouse means for compact mode's panels (docs/Plans/2026-12-13_compact-autohide_spec.md).
//! The app reads the mouse and the front window every few ms ([`Seen`]); [`Pointer::step`] turns
//! that into what the chrome is told ([`Told`]). No system calls here, so the rules are tested.

/// One reading.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Seen {
    /// The pointer is on our window, not on another app's window covering it.
    pub over: bool,
    /// Where it is in the window (logical px).
    pub at: (i32, i32),
    /// Where it is on the screen (physical px).
    pub screen: (i32, i32),
    /// Our window is the one in front.
    pub front: bool,
    /// A mouse button is held.
    pub down: bool,
    /// A button went down since the last reading, however briefly (a touchpad tap).
    pub tapped: bool,
}

/// What the chrome is told.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Told {
    pub inside: bool,
    pub at: (i32, i32),
    pub down: bool,
    /// The window just stopped being the one in front.
    pub left: bool,
    /// A button just went down on our window.
    pub pressed: bool,
    /// Goes up each time the mouse really moves (anywhere), so "not touched since" can be told.
    pub moves: i32,
}

/// A mouse that nobody touches can still wobble by a pixel or two.
const REST: i32 = 4;

#[derive(Default)]
pub struct Pointer {
    last: Option<Seen>,
    /// The window came to the pointer (Alt+Tab, another window closed): it calls nothing out
    /// until it moves away from here.
    parked: Option<(i32, i32)>,
    /// Where the last move counted in `moves` ended.
    rest: Option<(i32, i32)>,
    moves: i32,
}

impl Pointer {
    pub fn step(&mut self, now: Seen) -> Told {
        let last = self.last.replace(now);
        let near = |a: (i32, i32), b: (i32, i32)| (a.0 - b.0).abs() <= REST && (a.1 - b.1).abs() <= REST;
        let pressed = now.over && (now.tapped || (now.down && last.is_some_and(|l| !l.down)));
        if last.is_some_and(|l| !l.over && now.over && near(l.screen, now.screen)) {
            self.parked = Some(now.screen);
        }
        if !now.over || pressed || self.parked.is_some_and(|p| !near(p, now.screen)) {
            self.parked = None;
        }
        if !near(*self.rest.get_or_insert(now.screen), now.screen) {
            self.rest = Some(now.screen);
            self.moves = self.moves.wrapping_add(1);
        }
        let inside = now.over && self.parked.is_none();
        Told {
            inside,
            at: if inside { now.at } else { (0, 0) },
            down: now.down,
            left: last.is_some_and(|l| l.front) && !now.front,
            pressed,
            moves: self.moves,
        }
    }
}
