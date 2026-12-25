# Contribuer

## Déroulement

1. Chaque travail part d'une **issue**.
2. Créer une branche depuis `main` : `feat/12-radar-sweep`, `fix/34-cpa-sign`, `docs/…`, `chore/…`.
3. Lancer les vérifications : `./scripts/check.sh`
4. Ouvrir une **PR** qui contient `Closes #12`.
5. Fusionner en *squash*, puis supprimer la branche.

Personne n'envoie de commit directement sur `main`.

## Langues

- Code, commentaires et commits : anglais
- Issues, PR et documentation : français

## Commits et titres de PR

Format [Conventional Commits](https://www.conventionalcommits.org/fr/) :
`feat(radar): add range rings`. Types : `feat`, `fix`, `docs`, `refactor`, `test`,
`perf`, `chore`.

## Vérifications

Il n'y a pas de GitHub Actions : elles se lancent en local, avant chaque PR.
Le script contrôle le format, clippy et les tests.

## Documents de référence

Les manuels et les ouvrages du Shom sont protégés par le droit d'auteur.
Ne publier ni les fichiers, ni leurs images, ni de longs extraits. Citer la règle ou la page.
