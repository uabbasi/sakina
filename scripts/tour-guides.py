"""Rebuild offline readings from pinned public-domain downloads (see assets/tour/README.md)."""
from pathlib import Path
import hashlib
import sys

import pymupdf
from reportlab.lib.colors import HexColor
from reportlab.pdfgen.canvas import Canvas

OUT = Path(__file__).resolve().parents[1] / "crates/sakina-app/assets/tour"
for source, title, digest in [
    ("methods", "18F method cards", "16c273cbbd6a09870305907640b57f51587c8a0ed73c0f2174c837abc88e4a53"),
    ("aphids", "Aphid family trees", "22d27510bf372ec7e05dfd8886ed4f230f3bdf98323d6f837ae0bb9655f43612"),
]:
    data = (Path(sys.argv[1]) / f"{source}.pdf").read_bytes()
    if hashlib.sha256(data).hexdigest() != digest:
        raise ValueError(f"Unexpected download for {title}")
    (OUT / f"{title}.pdf").write_bytes(data)

# Original CC0 tasting booklet. Each page doubles as a printable kitchen card.
cards = [
    ("A table for six", "One pot of red lentils. Two finishes. Six opinions.", [
        ("01", "Start with the same soup", "Keep the lemon on the side until the tasting."),
        ("02", "Put out twelve small cups", "Give each guest a pair labelled A and B."),
        ("03", "Keep a little mystery", "Ask one person to pour and another to collect votes.")],
     "Can you taste a difference before you know what changed?"),
    ("Market basket", "For six bowls and a little extra for tasting.", [
        ("PANTRY", "Red lentils and stock", "2 cups split red lentils, 8 cups vegetable stock, olive oil."),
        ("MARKET", "Onion, garlic and cumin", "1 large onion, 3 garlic cloves, 2 teaspoons ground cumin."),
        ("FINISH", "Lemon, mint and sourdough", "2 lemons, a handful of mint and the loaf from Nadia.")],
     "Choose a heavy pot with room for the lentils to expand."),
    ("Build the base", "Twenty minutes of simmering, with a few minutes to spare.", [
        ("01", "Soften the onion", "Dice it. Stir with 2 tablespoons of oil until translucent."),
        ("02", "Bloom the cumin", "Add crushed garlic and cumin. Stir for half a minute."),
        ("03", "Simmer until tender", "Stir in stock and rinsed lentils. Skim and stir as needed.")],
     "Blend a third of the soup and stir it back for a thicker bowl."),
    ("The last hour", "A little preparation makes time for conversation.", [
        ("16:50", "Put the pot on", "Rinse the lentils while the onions soften."),
        ("17:20", "Set out the tasting cups", "Label six pairs and put out pencils. Keep the soup warm."),
        ("17:45", "Cut the lemons", "Set aside a teaspoon of juice. Cut the rest into wedges.")],
     "At six, tear the bread and bring everyone to the table."),
    ("The lemon test", "Give both cups the same amount of soup.", [
        ("A", "Taste the base", "Ladle a small portion into each of the six A cups."),
        ("B", "Change one thing", "Add a few drops of lemon to each B cup and stir."),
        ("SWAP", "Reverse the order", "Half the table starts with B. Wait to compare opinions.")],
     "Add mint after the vote so everyone is judging the lemon."),
    ("Around the table", "Circle your pick, then write one detail you noticed.", [
        ("A", "I prefer the plain soup", "What tasted fuller or more balanced?"),
        ("B", "I prefer the lemon finish", "What changed in the first spoonful or the aftertaste?"),
        ("TIE", "I would try it again", "Next time, what would you change?")],
     "Keep the winning version in the kitchen notebook."),
]
c = Canvas(str(OUT / "Supper for six.pdf"), pagesize=(480, 620), invariant=True)
c.setTitle("Supper for six")
c.setAuthor("Sakina / CC0 1.0")
ink, muted, orange = "#163E36", "#405E55", "#A44121"


def label(x, y, words, font="Helvetica", size=13, color=ink):
    assert x + c.stringWidth(words, font, size) <= 451, words
    c.setFillColor(HexColor(color))
    c.setFont(font, size)
    c.drawString(x, y, words)


for number, (title, intro, rows, footer) in enumerate(cards, 1):
    c.setFillColor(HexColor("#FFFCF1"))
    c.rect(0, 0, 480, 620, fill=1, stroke=0)
    label(32, 580, "NEIGHBORHOOD SUPPER    /    KITCHEN NOTES", "Helvetica-Bold", 10)
    label(404, 580, f"0{number} / 06", "Helvetica-Bold", 10)
    # A cross section of a lemon, one highlighted segment per card.
    for j in range(6):
        c.setFillColor(HexColor("#E97840" if j == number - 1 else "#F6DA71"))
        c.wedge(378, 478, 446, 546, j * 60 + 3, 54, stroke=0, fill=1)
    label(32, 500, title, "Times-Bold", 35)
    label(32, 460, intro, size=14, color=muted)
    c.setStrokeColor(HexColor("#C2D0BC"))
    for i, (tag, name, detail) in enumerate(rows):
        y = 423 - i * 105
        c.line(32, y, 448, y)
        label(32, y - 32, tag, "Helvetica-Bold", 10, orange)
        label(104, y - 32, name, "Times-Bold", 20)
        label(104, y - 59, detail, size=12, color=muted)
        if number == 6:
            c.line(104, y - 88, 448, y - 88)
    c.setFillColor(HexColor("#E1EDDB"))
    c.roundRect(32, 53, 416, 51, 9, stroke=0, fill=1)
    label(45, 74, footer, "Helvetica-Bold", 12)
    label(32, 23, "SAKINA     /     CC0 1.0", "Helvetica", 9, muted)
    c.showPage()
c.save()

for title, count in [("Supper for six", 6), ("18F method cards", 34), ("Aphid family trees", 10)]:
    with pymupdf.open(OUT / f"{title}.pdf") as doc:
        pages = [" ".join(p.get_text().split()).lower() for p in doc]
        assert len(pages) == count and any(pages)
        (OUT / f"{title}.txt").write_text("\n".join(pages) + "\n", encoding="utf-8")
