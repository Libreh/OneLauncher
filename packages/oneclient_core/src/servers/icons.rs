use std::path::{Path, PathBuf};

use image::{GenericImageView, RgbaImage};
use interfrost::api::minecraft::DownloadType;
use oneclient_common::paths;

use super::ICON_FILE;
use super::install::{download, version_info};
use crate::state::LauncherState;
use crate::{LauncherError, LauncherResult};

const TEXTURES: &str = "assets/minecraft/textures/";
const ICON_EDGE: u32 = 64;

// Plains colors, the textures are gray and the game tints them per biome
const GRASS: [u8; 3] = [0x91, 0xbd, 0x59];
const FOLIAGE: [u8; 3] = [0x77, 0xab, 0x2f];
const SPRUCE: [u8; 3] = [0x61, 0x99, 0x61];
const BIRCH: [u8; 3] = [0x80, 0xa7, 0x55];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TextureKind {
    Item,
    Block,
}

#[derive(Clone, Debug, PartialEq)]
pub struct IconTexture {
    pub name: String,
    pub kind: TextureKind,
    pub png: Vec<u8>,
}

pub async fn icon_textures(
    state: &LauncherState,
    mc_version: &str,
) -> LauncherResult<Vec<IconTexture>> {
    for jar in installed_jars(mc_version).await {
        match read_textures(&jar).await {
            Ok(found) if !found.is_empty() => return Ok(found),
            Ok(_) => {}
            Err(err) => tracing::debug!(%err, jar = %jar.display(), "could not read textures"),
        }
    }

    let info = version_info(state, mc_version).await?;
    let client = info.downloads.get(&DownloadType::Client).ok_or_else(|| {
        LauncherError::Server(format!("Mojang has no client download for {mc_version}"))
    })?;
    // Same path the game installs to, so launching this version later reuses it
    let jar = paths::versions_dir()?
        .join(&info.id)
        .join(format!("{}.jar", info.id));
    download(state, &client.url, &jar, Some(&client.sha1)).await?;
    read_textures(&jar).await
}

// Nearest keeps the pixel art sharp at 4x
pub async fn set_icon_texture(dir: &Path, png: Vec<u8>) -> LauncherResult<()> {
    let target = dir.join(ICON_FILE);
    tokio::task::spawn_blocking(move || {
        image::load_from_memory(&png)
            .and_then(|img| {
                img.resize_exact(ICON_EDGE, ICON_EDGE, image::imageops::FilterType::Nearest)
                    .save_with_format(&target, image::ImageFormat::Png)
            })
            .map_err(|e| LauncherError::Server(e.to_string()))
    })
    .await
    .map_err(|e| LauncherError::Server(e.to_string()))?
}

// Loader installs keep the vanilla client jar under their own name, so those count too
async fn installed_jars(mc_version: &str) -> Vec<PathBuf> {
    let Ok(versions) = paths::versions_dir() else {
        return Vec::new();
    };
    let mut names = vec![mc_version.to_string()];
    if let Ok(mut dir) = tokio::fs::read_dir(&versions).await {
        let prefix = format!("{mc_version}-");
        while let Ok(Some(entry)) = dir.next_entry().await {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with(&prefix) {
                names.push(name);
            }
        }
    }
    names
        .into_iter()
        .map(|name| versions.join(&name).join(format!("{name}.jar")))
        .filter(|jar| jar.is_file())
        .collect()
}

async fn read_textures(jar: &Path) -> LauncherResult<Vec<IconTexture>> {
    let entries = polyio::read_zip_file_entries(jar, |path| texture_name(path).is_some()).await?;
    tokio::task::spawn_blocking(move || {
        let mut found: Vec<IconTexture> = entries
            .into_iter()
            .filter_map(|(path, bytes)| {
                let (kind, name) = texture_name(&path)?;
                let png = prepare(kind, name, &bytes)?;
                Some(IconTexture {
                    name: name.to_string(),
                    kind,
                    png,
                })
            })
            .collect();
        found.sort_by(|a, b| a.kind.cmp(&b.kind).then_with(|| a.name.cmp(&b.name)));
        found
    })
    .await
    .map_err(|e| LauncherError::Server(e.to_string()))
}

// Pre-1.13 jars use the plural folder names
fn texture_name(path: &str) -> Option<(TextureKind, &str)> {
    let (folder, file) = path.strip_prefix(TEXTURES)?.split_once('/')?;
    let kind = match folder {
        "item" | "items" => TextureKind::Item,
        "block" | "blocks" => TextureKind::Block,
        _ => return None,
    };
    let name = file.strip_suffix(".png")?;
    let skipped = name.contains('/')
        || name.ends_with("_overlay")
        || name.starts_with("destroy_stage")
        || name.starts_with("debug");
    (!skipped).then_some((kind, name))
}

// Animated strips keep their first frame, and non-square or fully clear textures are dropped
fn prepare(kind: TextureKind, name: &str, bytes: &[u8]) -> Option<Vec<u8>> {
    let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Png).ok()?;
    let (w, h) = img.dimensions();
    if w == 0 || h % w != 0 {
        return None;
    }
    let tint = (kind == TextureKind::Block).then(|| tint(name)).flatten();
    if h == w && tint.is_none() {
        let visible = img.to_rgba8().pixels().any(|p| p.0[3] > 0);
        return visible.then(|| bytes.to_vec());
    }

    let mut frame: RgbaImage = img.crop_imm(0, 0, w, w).into_rgba8();
    if !frame.pixels().any(|p| p.0[3] > 0) {
        return None;
    }
    if let Some(tint) = tint {
        for pixel in frame.pixels_mut() {
            for (channel, t) in pixel.0.iter_mut().zip(tint) {
                *channel = (u16::from(*channel) * u16::from(t) / 255) as u8;
            }
        }
    }
    let mut out = Vec::new();
    frame
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .ok()?;
    Some(out)
}

fn tint(name: &str) -> Option<[u8; 3]> {
    match name {
        "spruce_leaves" | "leaves_spruce" => Some(SPRUCE),
        "birch_leaves" | "leaves_birch" => Some(BIRCH),
        "oak_leaves" | "jungle_leaves" | "acacia_leaves" | "dark_oak_leaves"
        | "mangrove_leaves" | "vine" | "leaves_oak" | "leaves_jungle" | "leaves_acacia"
        | "leaves_big_oak" => Some(FOLIAGE),
        "grass_block_top"
        | "grass_top"
        | "grass"
        | "short_grass"
        | "tallgrass"
        | "fern"
        | "tall_grass_top"
        | "tall_grass_bottom"
        | "large_fern_top"
        | "large_fern_bottom"
        | "double_plant_grass_top"
        | "double_plant_grass_bottom"
        | "double_plant_fern_top"
        | "double_plant_fern_bottom"
        | "sugar_cane"
        | "reeds" => Some(GRASS),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_flat_item_and_block_textures() {
        assert_eq!(
            texture_name("assets/minecraft/textures/item/diamond.png"),
            Some((TextureKind::Item, "diamond"))
        );
        assert_eq!(
            texture_name("assets/minecraft/textures/blocks/stone.png"),
            Some((TextureKind::Block, "stone"))
        );
        assert_eq!(
            texture_name("assets/minecraft/textures/block/stone.png.mcmeta"),
            None
        );
        assert_eq!(
            texture_name("assets/minecraft/textures/entity/pig.png"),
            None
        );
        assert_eq!(
            texture_name("assets/minecraft/textures/item/trims/x.png"),
            None
        );
        assert_eq!(
            texture_name("assets/minecraft/textures/block/destroy_stage_0.png"),
            None
        );
        assert_eq!(
            texture_name("assets/minecraft/textures/block/grass_block_side_overlay.png"),
            None
        );
    }

    fn png(img: RgbaImage) -> Vec<u8> {
        let mut out = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
            .unwrap();
        out
    }

    #[test]
    fn animated_strips_keep_their_first_frame() {
        let strip = RgbaImage::from_pixel(16, 48, image::Rgba([255, 0, 0, 255]));
        let out = prepare(TextureKind::Block, "magma", &png(strip)).unwrap();
        let frame = image::load_from_memory(&out).unwrap();
        assert_eq!(frame.dimensions(), (16, 16));
    }

    #[test]
    fn skips_odd_shapes_and_empty_textures() {
        let wide = RgbaImage::from_pixel(32, 16, image::Rgba([255, 0, 0, 255]));
        assert!(prepare(TextureKind::Item, "wide", &png(wide)).is_none());
        let clear = RgbaImage::from_pixel(16, 16, image::Rgba([0, 0, 0, 0]));
        assert!(prepare(TextureKind::Item, "clear", &png(clear)).is_none());
    }

    #[test]
    fn grass_gets_tinted() {
        let gray = RgbaImage::from_pixel(16, 16, image::Rgba([255, 255, 255, 255]));
        let out = prepare(TextureKind::Block, "grass_block_top", &png(gray)).unwrap();
        let pixel = image::load_from_memory(&out)
            .unwrap()
            .to_rgba8()
            .get_pixel(0, 0)
            .0;
        assert_eq!(pixel, [GRASS[0], GRASS[1], GRASS[2], 255]);
    }
}
