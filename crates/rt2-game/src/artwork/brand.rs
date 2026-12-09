//! Company logos and chairman portraits (docs/formats/sprite-catalog.md section 9):
//! `brlogo00..40.imb` (the 41 railroad logos, 1 record each), `bigp00..40.imb` (large
//! portraits) and `brplyr00..40.imb` (156x179 oval portraits). Loaded into the skin next to the
//! other UI art; `None` entries when the install lacks the bank.

use rt2_render::assets::{GameAssets, LoadedBank};
use rt2_ui::{SkinBuilder, SpriteId};

use super::{record, to_skin_image};

/// Number of logos and portraits (`00..40`).
pub const BRAND_COUNT: usize = 41;

/// The sprites of one family, indexed by the company's logo byte (`+0x2b`).
#[derive(Clone, Debug, Default)]
pub struct BrandArt {
    pub logos: Vec<Option<SpriteId>>,
    pub portraits: Vec<Option<SpriteId>>,
    /// `clogom14.imb` (41 records of about 34 x 35; global `0x567ac4`): the stock view's logos.
    pub small_logos: Vec<Option<SpriteId>>,
    /// `port_14.imb` (41 records of 28 x 33; global `0x567a50`): the stock view's portraits,
    /// record 0 the silhouette of Other Investors.
    pub small_portraits: Vec<Option<SpriteId>>,
    /// `port_56.imb` (global `0x567a4c`) with each record's size: the stock list's portrait of
    /// the player whose holdings it shows.
    pub big_portraits: Vec<Option<(SpriteId, [f32; 2])>>,
}

/// Palette slot of a bank's normal colours (slot 16 of the 35 slots).
const NORMAL_SLOT: usize = 16;

/// The records of one bank holding a whole family, in their normal colours.
fn bank_family(assets: &GameAssets, b: &mut SkinBuilder, bank: &str) -> Vec<Option<SpriteId>> {
    let Some(lb) = LoadedBank::open(assets, bank) else {
        return vec![None; BRAND_COUNT];
    };
    (0..BRAND_COUNT)
        .map(|i| {
            lb.image_in_slot(i, 0, 0, NORMAL_SLOT)
                .map(|img| b.add(to_skin_image(&img, 1)))
        })
        .collect()
}

/// As [`bank_family`], with each image's size in pixels.
fn bank_family_sized(
    assets: &GameAssets,
    b: &mut SkinBuilder,
    bank: &str,
) -> Vec<Option<(SpriteId, [f32; 2])>> {
    let Some(lb) = LoadedBank::open(assets, bank) else {
        return vec![None; BRAND_COUNT];
    };
    (0..BRAND_COUNT)
        .map(|i| {
            lb.image_in_slot(i, 0, 0, NORMAL_SLOT).map(|img| {
                let size = [img.width as f32, img.height as f32];
                (b.add(to_skin_image(&img, 1)), size)
            })
        })
        .collect()
}

fn family(assets: &GameAssets, b: &mut SkinBuilder, prefix: &str) -> Vec<Option<SpriteId>> {
    (0..BRAND_COUNT)
        .map(|i| {
            record(assets, &format!("{prefix}{i:02}.imb"), 0)
                .map(|img| b.add(to_skin_image(&img, 1)))
        })
        .collect()
}

pub(super) fn load(assets: &GameAssets, b: &mut SkinBuilder) -> BrandArt {
    BrandArt {
        logos: family(assets, b, "brlogo"),
        portraits: family(assets, b, "brplyr"),
        small_logos: bank_family(assets, b, "clogom14.imb"),
        small_portraits: bank_family(assets, b, "port_14.imb"),
        big_portraits: bank_family_sized(assets, b, "port_56.imb"),
    }
}
