//! Short instructions, in the language of the user.

use eframe::egui::{Align2, pos2};

use super::board::{Board, INK};

const LINES: [(&str, &str); 14] = [
    (
        "Télégraphe",
        "glisser la poignée ou cliquer sur un ordre  (↑ ↓)",
    ),
    (
        "Barre",
        "FollowUp : régler l'angle avec le levier  (← →, X pour zéro)",
    ),
    ("Tiller", "NonFollowUp : maintenir PORT ou STBD"),
    ("Pilote automatique", "Auto : tient le cap actuel  (A)"),
    (
        "Regard",
        "cliquer ou glisser sur le compas, arc vert = champ de vision",
    ),
    ("Jumelles", "bouton au centre du compas  (J)"),
    (
        "Vent et courant",
        "flèche bleue : vent relatif ; flèche verte : courant",
    ),
    (
        "Info Card",
        "caractéristiques, girations, distances d'arrêt, déviation",
    ),
    (
        "Man. Info",
        "cadrans, compas magnétique, pompes, arrêt d'urgence",
    ),
    (
        "Instrum",
        "réglages du pilote automatique et loch ; Up pour revenir",
    ),
    ("Signals", "feux, marques de jour et signaux sonores"),
    ("Alarms", "clignotant : à acquitter ; fixe : acquittée"),
    (
        "Light et Dimmer",
        "éclairage des panneaux et des indicateurs",
    ),
    ("Explications", "laisser la souris sur un bouton"),
];

pub fn show(b: &mut Board) {
    let ink = b.paint(INK);
    b.text(pos2(369.0, 304.0), Align2::CENTER_CENTER, "Aide", 20.0, ink);
    for (i, (name, text)) in LINES.into_iter().enumerate() {
        let y = 340.0 + 26.0 * i as f32;
        b.text(pos2(170.0, y), Align2::RIGHT_CENTER, name, 15.0, ink);
        b.text(pos2(184.0, y), Align2::LEFT_CENTER, text, 15.0, ink);
    }
}
