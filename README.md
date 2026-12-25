# Simulator

Simulateur de navigation maritime léger, centré sur le **radar/ARPA** et
l'**anticollision**. Écrit en Rust, pensé pour tourner sur un MacBook Air M2 (8 Go).

> Projet personnel, sans lien avec Wärtsilä ou Transas.
> Ne pas utiliser pour la navigation réelle.

## Lancer

Il faut [Rust](https://rustup.rs) (version stable).

```bash
cargo run --release
```

| Touche | Action |
|---|---|
| V, C, R | Vue extérieure, écran de conduite, écran radar |
| J | Jumelles, dans la vue extérieure |
| ↑ ↓ | Télégraphe machine |
| ← → | Barre, par pas de 5° |
| X | Barre à zéro |
| A | Pilote automatique sur le cap actuel |
| Espace | Pause |
| Molette | Échelle de la vue de dessus, grossissement des jumelles |

Dans la vue extérieure, faire glisser l'image pour tourner la tête, ou choisir un
côté dans la barre du haut. On peut aussi se placer sur un aileron. L'échelle du
haut donne les relèvements vrais.

**Conditions** règle l'heure, la visibilité et le vent, et donne un statut à chaque
navire : au mouillage, en pêche, non maître de sa manœuvre... Ses feux la nuit et
ses marques le jour changent alors selon le RIPAM.

Le radar se règle à la souris et démarre en veille : cliquer sur **TRANSMIT**.
Un champ devient blanc au passage du curseur, et deux petites cases indiquent
quels boutons de la souris il accepte. Clic gauche pour agir, clic droit pour
ouvrir un menu ou le fermer. Une barre se règle par un clic, un déplacement de
la souris, puis un second clic.

Pour suivre un navire, cliquer sur son écho : le vecteur apparaît après environ
40 secondes, et devient précis après 3 minutes. Un clic droit abandonne la cible.

Les alarmes clignotent en rouge sous les marqueurs : un clic les acquitte. La
touche AZ règle deux zones de garde, qui acquièrent seules ce qui y entre. Les
limites de CPA et de TCPA sont dans ARPA, puis LIMITS & SETTINGS.

Avant de manœuvrer, la touche TRIAL montre l'effet d'un changement de cap ou de
vitesse sur les vecteurs, sans toucher au navire.

Les triangles sont les navires reçus par AIS. Un premier clic active le triangle,
un deuxième acquiert l'écho radar en dessous, les suivants passent de l'un à
l'autre. Un clic sur le panneau de la cible affiche son identité. Pour s'exercer
au radar seul, couper AIS DATA dans le menu ARPA.

## Avancement

Le projet avance par étapes, suivies dans les
[jalons](https://github.com/Akira13345/Simulator/milestones) et les
[issues](https://github.com/Akira13345/Simulator/issues).
Le détail est dans le [cahier des charges](docs/CAHIER_DES_CHARGES.md).

## Contribuer

Voir [CONTRIBUTING.md](CONTRIBUTING.md).
