// Daybook's bundled Material Symbols are single-path Android vectors. Reuse their
// original path data and coordinate system on every Rune target.
fn main() {
    use std::{fs, path::PathBuf};
    let dir = "../../Daybook/shared/src/commonMain/composeResources/drawable";
    println!("cargo:rerun-if-changed={dir}");
    let mut icons = Vec::new();
    for file in fs::read_dir(dir).unwrap() {
        let path = file.unwrap().path();
        let file = path.file_name().unwrap().to_str().unwrap();
        let Some(key) = file
            .strip_prefix("icon_")
            .and_then(|s| s.strip_suffix(".xml"))
        else {
            continue;
        };
        let xml = fs::read_to_string(&path).unwrap();
        assert!(
            xml.contains("android:translateY=\"960\"") && xml.matches("<path ").count() == 1,
            "{file}"
        );
        let data = xml
            .split_once("android:pathData=\"")
            .unwrap()
            .1
            .split_once('"')
            .unwrap()
            .0;
        let body = format!(
            r#"<path transform="translate(0 960)" fill="currentColor" stroke="none" d="{data}"/>"#
        );
        icons.push(format!(
            "rune::Icon {{ name: {key:?}, view: 960., body: {body:?} }}"
        ));
    }
    icons.sort();
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    fs::write(
        out.join("daybook_icons.rs"),
        format!("&[{}]", icons.join(",\n")),
    )
    .unwrap();
}
