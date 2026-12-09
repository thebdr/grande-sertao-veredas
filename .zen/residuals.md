# Residuals

What a clause's refute rounds left unanswered when the stopping rule verified it
(`docs/veredas-plan.md`, decisions log, 2026-12-09): after two consecutive rounds that find only
gaps in the tests, the code under test being right, the clause is verified and what the last round
found is listed here, to be managed later. One section per clause; an item goes when a test
answers it or it is ruled out.

## C-005, law L5 (the dependency map): verified 2026-12-09 after fourteen rounds

Rounds 12, 13 and 14 found gaps in the tests only. Left from round 14 (its account is the last
section of `.zen/evidence/C-005.md`; the critic's mutants and layouts are named there):

- **A stray folder whose path is a prefix of a listed member's** (`crate` beside
  `crates/veredas-…`). A law that told a listed folder by `listed.starts_with(folder)` would drop
  the stray crate from the unlisted ones and hide what the bench reaches through it. No case
  holds it; the cases for a longer folder, another case and a folder beneath a member exist.
- **An unlisted crate whose name is a shorter prefix of a member's** (`mete` beside the tool
  `meter`). A law that took it for the member would name an edge the description does not. No
  case holds it; the cases for a longer name and for other capitals exist.
- **A listed member written `./crates/x` or `crates/x/`.** With `normalize` broken, L5 misses
  that member's edges; L1 goes red on the same tree, so the repository's gate still fails. No L5
  case writes a member's path that way.
