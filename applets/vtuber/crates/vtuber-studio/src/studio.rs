use super::AvatarFrame;
use anyhow::{Context, Result, ensure};
use std::io::Cursor;

#[cfg(target_arch = "wasm32")]
mod aha;
#[cfg(target_arch = "wasm32")]
pub(crate) mod avatar_controls;
mod cubism;
#[cfg(target_arch = "wasm32")]
mod live;
mod model;
#[cfg(test)]
mod model_tests;
#[cfg(target_arch = "wasm32")]
mod render;
#[cfg(target_arch = "wasm32")]
mod runtime;
#[cfg(target_arch = "wasm32")]
pub(crate) use runtime::Studio;
mod skeleton;
#[cfg(test)]
mod tests;

const MIB: usize = 1024 * 1024;
const MAX_FILE: usize = 128 * MIB;
const DECODED: u64 = 256 * MIB as u64;

// Charge the larger of the native decoded image and the RGBA upload, before decoding.
fn texture_budget(bytes: &[u8], remaining: &mut u64, max_dim: u32) -> Result<()> {
    use image::ImageDecoder;
    let decoder = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()?
        .into_decoder()?;
    let (w, h) = decoder.dimensions();
    ensure!(
        w.min(h) > 0 && w.max(h) <= max_dim.min(8192),
        "Texture dimensions exceed device limits"
    );
    let size = decoder.total_bytes().max(u64::from(w) * u64::from(h) * 4);
    *remaining =
        crate::policy::debit(*remaining, size).context("Decoded textures exceed 256 MiB")?;
    Ok(())
}
