//! Rebuild offline tour assets from pinned downloads and the original CC0 recipes.
use anyhow::{Context, Result, ensure};
use lopdf::{Document, Object, Stream, dictionary};
use sha2::{Digest, Sha256};
use std::{
    fmt::Write,
    fs,
    path::{Path, PathBuf},
};
type Card<'a> = (&'a str, &'a str, [(&'a str, &'a str, &'a str); 3], &'a str);
fn kitchen() -> Result<Vec<u8>> {
    let cards: [Card; 6] = serde_json::from_str(include_str!("cards.json"))?;
    let mut doc = Document::with_version("1.5");
    let parent = doc.new_object_id();
    let mut fonts = lopdf::Dictionary::new();
    for (key, font) in [
        ("Body", "Helvetica"),
        ("Bold", "Helvetica-Bold"),
        ("Title", "Times-Bold"),
    ] {
        fonts.set(
            key,
            doc.add_object(dictionary! {"Type"=>"Font","Subtype"=>"Type1","BaseFont"=>font}),
        );
    }
    let resources = doc.add_object(dictionary! {"Font"=>fonts});
    let mut pages = vec![];
    for (index, (title, intro, rows, footer)) in cards.iter().enumerate() {
        let mut page = "1 .988 .945 rg 0 0 480 620 re f\n.761 .816 .737 RG\n".to_string();
        for j in 0..6 {
            let color = if j == index {
                ".914 .471 .251"
            } else {
                ".965 .855 .443"
            };
            write!(page, "{color} rg 412 512 m ")?;
            for angle in (3..=57).step_by(3) {
                let a = ((j * 60 + angle) as f64).to_radians();
                write!(
                    page,
                    "{:.3} {:.3} l ",
                    412. + 34. * a.cos(),
                    512. + 34. * a.sin()
                )?;
            }
            page.push_str("h f\n");
        }
        let ink = ".086 .243 .212";
        let muted = ".251 .369 .333";
        let label = |p: &mut String,
                     x: i32,
                     y: i32,
                     font: &str,
                     size: i32,
                     color: &str,
                     s: &str|
         -> Result<()> {
            ensure!(
                s.is_ascii() && !s.contains(['(', ')', '\\', '\n']),
                "Use plain printable card text"
            );
            writeln!(p, "{color} rg BT /{font} {size} Tf {x} {y} Td ({s}) Tj ET")?;
            Ok(())
        };
        label(
            &mut page,
            32,
            580,
            "Bold",
            10,
            ink,
            "NEIGHBORHOOD SUPPER    /    KITCHEN NOTES",
        )?;
        label(
            &mut page,
            404,
            580,
            "Bold",
            10,
            ink,
            &format!("0{} / 06", index + 1),
        )?;
        label(&mut page, 32, 500, "Title", 35, ink, title)?;
        label(&mut page, 32, 460, "Body", 14, muted, intro)?;
        for (i, (tag, name, detail)) in rows.iter().enumerate() {
            let y = 423 - i as i32 * 105;
            writeln!(page, "32 {y} m 448 {y} l S")?;
            label(&mut page, 32, y - 32, "Bold", 10, ".643 .255 .129", tag)?;
            label(&mut page, 104, y - 32, "Title", 20, ink, name)?;
            label(&mut page, 104, y - 59, "Body", 12, muted, detail)?;
            if index == 5 {
                writeln!(page, "104 {} m 448 {} l S", y - 88, y - 88)?;
            }
        }
        page.push_str(".882 .929 .859 rg 41 53 m 439 53 l 444 53 448 57 448 62 c 448 95 l 448 100 444 104 439 104 c 41 104 l 36 104 32 100 32 95 c 32 62 l 32 57 36 53 41 53 c f\n");
        label(&mut page, 45, 74, "Bold", 12, ink, footer)?;
        label(
            &mut page,
            32,
            23,
            "Body",
            9,
            muted,
            "SAKINA     /     CC0 1.0",
        )?;
        let content = doc.add_object(Stream::new(dictionary! {}, page.into_bytes()));
        pages.push(Object::Reference(doc.add_object(
            dictionary! {"Type"=>"Page","Parent"=>parent,"Contents"=>content},
        )));
    }
    doc.objects.insert(parent,Object::Dictionary(dictionary!{"Type"=>"Pages","Kids"=>pages,"Count"=>6,"Resources"=>resources,"MediaBox"=>vec![0.into(),0.into(),480.into(),620.into()]}));
    let root = doc.add_object(dictionary! {"Type"=>"Catalog","Pages"=>parent});
    let info=doc.add_object(dictionary!{"Title"=>Object::string_literal("Supper for six"),"Author"=>Object::string_literal("Sakina / CC0 1.0")});
    doc.trailer.set("Root", root);
    doc.trailer.set("Info", info);
    let mut bytes = vec![];
    doc.save_to(&mut bytes)?;
    Ok(bytes)
}
fn index(pdf: &[u8], count: usize) -> Result<String> {
    let pages = pdf_extract::extract_text_from_mem_by_pages(pdf)?;
    ensure!(
        pages.len() == count && pages.iter().any(|p| !p.trim().is_empty()),
        "Missing pages"
    );
    Ok(pages
        .iter()
        .map(|p| {
            p.split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_lowercase()
                + "\n"
        })
        .collect())
}
fn main() -> Result<()> {
    let src = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .context("Supply the downloads directory")?,
    );
    let out = Path::new("crates/sakina-app/assets/tour");
    let mut assets = vec![("Supper for six", kitchen()?, 6)];
    for (file, name, hash, n) in [
        (
            "methods.pdf",
            "18F method cards",
            "16c273cbbd6a09870305907640b57f51587c8a0ed73c0f2174c837abc88e4a53",
            34,
        ),
        (
            "aphids.pdf",
            "Aphid family trees",
            "22d27510bf372ec7e05dfd8886ed4f230f3bdf98323d6f837ae0bb9655f43612",
            10,
        ),
    ] {
        let data = fs::read(src.join(file))?;
        ensure!(
            format!("{:x}", Sha256::digest(&data)) == hash,
            "Unexpected {file}"
        );
        assets.push((name, data, n));
    }
    for (title, pdf, n) in assets {
        let text = index(&pdf, n)?;
        fs::write(out.join(format!("{title}.pdf")), pdf)?;
        fs::write(out.join(format!("{title}.txt")), text)?;
    }
    Ok(())
}
#[test]
fn page_five_is_searchable() {
    let text = index(&kitchen().unwrap(), 6).unwrap();
    assert!(text.lines().nth(4).unwrap().contains("the lemon test"));
}
