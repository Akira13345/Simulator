//! Drop-down menus and values adjusted with the mouse.

use eframe::egui::{Pos2, Rect, pos2, vec2};

use super::canvas::{Canvas, Keys, SIZE};
use super::theme::Part;

const LINE_HEIGHT: f32 = 30.0;
/// An adjustment left alone for this long is closed, in seconds.
const ADJUST_TIMEOUT: f64 = 10.0;

/// Drop-down menu that can be open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Menu {
    Range,
    Pulse,
    Band,
    UserData,
    Level,
    CursorData,
}

/// Value the mouse can be adjusting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Value {
    Gain,
    Brilliance(Part),
}

/// Whatever has taken hold of the mouse.
#[derive(Debug, Clone, Copy, Default)]
pub enum Hold {
    #[default]
    None,
    Menu {
        menu: Menu,
        at: Pos2,
    },
    Adjust {
        value: Value,
        /// Control bar that follows the mouse.
        bar: Rect,
        /// Time of the last movement.
        moved: f64,
    },
}

impl Hold {
    pub fn is_free(self) -> bool {
        matches!(self, Self::None)
    }

    pub fn adjusts(self, wanted: Value) -> bool {
        matches!(self, Self::Adjust { value, .. } if value == wanted)
    }

    pub fn open(&mut self, menu: Menu, c: &Canvas) {
        let at = c.pointer().unwrap_or(pos2(0.0, 0.0));
        *self = Self::Menu { menu, at };
    }

    pub fn adjust_bar(&mut self, value: Value, bar: Rect, c: &Canvas) {
        let moved = c.ui.input(|i| i.time);
        *self = Self::Adjust { value, bar, moved };
    }

    /// Follows the mouse. Returns the value being adjusted and its new level
    /// from 0 to 1, if the mouse moved.
    pub fn follow(&mut self, c: &Canvas) -> Option<(Value, f32)> {
        let Self::Adjust { value, bar, moved } = self else {
            return None;
        };
        let value = *value;
        c.hide_mouse();
        let (time, moving, clicked) = c.ui.input(|i| {
            let moving = i.pointer.delta() != vec2(0.0, 0.0);
            (i.time, moving, i.pointer.any_click())
        });
        let level = c
            .pointer()
            .filter(|_| moving)
            .map(|p| ((p.x - bar.left()) / bar.width()).clamp(0.0, 1.0));
        if moving {
            *moved = time;
        }
        if clicked || time - *moved > ADJUST_TIMEOUT {
            *self = Self::None;
        }
        level.map(|level| (value, level))
    }
}

/// Line of a drop-down menu.
pub struct Item {
    pub text: String,
    pub selected: bool,
}

impl Item {
    pub fn new(text: impl Into<String>, selected: bool) -> Self {
        Self {
            text: text.into(),
            selected,
        }
    }
}

/// Draws an open menu. Returns the line chosen and whether to close it.
pub fn drop_down(c: &mut Canvas, at: Pos2, items: &[Item]) -> (Option<usize>, bool) {
    let longest = items.iter().map(|i| i.text.len()).max().unwrap_or(0);
    let width = 24.0 + 14.0 * longest as f32;
    let height = LINE_HEIGHT * items.len() as f32;
    let left = at.x.min(SIZE.x - width).max(0.0);
    let top = at.y.min(SIZE.y - height).max(0.0);

    let mut chosen = None;
    c.modal = false;
    for (index, item) in items.iter().enumerate() {
        let min = pos2(left, top + LINE_HEIGHT * index as f32);
        let r = Rect::from_min_size(min, vec2(width, LINE_HEIGHT));
        // The prefix keeps menu lines apart from fields with the same text.
        let name = format!("menu {}", item.text);
        let clicks = c.react(&name, r, Keys::Left);
        let colour = if clicks.hovered || item.selected {
            c.palette.active
        } else {
            c.palette.highlight
        };
        c.fill(r, c.palette.menu);
        let outline = if clicks.hovered {
            colour
        } else {
            c.palette.highlight
        };
        c.frame(r, outline);
        c.centred(r, &item.text, 20.0, colour);
        if clicks.left {
            chosen = Some(index);
        }
    }
    let clicked_away = c.ui.input(|i| i.pointer.any_click());
    (chosen, chosen.is_some() || clicked_away)
}
