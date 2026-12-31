//! Rebuild the bundled, quantized search model from the pinned release.
use anyhow::{Result, ensure};
use sha2::{Digest, Sha256};
use std::{fs, path::Path, time::Duration};
fn read(name: &str, digest: &str) -> Result<Vec<u8>> {
    let url = format!(
        "https://huggingface.co/minishlab/potion-base-2M/resolve/389b9f64be5aa4ae7a6bc6fe95ef20ce485ae5da/{name}"
    );
    let data = ureq::get(url)
        .config()
        .timeout_global(Some(Duration::from_secs(60)))
        .build()
        .call()?
        .body_mut()
        .with_config()
        .limit(32 * 1024 * 1024)
        .read_to_vec()?;
    ensure!(
        format!("{:x}", Sha256::digest(&data)) == digest,
        "unexpected {name}"
    );
    Ok(data)
}
fn main() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sakina-search");
    let vocab = read(
        "vocab.txt",
        "1394523a67ddd404a825428018c0582a6998bcfa044ecbcbf1f4d71adb94c61c",
    )?;
    let model = read(
        "model.safetensors",
        "f95ffde02ad06f63ae38eb9d400038cd5ccaf8411ec3cb650c6025113f96cbb8",
    )?;
    let offset = 8 + u64::from_le_bytes(model[..8].try_into()?) as usize;
    let header: serde_json::Value = serde_json::from_slice(&model[8..offset])?;
    let info = &header["embeddings"];
    let count = std::str::from_utf8(&vocab)?.lines().count();
    ensure!(
        info["shape"] == serde_json::json!([count, 64])
            && info["dtype"] == "F32"
            && model.len() == offset + count * 256,
        "unexpected embeddings"
    );
    let mut rows = Vec::with_capacity(count * 68);
    for row in model[offset..].as_chunks::<256>().0 {
        let values = row
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b) as f64);
        let peak = values.clone().map(f64::abs).fold(0., f64::max);
        let scale = if peak == 0. { 1. } else { peak / 127. };
        rows.extend((scale as f32).to_le_bytes());
        rows.extend(values.map(|v| (v / scale).round_ties_even() as i8 as u8));
    }
    fs::write(root.join("potion.bin"), rows)?;
    fs::write(root.join("vocab.txt"), vocab)?;
    Ok(())
}
