# Readings in the tour

Every reading opens locally and has a CC0 public-domain dedication. The project names, people, schedules and messages in Sakina are fictional. The two external PDFs are complete, unchanged downloads. Their authors have no affiliation with Sakina.

| Look | Reading and credit | Opens at |
| --- | --- | --- |
| Still | *Supper for six*, an original six-page kitchen guide and tasting sheet for this tour. Released under [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). | Page 5, the lemon test |
| Pace | [18F Method Cards, print-at-home edition](https://github.com/18F/methods/blob/main/assets/downloads/18F-Method-Cards-Print-at-Home.pdf) from 18F, U.S. General Services Administration. [Public-domain dedication](https://github.com/18F/methods/blob/main/LICENSE.md). | Page 30 of 34, usability testing |
| Folio | [Ren et al., PLOS ONE (2019), e0213181](https://doi.org/10.1371/journal.pone.0213181), on the family tree of gall-forming aphids. CC0 dedication on page 1. | Page 4 of 10, Figure 1 |

## Rebuild

Save the [18F download](https://raw.githubusercontent.com/18F/methods/main/assets/downloads/18F-Method-Cards-Print-at-Home.pdf) as `methods.pdf` and the [article PDF](https://journals.plos.org/plosone/article/file?id=10.1371%2Fjournal.pone.0213181&type=printable) as `aphids.pdf` in a separate directory. Run `uv run --with pymupdf --with reportlab python scripts/tour-guides.py DIRECTORY` from the repository root. The script verifies both source hashes, builds the kitchen guide and extracts one line of text per page for offline search. No Python dependency is needed to run the app.
