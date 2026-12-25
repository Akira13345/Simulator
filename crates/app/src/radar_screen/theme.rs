//! Colours of the radar screen and its brilliance settings.

use eframe::egui::{Color32, Rgba};

/// Preset level of display intensity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Day,
    Night1,
    Night2,
    Night3,
}

impl Level {
    pub const ALL: [Self; 4] = [Self::Day, Self::Night1, Self::Night2, Self::Night3];

    pub fn name(self) -> &'static str {
        match self {
            Self::Day => "DAY",
            Self::Night1 => "NIGHT 1",
            Self::Night2 => "NIGHT 2",
            Self::Night3 => "NIGHT 3",
        }
    }

    /// Light left on texts and echoes.
    fn light(self) -> f32 {
        [1.0, 0.8, 0.6, 0.42][self as usize]
    }

    /// Light left on the sea, which has to darken faster than the echoes.
    fn sea(self) -> f32 {
        [1.0, 0.55, 0.3, 0.12][self as usize]
    }
}

/// Part of the display whose brilliance can be set on its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    HeadingLine,
    EblVrm,
    Cursor,
    Arpa,
    ToolsRings,
    Routes,
    HistoryTracks,
    Maps,
}

impl Part {
    pub const ALL: [Self; 8] = [
        Self::HeadingLine,
        Self::EblVrm,
        Self::Cursor,
        Self::Arpa,
        Self::ToolsRings,
        Self::Routes,
        Self::HistoryTracks,
        Self::Maps,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::HeadingLine => "HEADING LINE",
            Self::EblVrm => "EBL / VRM",
            Self::Cursor => "CURSOR",
            Self::Arpa => "ARPA",
            Self::ToolsRings => "TOOLS / RANGE RINGS",
            Self::Routes => "ROUTES",
            Self::HistoryTracks => "HISTORY TRACKS",
            Self::Maps => "MAPS",
        }
    }
}

/// Brilliance settings, kept separately for each level.
#[derive(Debug, Clone, PartialEq)]
pub struct Brilliance {
    pub level: Level,
    parts: [[f32; Part::ALL.len()]; Level::ALL.len()],
}

impl Default for Brilliance {
    fn default() -> Self {
        Self {
            level: Level::Day,
            parts: [[1.0; _]; _],
        }
    }
}

impl Brilliance {
    /// Brilliance of a part at the present level, from 0 to 1.
    pub fn part(&mut self, part: Part) -> &mut f32 {
        &mut self.parts[self.level as usize][part as usize]
    }

    /// Back to the original settings of the present level.
    pub fn reset(&mut self) {
        self.parts[self.level as usize] = [1.0; _];
    }

    /// Next brighter (negative) or darker (positive) level.
    pub fn shift(&mut self, change: isize) {
        let index = (self.level as usize).saturating_add_signed(change);
        self.level = Level::ALL[index.min(Level::ALL.len() - 1)];
    }

    /// Clicking the level only goes through the night settings.
    pub fn cycle_night(&mut self) {
        self.level = match self.level {
            Level::Day | Level::Night3 => Level::Night1,
            Level::Night1 => Level::Night2,
            Level::Night2 => Level::Night3,
        };
    }

    pub fn palette(&self) -> Palette {
        let light = self.level.light();
        let dim = |r, g, b| scaled(Color32::from_rgb(r, g, b), light);
        let part = |part: Part, r, g, b| {
            let level = self.parts[self.level as usize][part as usize];
            scaled(Color32::from_rgb(r, g, b), light * level)
        };
        Palette {
            text: dim(0, 134, 0),
            highlight: dim(255, 255, 255),
            active: dim(235, 235, 60),
            hatch: dim(120, 112, 20),
            menu: dim(120, 120, 120),
            sea: scaled(Color32::from_rgb(0, 0, 116), self.level.sea()),
            faint: dim(122, 120, 50),
            bright: dim(230, 230, 98),
            trail: dim(120, 160, 225),
            warning: dim(240, 140, 20),
            rim: dim(200, 200, 250),
            rings: part(Part::ToolsRings, 200, 200, 250),
            heading_line: part(Part::HeadingLine, 200, 200, 250),
            cursor: part(Part::Cursor, 255, 255, 255),
            tool: part(Part::ToolsRings, 255, 255, 255),
            target: part(Part::Arpa, 0, 225, 0),
            danger: part(Part::Arpa, 255, 60, 50),
            lost: part(Part::Arpa, 90, 170, 255),
            alarm: dim(255, 30, 20),
            marker_1: part(Part::EblVrm, 0, 225, 0),
            marker_2: part(Part::EblVrm, 240, 50, 50),
        }
    }
}

fn scaled(colour: Color32, light: f32) -> Color32 {
    // Squared because light adds up linearly while the screen does not.
    let rgba = Rgba::from(colour) * (light * light);
    Color32::from(Rgba::from_rgb(rgba.r(), rgba.g(), rgba.b()))
}

/// Colours ready to draw with.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub text: Color32,
    pub highlight: Color32,
    pub active: Color32,
    pub hatch: Color32,
    pub menu: Color32,
    pub sea: Color32,
    pub faint: Color32,
    pub bright: Color32,
    pub trail: Color32,
    pub warning: Color32,
    pub rim: Color32,
    pub rings: Color32,
    pub heading_line: Color32,
    pub cursor: Color32,
    pub tool: Color32,
    pub target: Color32,
    /// Dangerous target.
    pub danger: Color32,
    /// Radio target that has fallen silent.
    pub lost: Color32,
    /// Alarm message.
    pub alarm: Color32,
    /// First bearing line and range marker.
    pub marker_1: Color32,
    pub marker_2: Color32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_are_kept_for_each_level() {
        let mut b = Brilliance::default();
        b.cycle_night();
        *b.part(Part::Cursor) = 0.2;
        b.shift(-1);
        assert_eq!((b.level, *b.part(Part::Cursor)), (Level::Day, 1.0));
        b.shift(1);
        assert_eq!(*b.part(Part::Cursor), 0.2);
        b.reset();
        assert_eq!(*b.part(Part::Cursor), 1.0);
        b.shift(9);
        assert_eq!(b.level, Level::Night3);
    }
}
