//! Lights, shapes and sound signals of own ship.

use eframe::egui::{Pos2, Rect, Vec2, pos2, vec2};
use sim::signals::{Colour, OwnSignals, ShapeKind};
use sim::{Lamp, World};

use super::Playing;
use super::board::{Board, INK, SHADE, Tone, WINDOW, area};
use crate::sound::{Horn, Note};

/// Long and short blasts, in seconds (rule 32).
const LONG: Note = Note::Whistle(5.0);
const SHORT: Note = Note::Whistle(1.0);
/// Longest signal given by hand.
const HELD: f64 = 20.0;

/// Signal repeated in restricted visibility (rule 35).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Pattern {
    name: &'static str,
    help: &'static str,
    /// Long blasts, then short ones.
    blasts: (usize, usize),
    /// Seconds between two signals.
    period: f64,
}

const PATTERNS: [Pattern; 5] = [
    Pattern {
        name: "Fog: one long",
        help: "Règle 35 a : à propulsion mécanique, avec de l'erre",
        blasts: (1, 0),
        period: 120.0,
    },
    Pattern {
        name: "Fog: two long",
        help: "Règle 35 b : en route mais stoppé et sans erre",
        blasts: (2, 0),
        period: 120.0,
    },
    Pattern {
        name: "Fog: one long, two short",
        help: "Règle 35 c : non maître, manœuvre restreinte, handicapé par le tirant d'eau, \
               voile, pêche, remorqueur",
        blasts: (1, 2),
        period: 120.0,
    },
    Pattern {
        name: "Fog: one long, three short",
        help: "Règle 35 e : navire remorqué",
        blasts: (1, 3),
        period: 120.0,
    },
    Pattern {
        name: "Fog: one long, four short",
        help: "Règle 35 k : bateau-pilote en service, avec de l'erre",
        blasts: (1, 4),
        period: 120.0,
    },
];

/// Signal repeated without anyone at the button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Automatic {
    Fog(usize),
    AtAnchor,
    Aground,
}

impl Automatic {
    fn period(self) -> f64 {
        match self {
            Self::Fog(i) => PATTERNS[i].period,
            Self::AtAnchor | Self::Aground => 60.0,
        }
    }

    /// `long` ships also sound a gong aft, right after the bell.
    fn notes(self, long: bool) -> Vec<Note> {
        let rapid = |note: Note, seconds: f64| {
            let stroke = if note == Note::Gong { 1.0 } else { 0.5 };
            vec![note; (seconds / stroke) as usize]
        };
        let strokes = [Note::Bell, Note::Silence(0.7)].repeat(3);
        let anchored = || {
            let mut notes = rapid(Note::Bell, 5.0);
            if long {
                notes.extend(rapid(Note::Gong, 5.0));
            }
            notes
        };
        match self {
            Self::Fog(i) => {
                let (long, short) = PATTERNS[i].blasts;
                // About two seconds after a long blast, one after a short one.
                let mut notes = [LONG, Note::Silence(2.0)].repeat(long);
                notes.extend([SHORT, Note::Silence(1.0)].repeat(short));
                notes
            }
            Self::AtAnchor => anchored(),
            // Three strokes before and after the bell.
            Self::Aground => {
                let mut notes = strokes.clone();
                notes.extend(rapid(Note::Bell, 5.0));
                notes.extend(&strokes);
                if long {
                    notes.extend(rapid(Note::Gong, 5.0));
                }
                notes
            }
        }
    }
}

#[derive(Debug, Default)]
pub struct Signals {
    automatic: Option<Automatic>,
    /// Exercise time of the next automatic signal.
    next: f64,
    /// Whether a button is held down.
    whistling: bool,
    horn: Horn,
    /// Lights to put back at the end of the test.
    tested: Option<Vec<Lamp>>,
}

/// Longer ships have a deeper whistle (annex III).
fn pitch(length: f64) -> f64 {
    match length {
        l if l >= 200.0 => 120.0,
        l if l >= 75.0 => 210.0,
        _ => 400.0,
    }
}

impl Signals {
    /// Gives the automatic signals in time.
    pub fn sound(&mut self, world: &World, playing: Playing) {
        let Some(automatic) = self.automatic else {
            return;
        };
        if playing.paused || world.time() < self.next {
            return;
        }
        self.next = world.time() + automatic.period();
        // Played faster, the exercise would make the signals overlap.
        if !self.horn.is_busy() {
            let length = world.own.particulars().length;
            self.horn
                .play(&automatic.notes(length >= 100.0), pitch(length));
        }
    }

    pub fn show(&mut self, b: &mut Board, world: &mut World) {
        let length = world.own.particulars().length;
        self.lights(b, &mut world.own.signals);
        shapes(b, &mut world.own.signals);
        self.sounds(b, world.time(), length);
    }

    fn lights(&mut self, b: &mut Board, signals: &mut OwnSignals) {
        let hull = [
            pos2(120.0, 286.0),
            pos2(228.0, 330.0),
            pos2(228.0, 706.0),
            pos2(12.0, 706.0),
            pos2(12.0, 330.0),
        ];
        b.polygon(&hull, b.paint(SHADE), b.paint(INK));
        let centre = |y: f32| Rect::from_center_size(pos2(120.0, y), vec2(80.0, 34.0));
        let side = |x: f32| Rect::from_center_size(pos2(x, 366.0), vec2(58.0, 34.0));
        let lamps = [
            (
                "Bow\nanchor",
                "Feu de mouillage avant",
                Tone::Yellow,
                Lamp::BowAnchor,
                centre(326.0),
            ),
            (
                "Masthead\nforward",
                "Feu de tête de mât avant",
                Tone::Yellow,
                Lamp::ForeMasthead,
                centre(366.0),
            ),
            (
                "Port\nside",
                "Feu de côté bâbord",
                Tone::Red,
                Lamp::Port,
                side(45.0),
            ),
            (
                "Stbd\nside",
                "Feu de côté tribord",
                Tone::Green,
                Lamp::Starboard,
                side(195.0),
            ),
            (
                "Second\nmasthead",
                "Feu de tête de mât arrière",
                Tone::Yellow,
                Lamp::AftMasthead,
                centre(554.0),
            ),
            (
                "Stern\nlight",
                "Feu de poupe",
                Tone::Yellow,
                Lamp::Stern,
                centre(612.0),
            ),
            (
                "Stern\nanchor",
                "Feu de mouillage arrière",
                Tone::Yellow,
                Lamp::SternAnchor,
                centre(670.0),
            ),
        ];
        for (label, help, tone, lamp, r) in lamps {
            let name = label.replace('\n', " ");
            if b.button(&name, help, r, (label, tone, signals.is_lit(lamp))) {
                signals.switch(lamp);
            }
        }
        // All-round lights, one above the other on the signal mast.
        for level in 0..3u8 {
            let y = 418.0 + 36.0 * f32::from(level);
            for (name, colour, tone, x) in [
                ("Red", Colour::Red, Tone::Red, 60.0),
                ("White", Colour::White, Tone::Yellow, 120.0),
                ("Green", Colour::Green, Tone::Green, 180.0),
            ] {
                let lamp = Lamp::Signal(level, colour);
                let name = format!("{name} {}", level + 1);
                let help = "Feu visible sur tout l'horizon, au mât de signaux";
                let r = Rect::from_center_size(pos2(x, y), Vec2::splat(28.0));
                if b.button(&name, help, r, ("", tone, signals.is_lit(lamp))) {
                    signals.switch(lamp);
                }
            }
        }

        let place = |i: usize| {
            let top = 330.0 + 46.0 * i as f32;
            area(240.0, top, 326.0, top + 38.0)
        };
        let help = "Éteindre tous les feux";
        if b.button(
            "Lights Off",
            help,
            place(0),
            ("Lights\nOff", Tone::Grey, false),
        ) {
            signals.lamps.clear();
        }
        let help = "Feux d'un navire à propulsion mécanique faisant route (règle 23)";
        let face = ("Navigation\nlights", Tone::Grey, false);
        if b.button("Navigation lights", help, place(1), face) {
            signals.lamps = Lamp::NAVIGATION.to_vec();
        }
        let help = "Essai : tout s'allume tant qu'on appuie";
        let held = b.held("Test lights", help, place(2), ("Test", Tone::Grey, false));
        if held && self.tested.is_none() {
            self.tested = Some(std::mem::replace(&mut signals.lamps, every_lamp()));
        } else if !held && let Some(before) = self.tested.take() {
            signals.lamps = before;
        }
        let help = "Éclairage de pont, obligatoire au mouillage à partir de 100 m (règle 30)";
        let face = ("Deck\nLights", Tone::Green, signals.is_lit(Lamp::Deck));
        if b.button("Deck Lights", help, place(3), face) {
            signals.switch(Lamp::Deck);
        }
    }

    fn sounds(&mut self, b: &mut Board, time: f64, length: f64) {
        let plate = area(554.0, 284.0, 732.0, 706.0);
        b.plate(plate);
        b.caption(pos2(643.0, 298.0), "Fog signals");
        let mut chosen = self.automatic;
        let mut top = 310.0;
        let mut place = || {
            let r = area(562.0, top, 724.0, top + 26.0);
            top += 31.0;
            r
        };
        for (i, pattern) in PATTERNS.iter().enumerate() {
            let r = place();
            let lit = self.automatic == Some(Automatic::Fog(i));
            if b.button(pattern.name, pattern.help, r, ("", Tone::Green, lit)) {
                chosen = Some(Automatic::Fog(i));
            }
            blasts(b, r, pattern.blasts, lit);
        }
        for (label, help, signal) in [
            (
                "At anchor",
                "Règle 35 g : cloche 5 s chaque minute, puis gong à partir de 100 m",
                Automatic::AtAnchor,
            ),
            (
                "Aground",
                "Règle 35 h : trois coups de cloche avant et après le signal de mouillage",
                Automatic::Aground,
            ),
        ] {
            let lit = self.automatic == Some(signal);
            if b.button(label, help, place(), (label, Tone::Green, lit)) {
                chosen = Some(signal);
            }
        }
        let face = ("No Auto Sound", Tone::Green, self.automatic.is_none());
        if b.button(
            "No Auto Sound",
            "Arrêter les signaux répétés",
            place(),
            face,
        ) {
            chosen = None;
        }
        if chosen != self.automatic {
            self.automatic = chosen;
            self.next = time;
            self.horn.stop();
        }

        b.caption(pos2(643.0, 580.0), "By hand");
        let r = area(562.0, 592.0, 724.0, 636.0);
        let help = "Sifflet, tant qu'on appuie. 1 bref : je viens sur tribord ; 2 brefs : sur \
                    bâbord ; 3 brefs : je bats en arrière ; 5 brefs : doute (règle 34)";
        let held = b.held("Tyfon", help, r, ("Tyfon", Tone::Grey, self.whistling));
        if held && !self.whistling {
            self.horn.play(&[Note::Whistle(HELD)], pitch(length));
        } else if !held && self.whistling {
            self.horn.stop();
        }
        self.whistling = held;
        let strokes = [
            ("Gong", "Gong", Note::Gong, 1),
            ("Bell", "Un coup de cloche", Note::Bell, 1),
            ("R.Bell", "Cloche pendant 5 secondes", Note::Bell, 10),
        ];
        for (i, (label, help, note, count)) in strokes.into_iter().enumerate() {
            let left = 562.0 + 55.0 * i as f32;
            let r = area(left, 646.0, left + 52.0, 686.0);
            if b.button(label, help, r, (label, Tone::Grey, false)) {
                self.horn.play(&vec![note; count], pitch(length));
            }
        }
    }
}

fn every_lamp() -> Vec<Lamp> {
    let mut lamps = Lamp::NAVIGATION.to_vec();
    lamps.extend([Lamp::BowAnchor, Lamp::SternAnchor, Lamp::Deck]);
    for level in 0..3 {
        lamps.extend([Colour::Red, Colour::White, Colour::Green].map(|c| Lamp::Signal(level, c)));
    }
    lamps
}

/// Long and short marks of a signal, on its button.
fn blasts(b: &Board, r: Rect, (long, short): (usize, usize), lit: bool) {
    let ink = if lit { b.shine(INK) } else { b.paint(WINDOW) };
    let mut x = r.left() + 14.0;
    for _ in 0..long {
        let mark = Rect::from_min_size(pos2(x, r.center().y - 4.0), vec2(28.0, 8.0));
        b.fill(mark, ink);
        x += 38.0;
    }
    for _ in 0..short {
        b.disc(pos2(x + 4.0, r.center().y), 4.5, ink);
        x += 17.0;
    }
}

const SHAPES: [(&str, &str, ShapeKind); 5] = [
    ("Ball", "Boule", ShapeKind::Ball),
    ("Cone up", "Cône, pointe en haut", ShapeKind::ConeUp),
    ("Diamond", "Bicône", ShapeKind::Diamond),
    ("Cone down", "Cône, pointe en bas", ShapeKind::ConeDown),
    ("Cylinder", "Cylindre", ShapeKind::Cylinder),
];

/// Day shapes on their halyard, and those that can be added.
fn shapes(b: &mut Board, signals: &mut OwnSignals) {
    let plate = area(334.0, 284.0, 548.0, 706.0);
    b.plate(plate);
    b.caption(pos2(441.0, 298.0), "Day shapes");
    let ink = b.paint(INK);
    // The ship from ahead, under her mast.
    let hull = [
        pos2(376.0, 566.0),
        pos2(506.0, 566.0),
        pos2(488.0, 628.0),
        pos2(441.0, 642.0),
        pos2(394.0, 628.0),
    ];
    b.polygon(&hull, b.paint(SHADE), ink);
    b.fill(area(406.0, 528.0, 476.0, 566.0), b.paint(SHADE));
    b.line(pos2(441.0, 528.0), pos2(441.0, 326.0), 3.0, ink);
    b.line(pos2(412.0, 340.0), pos2(470.0, 340.0), 3.0, ink);
    for place in 0..OwnSignals::MOST_SHAPES {
        let at = pos2(486.0, 372.0 + 52.0 * place as f32);
        match signals.shapes.get(place) {
            Some(&kind) => shape(b, at, 18.0, kind),
            None => b.circle(at, 18.0, 1.0, b.paint(SHADE)),
        }
    }
    let r = area(342.0, 356.0, 402.0, 384.0);
    if b.button(
        "Clear",
        "Amener les marques",
        r,
        ("Clear", Tone::Grey, false),
    ) {
        signals.shapes.clear();
    }
    for (i, (name, help, kind)) in SHAPES.into_iter().enumerate() {
        let left = 342.0 + 40.0 * i as f32;
        let r = area(left, 658.0, left + 38.0, 696.0);
        if b.button(name, help, r, ("", Tone::Grey, false)) {
            signals.hoist(kind);
        }
        shape(b, r.center(), 12.0, kind);
    }
}

fn shape(b: &Board, at: Pos2, size: f32, kind: ShapeKind) {
    let ink = b.paint(INK);
    let corner = |x: f32, y: f32| at + vec2(x, y) * size;
    match kind {
        ShapeKind::Ball => b.disc(at, size, ink),
        ShapeKind::Diamond => {
            let corners = [
                corner(0.0, -1.0),
                corner(0.8, 0.0),
                corner(0.0, 1.0),
                corner(-0.8, 0.0),
            ];
            b.polygon(&corners, ink, ink);
        }
        ShapeKind::Cylinder => {
            b.fill(Rect::from_center_size(at, vec2(1.2, 2.0) * size), ink);
        }
        ShapeKind::ConeUp => {
            let corners = [corner(0.0, -0.9), corner(0.9, 0.8), corner(-0.9, 0.8)];
            b.polygon(&corners, ink, ink);
        }
        ShapeKind::ConeDown => {
            let corners = [corner(0.0, 0.9), corner(-0.9, -0.8), corner(0.9, -0.8)];
            b.polygon(&corners, ink, ink);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seconds(notes: &[Note]) -> f64 {
        notes
            .iter()
            .map(|note| match note {
                Note::Whistle(s) | Note::Silence(s) => *s,
                Note::Bell => 0.5,
                Note::Gong => 1.0,
            })
            .sum()
    }

    #[test]
    fn signals_end_before_the_next_one() {
        let mut all = vec![Automatic::AtAnchor, Automatic::Aground];
        all.extend((0..PATTERNS.len()).map(Automatic::Fog));
        for signal in all {
            assert!(seconds(&signal.notes(true)) < signal.period() / 2.0);
        }
    }

    #[test]
    fn a_bell_rings_for_five_seconds_at_anchor() {
        assert_eq!(seconds(&Automatic::AtAnchor.notes(false)), 5.0);
        assert_eq!(seconds(&Automatic::AtAnchor.notes(true)), 10.0);
    }
}
