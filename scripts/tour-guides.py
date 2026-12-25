"""Original CC0 sample documents. Rebuild with uv run --with reportlab scripts/tour-guides.py."""
from pathlib import Path
from reportlab.pdfgen.canvas import Canvas
from reportlab.lib.colors import HexColor

OUT = Path(__file__).resolve().parents[1] / "crates/sakina-app/assets/tour"
GUIDES = [
    ("Still", "A table for six", "#19493E", "#E09445", "A menu built around one pot.",
     [("16:45", "Market", "Mint, lemons, red lentils"), ("17:10", "Kitchen", "Start the onions and cumin"), ("17:45", "Table", "Set out six bowls and warm the bread")],
     "The last squeeze", "Try a spoonful before you add the lemon.",
     [("01", "Taste", "Put a little soup in two small cups."), ("02", "Compare", "Squeeze a few drops of lemon into just one."), ("03", "Finish", "Let everyone choose. Pass mint and lemon wedges.")]),
    ("Pace", "The missing invite", "#213454", "#F9734A", "A field report from a fictional launch.",
     [("120", "Opened", "People who followed the invite"), ("84", "Started", "People who reached the form"), ("42", "Joined", "People who made it to the workspace")],
     "Where did they go?", "Half the people who start the form leave it.",
     [("01", "Replay", "Jamie switched apps to find the code."), ("02", "Inspect", "Returning to the browser cleared the form."), ("03", "Test", "Keep the draft and compare completion rates.")]),
    ("Folio", "The greenhouse web", "#273D32", "#AF593D", "Follow the energy in a miniature ecosystem.",
     [("01", "Mint", "The plant captures sunlight."), ("02", "Aphids", "Sap feeds a colony under the leaves."), ("03", "Ladybirds", "Larvae hunt among the aphids.")],
     "A field sketch", "Which arrows will you remember tomorrow?",
     [("01", "Observe", "Find a leaf with several visitors."), ("02", "Draw", "Draw each arrow from food to consumer."), ("03", "Recall", "Close the guide and sketch the web from memory.")]),
]
for theme, title, ink, accent, sub, steps, back, question, prompts in GUIDES:
    c = Canvas(str(OUT / (title + ".pdf")), pagesize=(480, 620), invariant=True)
    c.setTitle(title)
    c.setAuthor("Sakina - CC0 1.0")
    for number, (name, intro, rows) in enumerate([(title, sub, steps), (back, question, prompts)], 1):
        def label(x, y, text, size=13, font="Helvetica", color=ink):
            c.setFillColor(HexColor(color))
            c.setFont(font, size)
            c.drawString(x, y, text)
        c.setFillColor(HexColor("#FBF6EA"))
        c.rect(0, 0, 480, 620, stroke=0, fill=1)
        label(36, 578, "SAKINA     /     "+theme.upper()+"      +      FIELD NOTES", 10, "Helvetica-Bold")
        label(407, 578, f"0{number} / 02", 10)
        c.setStrokeColor(HexColor(ink))
        c.line(36, 562, 444, 562)
        label(35, 504, name, 37, "Helvetica-Bold" if theme == "Pace" else "Times-Bold")
        label(36, 475, intro, 15)
        c.setFillColor(HexColor(ink))
        c.roundRect(36, 326, 408, 120, 10, fill=1, stroke=0)
        c.setStrokeColor(HexColor("#FBF6EA"))
        c.setFillColor(HexColor(accent))
        c.setLineWidth(2)
        if theme == "Still":
            for x in (135, 240, 345):
                c.circle(x, 386, 42, fill=0)
                c.circle(x, 386, 33, fill=1)
                c.arc(x-22, 364, x+22, 408, 0, 150)
        elif theme == "Pace":
            for i, w in enumerate((305, 214, 107)):
                c.roundRect(58, 411-i*35, w, 17, 4, fill=1, stroke=0)
                label(382, 413-i*35, ("120", "84", "42")[i], 14, "Helvetica-Bold", "#FBF6EA")
        else:
            for i, x in enumerate((104, 240, 376)):
                c.circle(x, 397, 22, fill=1)
                label(x-26, 349, ("   MINT", " APHIDS", "LADYBIRD")[i], 10, "Helvetica-Bold", "#FBF6EA")
                if i < 2:
                    c.line(x+34, 397, x+100, 397)
                    for diff in (-6, 6):
                        c.line(x+100, 397, x+91, 397+diff)
        for i, (key, topic, caption) in enumerate(rows):
            y = 278-i*72
            label(36, y, key, 16, "Helvetica-Bold", accent)
            label(113, y, topic, 18, "Helvetica-Bold")
            label(113, y-23, caption)
        c.setStrokeColor(HexColor(ink))
        c.setLineWidth(1)
        c.line(36, 75, 444, 75)
        label(36, 45, "Sakina  /  CC0 1.0     Free to copy, share and adapt.", 10)
        c.showPage()
    c.save()
