//! Drop-down menus and values adjusted with the mouse.

use eframe::egui::{self, Pos2, Rect, pos2, vec2};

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
    Presentation,
    Motion,
    Speed,
    Trails,
    Centre,
    Marker,
    Alarms,
    PastPositions,
}

/// Value the mouse can be adjusting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Value {
    Gain,
    Rain,
    Sea,
    Tuning,
    Brilliance(Part),
    ManualSpeed,
    Set,
    Drift,
    /// Bearing line, then range marker, by number.
    Ebl(usize),
    Vrm(usize),
    IndexRange,
    IndexBearing,
    VectorTime,
    Limit(Limit),
    TrialCourse,
    TrialSpeed,
    TrialDelay,
}

/// Limit under which a target raises an alarm.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Limit {
    Cpa,
    Tcpa,
    BowRange,
    BowTime,
}

impl Limit {
    pub const ALL: [Self; 4] = [Self::Cpa, Self::Tcpa, Self::BowRange, Self::BowTime];

    pub fn name(self) -> &'static str {
        match self {
            Self::Cpa => "CPA LIMIT",
            Self::Tcpa => "TCPA LIMIT",
            Self::BowRange => "BCR LIMIT",
            Self::BowTime => "BCT LIMIT",
        }
    }

    /// Whether it is a time in minutes rather than a distance in miles.
    pub fn is_time(self) -> bool {
        matches!(self, Self::Tcpa | Self::BowTime)
    }
}

/// How the mouse changes the value being adjusted.
#[derive(Debug, Clone, Copy)]
pub enum Change {
    /// New level of a control bar, from 0 to 1.
    Level(f32),
    /// Movement to the right, in units of the grid.
    Shift(f32),
}

/// Whatever has taken hold of the mouse.
#[derive(Debug, Clone, Default)]
pub enum Hold {
    #[default]
    None,
    Menu {
        menu: Menu,
        at: Pos2,
    },
    Adjust {
        value: Value,
        /// Control bar that follows the mouse, unless it is a number.
        bar: Option<Rect>,
        /// Time of the last movement.
        moved: f64,
    },
    Keypad {
        value: Value,
        at: Pos2,
        text: String,
    },
}

impl Hold {
    pub fn is_free(&self) -> bool {
        matches!(self, Self::None)
    }

    pub fn adjusts(&self, wanted: Value) -> bool {
        matches!(self, Self::Adjust { value, .. } if *value == wanted)
    }

    pub fn open(&mut self, menu: Menu, c: &Canvas) {
        let at = c.pointer().unwrap_or(pos2(0.0, 0.0));
        *self = Self::Menu { menu, at };
    }

    pub fn adjust(&mut self, value: Value, bar: Option<Rect>, c: &Canvas) {
        let moved = c.ui.input(|i| i.time);
        *self = Self::Adjust { value, bar, moved };
    }

    pub fn keypad(&mut self, value: Value, c: &Canvas) {
        let at = c.pointer().unwrap_or(pos2(0.0, 0.0));
        let text = String::new();
        *self = Self::Keypad { value, at, text };
    }

    /// Follows the mouse. Returns the value being adjusted and how it
    /// changes, if the mouse moved.
    pub fn follow(&mut self, c: &Canvas) -> Option<(Value, Change)> {
        let Self::Adjust { value, bar, moved } = self else {
            return None;
        };
        let value = *value;
        c.hide_mouse();
        let (time, delta, wheel, clicked) = c.ui.input(|i| {
            let wheel = i.smooth_scroll_delta().y;
            (i.time, i.pointer.delta(), wheel, i.pointer.any_click())
        });
        let moving = delta != vec2(0.0, 0.0) || wheel != 0.0;
        let change = match bar {
            _ if !moving => None,
            Some(bar) => c
                .pointer()
                .map(|p| Change::Level(((p.x - bar.left()) / bar.width()).clamp(0.0, 1.0))),
            None => Some(Change::Shift(delta.x / c.scale() + wheel)),
        };
        if moving {
            *moved = time;
        }
        if clicked || time - *moved > ADJUST_TIMEOUT {
            *self = Self::None;
        }
        change.map(|change| (value, change))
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

/// What the user did with a numeric keypad.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Entry {
    Pending,
    Cancelled,
    /// Number typed, or `None` if the field was left empty.
    Entered(Option<f64>),
}

const KEYPAD: [[&str; 3]; 4] = [
    ["1", "2", "3"],
    ["4", "5", "6"],
    ["7", "8", "9"],
    ["<", "0", "."],
];

/// Draws a numeric keypad, which also takes keys typed on the keyboard.
pub fn keypad(c: &mut Canvas, at: Pos2, title: &str, text: &mut String) -> Entry {
    let size = vec2(200.0, 208.0);
    let min = pos2(
        at.x.min(SIZE.x - size.x).max(0.0),
        at.y.min(SIZE.y - size.y).max(0.0),
    );
    let whole = Rect::from_min_size(min, size);
    c.fill(whole, c.palette.menu);
    c.frame(whole, c.palette.highlight);
    c.modal = false;

    let mut typed = c.ui.input(|i| {
        let events = i.events.iter();
        events
            .filter_map(|e| match e {
                egui::Event::Text(t) => Some(t.replace(',', ".")),
                _ => None,
            })
            .collect::<String>()
    });
    let pressed = |key| c.ui.input(|i| i.key_pressed(key));
    if pressed(egui::Key::Backspace) {
        typed.push('<');
    }
    let mut entered = pressed(egui::Key::Enter);
    let mut cancelled = pressed(egui::Key::Escape);

    let white = c.palette.highlight;
    let mut key = |name: &str, r: Rect| {
        let clicks = c.react(&format!("keypad {name}"), r, Keys::Left);
        let colour = if clicks.hovered {
            c.palette.active
        } else {
            white
        };
        c.frame(r, colour);
        c.centred(r, name, 20.0, colour);
        clicks.left
    };
    for (row, names) in KEYPAD.iter().enumerate() {
        for (column, name) in names.iter().enumerate() {
            let corner = min + vec2(8.0 + 29.0 * column as f32, 8.0 + 31.0 * row as f32);
            if key(name, Rect::from_min_size(corner, vec2(25.0, 27.0))) {
                typed.push_str(name);
            }
        }
    }
    let wide = vec2(94.0, 27.0);
    cancelled |= key("CANCEL", Rect::from_min_size(min + vec2(98.0, 8.0), wide));
    entered |= key("ENTER", Rect::from_min_size(min + vec2(98.0, 101.0), wide));

    for character in typed.chars() {
        match character {
            '<' => {
                text.pop();
            }
            '.' if !text.contains('.') => text.push('.'),
            digit if digit.is_ascii_digit() && text.len() < 6 => text.push(digit),
            _ => {}
        }
    }
    let line = |y: f32, text: &str| {
        let r = Rect::from_min_size(min + vec2(0.0, y), vec2(size.x, 28.0));
        c.centred(r, text, 20.0, white);
    };
    line(140.0, text);
    line(174.0, title);

    cancelled |= c.ui.input(|i| i.pointer.secondary_clicked());
    if cancelled {
        Entry::Cancelled
    } else if entered {
        Entry::Entered(text.parse().ok())
    } else {
        Entry::Pending
    }
}
