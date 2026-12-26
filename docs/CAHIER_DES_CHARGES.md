# Simulateur de navigation – cahier des charges V1

Simulateur personnel inspiré du Navi-Trainer 5000, en version allégée.
Priorité : **radar/ARPA et anticollision**.

Références citées, non fournies dans ce dépôt (documents protégés) :
- « Élève » : manuel *Navigational Bridge* 5.35
- « Instr. » : manuel *Instructor* 5.35
- « RIPAM » : ouvrage 2 du Shom, édition 2016
- « Signalisation » : ouvrage 3 du Shom, édition 2016

## 1. Décisions prises

| Sujet | Choix |
|---|---|
| Machine | MacBook Air M2, 8 Go, écran 2560 × 1664 |
| Langage | Rust, rendu GPU avec wgpu (Metal sur Mac), interface avec egui |
| Radar | BridgeMaster E : textes verts sur noir, cercle bleu, échos jaunes |
| Vue 3D | Vue extérieure plein écran : mer, ciel, avant de son propre navire. Pas d'intérieur de passerelle |
| Usage | Une personne, un Mac : on prépare l'exercice, puis on le joue |
| Zones | Pas-de-Calais, et une zone « pleine mer » sans terre |
| Navires commandés | Dix navires marchands : porte-conteneurs, vraquier, ferry, caboteur, pétrolier géant, méthanier, paquebot, roulier, remorqueur et ravitailleur offshore |
| Modèles 3D | Tous générés par code, volontairement très simples |
| Dépôt | GitHub public, issues et PR, vérifications lancées en local (pas de GitHub Actions) |

## 2. Les cinq écrans

Une seule application, une touche par écran, et un mode écran partagé.

1. **Vue extérieure**
2. **Radar**
3. **Conduite** (conning)
4. **ECDIS** réduit : route à tracer et à suivre, position, navires AIS, sans profondeurs
5. **Instructeur**

## 3. Radar (Élève p. 153-206)

**Image radar**
- Balayage d'antenne et échos calculés selon la taille, la distance et l'orientation de la cible
- Bandes X et S, impulsions SP / MP / LP
- Échos de côte, zones d'ombre, horizon radar, retour de mer et de pluie, bruit
- Réglages GAIN, SEA, RAIN et TUNE, manuels ou automatiques, avec un effet réel sur l'image

**Affichage**
- Standby / Transmit, échelles de 0,125 à 96 NM, cercles de distance
- H UP, N UP, C UP ; RM(R), RM(T), TM ; décentrage et MAX VIEW
- Traînées, vecteurs vrais ou relatifs, luminosité jour et nuit

**Mesure**
- 2 EBL, 2 VRM, ERBL, curseur, parallèles d'index, marques

**ARPA et AIS**
- Acquisition manuelle, et automatique par 2 zones de garde ; 40 cibles au maximum
- Distance, relèvement, CPA, TCPA, route, vitesse, BCR, BCT
- Pistage bruité avec un délai de stabilisation, et cibles perdues
- Alarmes CPA/TCPA, bow crossing, zone de garde, cible perdue
- Manœuvre d'essai (TRIAL), positions passées, cibles AIS

## 4. Conduite (Élève p. 25-48, 62, 68-71 et 76)

- Télégraphe machine, barre, propulseur d'étrave pour les navires qui en ont un
- Propulseurs orientables du remorqueur, du ravitailleur et du paquebot, sur 360°
- Barre (FollowUp), tiller (NonFollowUp) et pilote automatique, en cap ou en route fond
- HDG, MAG, COG, SOG, SET, DRIFT, ROT, RAD, angle de barre, tours, vent
- Panneaux Info Card, Man. Info, Instrum (pilote automatique, loch), Signals, Alarms
- Écran partagé en trois : vue extérieure, radar, conduite
- Ou deux fenêtres, une par écran : le radar et la conduite sur le premier, la vue
  extérieure sur le deuxième
- L'ECDIS à côté de la vue extérieure quand l'exercice donne une route à suivre
- Plus tard : profondeurs, autres pannes de machine
- Physique : inertie, giration, perte de vitesse en virage, distance d'arrêt, vent, courant

## 5. Vue extérieure (Élève p. 30-32)

- Mer en relief tirée du spectre de Pierson-Moskowitz : vagues, moutons et traînées
  d'écume selon le vent, sillages
- Ciel selon l'heure ; nuages en volume, réglables, qui se reflètent dans l'eau et
  l'assombrissent
- Brume ; averses en rideaux sous leur nuage, pluie visible quand on est dessous
- Rotation du regard, jumelles, points de vue passerelle et ailerons
- Navires produits par le code, reconnaissables à leur silhouette : conteneurs un par un,
  panneaux de cale, grues, tuyautages, embarcations, garde-corps
- Ombres portées à bord et sur l'eau, reflets des coques, cabines éclairées la nuit
- Détails et ombres réservés aux navires proches, pour rester fluide
- Bouées et côtes simplifiées
- Référence visuelle : les planches du RIPAM, réalisées avec le simulateur Transas

### Feux et marques (RIPAM, partie C et annexe I)

| Feu | Secteur | Portée, navire ≥ 50 m | Portée, 12 à 50 m |
|---|---|---|---|
| Tête de mât, blanc | 225° | 6 NM | 5 NM (3 NM si moins de 20 m) |
| Côté, vert tribord et rouge bâbord | 112,5° | 3 NM | 2 NM |
| Poupe, blanc | 135° | 3 NM | 2 NM |
| Remorquage, jaune | 135° | 3 NM | 2 NM |
| Visible sur tout l'horizon | 360° | 3 NM | 2 NM |

Statuts possibles pour une cible, avec leurs feux de nuit et leurs marques de jour :
propulsion mécanique, voilier, en pêche, remorquage, non maître de sa manœuvre,
capacité de manœuvre restreinte, handicapé par son tirant d'eau, au mouillage, échoué.

### Balisage (Signalisation, chapitre 1)

Système IALA, région A : latérales, cardinales, danger isolé, eaux saines, spéciales,
avec couleurs, voyants et rythmes de feux. Phares, bateaux-feux et balises radar (racons).

### Sons (désactivés pour le moment, à refaire)

- Machine, propulseur d'étrave, vent, mer et pluie, plus forts depuis les ailerons
- Sifflet, cloche et gong ; signaux des autres navires (règles 34 et 35), selon leur
  taille, leur distance et leur direction (annexe III)
- Alarmes du radar, du navire et de l'équipage ; abordage et échouement
- Calculés par le programme : aucun fichier audio à distribuer

## 6. Instructeur (Instr. ch. 2 et 3)

- Carte de la zone : placer son navire et les cibles ; côtes, bouées et voies de circulation
- Cible : type, cap, vitesse, route par points
- Météo : vent, courant, mer, visibilité, nuages, pluie, heure
- Lancer, pause, accélérer, modifier une cible pendant l'exercice
- Pannes : machine, barre, AIS ; radar : pas de signal, panne ARPA, interférences, bruit
- Chaque cible respecte les règles de barre, ou garde sa route quoi qu'il arrive
- Bilan : CPA et TCPA vrais, passage au plus près, abordage
- Sauvegarder et charger un exercice
- Exercices prêts à l'emploi : rattrapant (règle 13), face à face (règle 14),
  croisement (règle 15), visibilité réduite (règle 19), trafic dense,
  et dans le Pas-de-Calais : suivre une voie, couper le dispositif (règle 10), brume

## 7. Hors V1

ECDIS complet (cartes officielles, profondeurs), réseau, amarrage, remorqueurs, ancres, glace, pêche, SAR et SART, VHF,
évaluation automatique, rejeu complet de l'exercice.

## 8. Objectifs de performance (à mesurer)

- 60 images/s sur la vue 3D et le radar
- Moins de 1 Go de mémoire
- Physique à pas fixe, indépendante de l'affichage

## 9. Données et licences

- Côtes : OpenStreetMap, licence ODbL, à créditer dans l'application
- Cartes marines du Shom : si l'utilisateur possède les siennes (dossier `SHOM/`, format MBTiles),
  elles servent localement à vérifier le trait de côte. Celui d'OpenStreetMap coïncide avec elles à
  Gris-Nez, Calais et Boulogne : l'application n'a pas besoin de les lire. Ni les cartes ni ce qui en est
  tiré ne sont publiés
- Hauteurs du sol : points cotés d'OpenStreetMap, complétés à la main côté anglais, donc approximatives
- Modèles 3D : créés par le code du projet, aucun fichier externe
- Manuels et ouvrages du Shom : consultés comme références, jamais publiés dans le dépôt,
  ni texte ni images
- Aucun logo, image ou fichier du logiciel d'origine n'est repris

## 10. Choix par défaut, à corriger si besoin

- Radar en anglais comme l'original, le reste en français
- Clavier et souris ou trackpad, pas de manette
- Les cibles suivent leur route sans manœuvrer pour t'éviter, avec une option
  « respecte les règles de barre » par cible (RIPAM, partie B)
- Profondeurs simplifiées, sans valeur de navigation réelle

## 11. Étapes

1. **Socle** : fenêtre, boucle de simulation, navire pilotable, cibles
2. **Radar** : image, réglages, modes d'affichage, mesures
3. **ARPA** : pistage, alarmes, manœuvre d'essai, AIS
4. **Vue extérieure** : mer, ciel, navires, feux
5. **Instructeur** : carte, météo, pannes, exercices
6. **Pas-de-Calais** : côtes, bouées, trafic
7. **Finition** : performances, application Mac prête à lancer

Chaque étape se termine par une version que tu peux essayer.
