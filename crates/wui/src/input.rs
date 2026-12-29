//! Touch, crown and time, turned into taps, scrolling with inertia and rows swiped open. Pure: no platform calls, so it
//! is tested by feeding events and ticking a clock.

use std::collections::HashMap;

use crate::geom::Rect;

/// What the last frame laid out that input needs: the scroll area (id, viewport, content height) and rows that swipe.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Regions {
    pub scroll: Option<(u64, Rect, f32)>,
    /// Rows that swipe left: id, rect, and how far they open (vp).
    pub swipe_rows: Vec<(u64, Rect, f32)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode {
    Undecided,
    Vertical(u64),
    Horizontal(u64),
    /// Moved too far to be a tap, nothing to drag.
    Lost,
}

#[derive(Clone, Copy, Debug)]
struct Pointer {
    start: (f32, f32),
    pos: (f32, f32),
    mode: Mode,
    last_t: f64,
    /// Vertical speed, vp/s, smoothed.
    vy: f32,
    swipe_start: f32,
    scroll_start: f32,
    open: f32,
}

#[derive(Clone, Copy, Debug, Default)]
struct Scroll {
    offset: f32,
    velocity: f32,
    /// Crown motion not yet applied, vp.
    target: Option<f32>,
    max: f32,
    held: bool,
    /// When it last moved, for a scroll bar that fades out.
    moved_at: f64,
}

#[derive(Clone, Copy, Debug, Default)]
struct Swipe {
    offset: f32,
    target: f32,
    held: bool,
}

#[derive(Debug, Default)]
pub struct Input {
    pointer: Option<Pointer>,
    taps: Vec<(f32, f32)>,
    scrolls: HashMap<u64, Scroll>,
    swipes: HashMap<u64, Swipe>,
    regions: Regions,
    last_tick: Option<f64>,
    /// Something changed since the last frame was drawn (a tap, a press, a drag).
    dirty: bool,
}

impl Input {
    /// Movement under this (vp) is still a tap.
    pub const SLOP: f32 = 10.0;
    /// How far a row with one action opens.
    pub const SWIPE_OPEN: f32 = 72.0;
    /// Vp the content moves per degree of crown, as the app's ArkUI screens did.
    pub const CROWN_VP_PER_DEGREE: f32 = 2.0;
    const FRICTION: f32 = 4.0;
    const SPRING: f32 = 14.0;
    const STOP_SPEED: f32 = 15.0;

    pub fn set_regions(&mut self, r: Regions) {
        if let Some((id, view, content)) = r.scroll {
            let s = self.scrolls.entry(id).or_default();
            s.max = (content - view.h).max(0.0);
        }
        self.regions = r;
    }

    pub fn down(&mut self, x: f32, y: f32, t: f64) {
        let scroll_start = self.active_scroll().map(|id| self.scroll_offset(id)).unwrap_or(0.0);
        if let Some(id) = self.active_scroll() {
            let s = self.scrolls.entry(id).or_default();
            s.velocity = 0.0;
            s.target = None;
            s.held = true;
        }
        self.pointer = Some(Pointer { start: (x, y), pos: (x, y), mode: Mode::Undecided, last_t: t, vy: 0.0, swipe_start: 0.0, scroll_start, open: Self::SWIPE_OPEN });
        self.dirty = true;
    }

    fn active_scroll(&self) -> Option<u64> {
        self.regions.scroll.map(|(id, _, _)| id)
    }

    fn row_at(&self, x: f32, y: f32) -> Option<(u64, f32)> {
        self.regions.swipe_rows.iter().find(|(_, r, _)| r.contains(x, y)).map(|(id, _, open)| (*id, *open))
    }

    pub fn moved(&mut self, x: f32, y: f32, t: f64) {
        let Some(mut p) = self.pointer else { return };
        let (dx, dy) = (x - p.start.0, y - p.start.1);
        if p.mode == Mode::Undecided && (dx.abs() > Self::SLOP || dy.abs() > Self::SLOP) {
            p.mode = if dx.abs() > dy.abs() {
                match self.row_at(p.start.0, p.start.1) {
                    Some((id, open)) => {
                        p.open = open;
                        p.swipe_start = self.swipe_offset(id);
                        let s = self.swipes.entry(id).or_default();
                        s.held = true;
                        Mode::Horizontal(id)
                    }
                    None => Mode::Lost,
                }
            } else {
                match self.active_scroll() {
                    Some(id) => Mode::Vertical(id),
                    None => Mode::Lost,
                }
            };
            // Any other open row closes when something else is dragged.
            let keep = if let Mode::Horizontal(id) = p.mode { Some(id) } else { None };
            for (id, s) in self.swipes.iter_mut() {
                if Some(*id) != keep {
                    s.target = 0.0;
                }
            }
        }
        let dt = (t - p.last_t).max(1e-3) as f32;
        let step_vy = -(y - p.pos.1) / dt;
        p.vy = if p.vy == 0.0 { step_vy } else { p.vy * 0.3 + step_vy * 0.7 };
        p.pos = (x, y);
        p.last_t = t;
        match p.mode {
            Mode::Vertical(id) => {
                let s = self.scrolls.entry(id).or_default();
                s.moved_at = t.max(1e-6);
                let raw = p.scroll_start - dy;
                // Past an edge the content follows the finger at half speed.
                s.offset = if raw < 0.0 {
                    raw * 0.5
                } else if raw > s.max {
                    s.max + (raw - s.max) * 0.5
                } else {
                    raw
                };
            }
            Mode::Horizontal(id) => {
                let s = self.swipes.entry(id).or_default();
                s.offset = (p.swipe_start + dx).clamp(-p.open * 1.3, 0.0);
                s.target = s.offset;
            }
            _ => {}
        }
        self.pointer = Some(p);
        self.dirty = true;
    }

    pub fn up(&mut self, x: f32, y: f32, t: f64) {
        self.moved(x, y, t);
        let Some(p) = self.pointer.take() else { return };
        match p.mode {
            Mode::Undecided => {
                let open = self.swipes.values().any(|s| s.target != 0.0);
                if open {
                    // A tap closes an open row; it still reaches the row's action if it hit it.
                    for s in self.swipes.values_mut() {
                        s.target = 0.0;
                        s.held = false;
                    }
                }
                self.taps.push((x, y));
            }
            Mode::Vertical(id) => {
                let s = self.scrolls.entry(id).or_default();
                s.velocity = if (t - p.last_t) < 0.1 { p.vy } else { 0.0 };
            }
            Mode::Horizontal(id) => {
                let s = self.swipes.entry(id).or_default();
                s.held = false;
                s.target = if s.offset < -p.open / 2.0 { -p.open } else { 0.0 };
            }
            Mode::Lost => {}
        }
        for s in self.scrolls.values_mut() {
            s.held = false;
        }
        self.last_tick = Some(t);
        self.dirty = true;
    }

    /// Turn the crown by `degrees` (clockwise positive) at time `t`.
    pub fn crown(&mut self, degrees: f32, t: f64) {
        let Some(id) = self.active_scroll() else { return };
        let s = self.scrolls.entry(id).or_default();
        let base = s.target.unwrap_or(s.offset);
        s.target = Some((base - degrees * Self::CROWN_VP_PER_DEGREE).clamp(0.0, s.max));
        s.velocity = 0.0;
        if self.last_tick.is_none() {
            self.last_tick = Some(t);
        }
        self.dirty = true;
    }

    /// Seconds since scroll area `id` last moved (infinite if never).
    pub fn scroll_idle(&self, id: u64, now: f64) -> f64 {
        self.scrolls.get(&id).map_or(f64::INFINITY, |s| if s.moved_at == 0.0 { f64::INFINITY } else { now - s.moved_at })
    }

    /// Advance motion to time `t`.
    pub fn tick(&mut self, t: f64) {
        let dt = match self.last_tick {
            Some(l) => ((t - l) as f32).clamp(0.0, 0.1),
            None => 0.0,
        };
        self.last_tick = Some(t);
        if dt == 0.0 {
            return;
        }
        let ease = 1.0 - (-Self::SPRING * dt).exp();
        for s in self.scrolls.values_mut() {
            if s.held {
                continue;
            }
            let before = s.offset;
            if let Some(target) = s.target {
                s.offset += (target - s.offset) * ease;
                if (target - s.offset).abs() < 0.25 {
                    s.offset = target;
                    s.target = None;
                }
                s.moved_at = t;
                continue;
            }
            if s.velocity != 0.0 {
                s.offset += s.velocity * dt;
                s.velocity *= (-Self::FRICTION * dt).exp();
                if s.offset < 0.0 || s.offset > s.max {
                    s.velocity *= 0.5f32.powf(dt * 30.0);
                }
                if s.velocity.abs() < Self::STOP_SPEED {
                    s.velocity = 0.0;
                }
            }
            if s.velocity == 0.0 {
                let edge = s.offset.clamp(0.0, s.max);
                if (edge - s.offset).abs() > 0.0 {
                    s.offset += (edge - s.offset) * ease;
                    if (edge - s.offset).abs() < 0.25 {
                        s.offset = edge;
                    }
                }
            }
            if s.offset != before {
                s.moved_at = t;
            }
        }
        for s in self.swipes.values_mut() {
            if s.held {
                continue;
            }
            s.offset += (s.target - s.offset) * ease;
            if (s.target - s.offset).abs() < 0.25 {
                s.offset = s.target;
            }
        }
    }

    /// Something moves, or changed since the last frame.
    pub fn needs_frame(&self) -> bool {
        self.dirty || !self.taps.is_empty() || self.animating()
    }

    /// Something moves by itself and needs frames until it stops.
    pub fn animating(&self) -> bool {
        let scroll = self.scrolls.values().any(|s| {
            !s.held && (s.velocity != 0.0 || s.target.is_some() || s.offset < 0.0 || s.offset > s.max)
        });
        let swipe = self.swipes.values().any(|s| !s.held && s.offset != s.target);
        scroll || swipe
    }

    /// The frame drew what changed.
    pub fn drawn(&mut self) {
        self.dirty = false;
    }

    pub fn take_taps(&mut self) -> Vec<(f32, f32)> {
        std::mem::take(&mut self.taps)
    }

    pub fn scroll_offset(&self, id: u64) -> f32 {
        self.scrolls.get(&id).map_or(0.0, |s| s.offset)
    }

    /// Jump a scroll area to `offset`, as when a screen opens at its top.
    pub fn reset_scroll(&mut self, id: u64, offset: f32) {
        let s = self.scrolls.entry(id).or_default();
        s.offset = offset;
        s.velocity = 0.0;
        s.target = None;
    }

    pub fn swipe_offset(&self, id: u64) -> f32 {
        self.swipes.get(&id).map_or(0.0, |s| s.offset)
    }

    pub fn close_swipes(&mut self) {
        self.swipes.clear();
    }

    /// The pointer is down here and has not become a drag: what a pressed look reads.
    pub fn pressing(&self) -> Option<(f32, f32)> {
        self.pointer.filter(|p| p.mode == Mode::Undecided).map(|p| p.start)
    }
}
