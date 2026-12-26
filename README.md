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
| B | Passerelle : vue extérieure, radar et conduite ensemble |
| V, C, R, E | Vue extérieure, écran de conduite, radar ou ECDIS en grand |
| I | Instructeur : exercices, carte, météo et pannes |
| D | Deux écrans : ouvre ou ferme la deuxième fenêtre |
| J | Jumelles, dans la vue extérieure |
| ↑ ↓ | Télégraphe machine |
| ← → | Barre, par pas de 5° |
| X | Barre à zéro |
| A | Pilote automatique sur le cap actuel |
| Espace | Pause |
| Molette | Échelle de la vue de dessus et de l'ECDIS, grossissement des jumelles |

Les séparations de la passerelle se déplacent à la souris.

## Navires

Le navire se choisit en bas à droite. Les chiffres sont typiques de chaque type.

| Navire | Vitesse | Demi-tour, barre toute | Arrêt d'urgence |
|---|---|---|---|
| Porte-conteneurs 300 m | 22 nd | 3 min 55 | 3 670 m |
| Vraquier 225 m | 14,5 nd | 4 min 20 | 3 050 m |
| Ferry 185 m | 24 nd | 1 min 55 | 1 640 m |
| Caboteur 90 m | 12 nd | 1 min 55 | 700 m |
| Pétrolier géant 333 m | 15,5 nd | 6 min 50 | 4 990 m |
| Méthanier 295 m | 19,5 nd | 4 min 20 | 3 590 m |
| Paquebot 330 m | 22 nd | 3 min 55 | 3 180 m |
| Roulier 200 m | 19,5 nd | 2 min 45 | 2 260 m |
| Remorqueur 32 m | 13 nd | 30 s | 210 m |
| Ravitailleur 85 m | 14 nd | 1 min 20 | 580 m |

Le remorqueur, le ravitailleur et le paquebot ont des **propulseurs orientables** à
la place de la barre. À 0° ils poussent vers l'avant, à 90° ils font pivoter le
navire, à 180° ils le freinent.

L'écran de conduite reprend l'organisation d'un *conning display* : les commandes
restent toujours visibles, et les boutons du bas appellent les panneaux.

| Panneau | Contenu |
|---|---|
| Info Card | Caractéristiques, girations, distances d'arrêt, déviation |
| Man. Info | Cadrans, compas magnétique, pompes, arrêt d'urgence |
| Instrum | Réglages du pilote automatique, loch |
| Signals | Feux, marques de jour, signaux de brume, sifflet |
| Alarms | Alarmes du navire et alarmes données depuis la passerelle |

Laisser la souris sur un bouton affiche une explication en français. Les feux du
navire sont éteints au départ : les allumer dans **Signals** la nuit et par brume.

### Deux écrans

Le bouton **2 écrans** (touche D) ouvre la vue extérieure dans une deuxième fenêtre, sur
l'autre écran s'il y en a un ; la première garde le radar à gauche et la conduite à
droite. La barre du bas de chaque fenêtre permet de changer ce qu'elle montre. Les
touches fonctionnent dans les deux fenêtres.

### ECDIS

Une petite carte électronique (touche E) montre la côte, les bouées, les voies, la route
à suivre et les navires reçus par l'AIS, en rouge s'ils vont passer à moins d'un
demi-mille dans les douze minutes. Cliquer sur un navire donne sa route, sa vitesse, son
CPA et son TCPA. La colonne de droite donne le prochain point, la distance restante,
l'écart de route (XTE) et l'heure d'arrivée. Elle ne connaît pas les profondeurs et ne
montre pas les navires sans AIS : pour eux, il y a le radar et la veille.

**Edit route** trace la route à suivre : un clic ajoute un point, ou l'insère s'il est sur
un tronçon ; glisser un point le déplace ; un clic droit le supprime. La colonne de droite
donne le cap et la longueur de chaque tronçon. Un tronçon qui passe à moins de 0,2 mille
de la terre devient rouge.

### Exercices

L'écran **Instructeur** (touche I) propose dix-huit exercices prêts, dont
seize d'anticollision, et un exercice surprise tiré au hasard. **Commencer** lance
l'exercice sur la passerelle, radar en marche ; **Préparer** le charge en pause pour
le modifier avant.

- **Nouvel exercice** : une carte vide, en pleine mer ou dans le Pas-de-Calais
- Clic droit sur la carte : ajouter un navire, au besoin en route de collision ; sur un
  navire : lui tracer une route, le dupliquer ou le supprimer
- **Tracer ma route** : la route que votre navire doit suivre, montrée sur l'ECDIS
- Glisser un navire, un point de route ou une averse pour le déplacer
- Onglet **Navire** : type, état, cap, vitesse, respect des règles de barre, AIS
- Onglets **Météo** (vent, nuages, brume, averses…) et **Pannes** : utilisables aussi
  pendant l'exercice
- Onglet **Consigne** : consigne, corrigé, conduite de tous les navires
- Tableau du bas : CPA et TCPA vrais, et passage au plus près de chaque navire

Six exercices se passent dans le Pas-de-Calais, avec ses côtes, ses bouées et phares
(système IALA, région A), son dispositif de séparation et un trafic imaginaire qui suit
les voies. Le simulateur ne connaît pas les profondeurs : seule la côte arrête le navire.

**Traversée : de Calais à Douvres** fait passer d'un point A à un point B, sur 17 milles,
au milieu d'une centaine de navires. L'ECDIS s'affiche alors à côté de la vue extérieure.
Avant de commencer, on choisit la conduite des autres : ils **respectent le RIPAM**, ou
ils **ne le respectent pas** et ne s'écartent jamais de vous. L'arrivée affiche la durée
et le passage le plus serré.

Le bouton **Exercice**, en bas de l'écran, affiche la consigne, le bilan et le corrigé.
Les exercices enregistrés sont des fichiers texte, dans
`~/Library/Application Support/Simulator/Exercises`.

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

## Données

La côte, les bouées et le dispositif de séparation du Pas-de-Calais viennent
d'OpenStreetMap : © les contributeurs d'[OpenStreetMap](https://www.openstreetmap.org/copyright),
licence ODbL. Détails dans [crates/sim/data](crates/sim/data/README.md).

## Contribuer

Voir [CONTRIBUTING.md](CONTRIBUTING.md).
