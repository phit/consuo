use std::collections::HashMap;
use std::fmt;
use std::sync::OnceLock;

use palette::color_difference::Ciede2000;
use palette::{IntoColor, Lab, Srgb};
use serde::{Deserialize, Serialize};

use crate::stash::Stash;

const EMBEDDED_DMC_JSON: &str = include_str!("../data/dmc_colors.json");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum DmcLine {
    StrandedCotton,
    Variegated,
    LightEffects,
    ColorVariations,
    MetallicPearl,
    Etoile,
}

impl DmcLine {
    pub fn display_name(self) -> &'static str {
        match self {
            DmcLine::StrandedCotton => "DMC Stranded Cotton",
            DmcLine::Variegated => "DMC Variegated",
            DmcLine::LightEffects => "DMC Light Effects",
            DmcLine::ColorVariations => "DMC Color Variations",
            DmcLine::MetallicPearl => "DMC Metallic Pearl",
            DmcLine::Etoile => "DMC Étoile",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            DmcLine::StrandedCotton => "Cotton",
            DmcLine::Variegated => "Variegated",
            DmcLine::LightEffects => "Metallic",
            DmcLine::ColorVariations => "Variations",
            DmcLine::MetallicPearl => "Pearl",
            DmcLine::Etoile => "Étoile",
        }
    }

    pub fn from_color_card_column(col: u8) -> Self {
        match col {
            1..=20 => DmcLine::StrandedCotton,
            21 => DmcLine::Variegated,
            22..=23 => DmcLine::LightEffects,
            24..=25 => DmcLine::ColorVariations,
            26 => DmcLine::MetallicPearl,
            _ => DmcLine::Etoile,
        }
    }

    pub const ALL: [DmcLine; 6] = [
        DmcLine::StrandedCotton,
        DmcLine::Variegated,
        DmcLine::LightEffects,
        DmcLine::ColorVariations,
        DmcLine::MetallicPearl,
        DmcLine::Etoile,
    ];
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ThreadBrand {
    Dmc(DmcLine),
    Custom(String),
}

impl ThreadBrand {
    pub fn dmc_cotton() -> Self {
        ThreadBrand::Dmc(DmcLine::StrandedCotton)
    }

    pub fn is_dmc_cotton(&self) -> bool {
        matches!(self, ThreadBrand::Dmc(DmcLine::StrandedCotton))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ThreadId {
    pub brand: ThreadBrand,
    pub code: String,
}

impl ThreadId {
    pub fn new(brand: ThreadBrand, code: impl Into<String>) -> Self {
        Self {
            brand,
            code: code.into(),
        }
    }

    pub fn dmc(code: impl Into<String>) -> Self {
        Self::new(ThreadBrand::Dmc(DmcLine::StrandedCotton), code)
    }

    pub fn dmc_line(line: DmcLine, code: impl Into<String>) -> Self {
        Self::new(ThreadBrand::Dmc(line), code)
    }

    pub fn storage_key(&self) -> String {
        match &self.brand {
            ThreadBrand::Dmc(line) => format!("dmc:{line:?}:{}", self.code),
            ThreadBrand::Custom(name) => format!("custom:{name}:{}", self.code),
        }
    }

    pub fn parse_storage_key(key: &str) -> Option<Self> {
        let mut parts = key.splitn(3, ':');
        let kind = parts.next()?;
        let sub = parts.next()?;
        let code = parts.next()?;
        let brand = match kind {
            "dmc" => {
                let line = match sub {
                    "StrandedCotton" => DmcLine::StrandedCotton,
                    "Variegated" => DmcLine::Variegated,
                    "LightEffects" => DmcLine::LightEffects,
                    "ColorVariations" => DmcLine::ColorVariations,
                    "MetallicPearl" => DmcLine::MetallicPearl,
                    "Etoile" => DmcLine::Etoile,
                    _ => return None,
                };
                ThreadBrand::Dmc(line)
            }
            "custom" => ThreadBrand::Custom(sub.to_string()),
            _ => return None,
        };
        Some(Self::new(brand, code))
    }
}

impl fmt::Display for ThreadId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.brand {
            ThreadBrand::Dmc(DmcLine::StrandedCotton) => write!(f, "DMC {}", self.code),
            ThreadBrand::Dmc(line) => write!(f, "DMC {} ({})", self.code, line.short_label()),
            ThreadBrand::Custom(brand) => write!(f, "{} {}", brand, self.code),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThreadColor {
    pub id: ThreadId,
    pub name: String,
    pub rgb: [u8; 3],
    pub color_card_column: Option<u8>,
    #[serde(skip)]
    pub lab: [f32; 3],
}

impl ThreadColor {
    pub fn hex(&self) -> String {
        rgb_to_hex(self.rgb)
    }

    pub fn lab_value(&self) -> Lab {
        Lab::new(self.lab[0], self.lab[1], self.lab[2])
    }
}

#[derive(Deserialize)]
struct RawDmcRecord {
    line: DmcLine,
    code: String,
    name: String,
    rgb: [u8; 3],
    color_card_column: u8,
}

pub fn rgb_to_lab(rgb: [u8; 3]) -> Lab {
    let srgb = Srgb::new(
        rgb[0] as f32 / 255.0,
        rgb[1] as f32 / 255.0,
        rgb[2] as f32 / 255.0,
    );
    srgb.into_linear().into_color()
}

pub fn rgb_to_hex(rgb: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2])
}

pub fn parse_hex_rgb(input: &str) -> Option<[u8; 3]> {
    let trimmed = input.trim().trim_start_matches('#');
    if trimmed.len() == 6 {
        let r = u8::from_str_radix(&trimmed[0..2], 16).ok()?;
        let g = u8::from_str_radix(&trimmed[2..4], 16).ok()?;
        let b = u8::from_str_radix(&trimmed[4..6], 16).ok()?;
        Some([r, g, b])
    } else if trimmed.len() == 3 {
        let r = u8::from_str_radix(&trimmed[0..1], 16).ok()? * 17;
        let g = u8::from_str_radix(&trimmed[1..2], 16).ok()? * 17;
        let b = u8::from_str_radix(&trimmed[2..3], 16).ok()? * 17;
        Some([r, g, b])
    } else {
        None
    }
}

pub struct ThreadCatalog {
    colors: Vec<ThreadColor>,
    by_id: HashMap<ThreadId, usize>,
}

static GLOBAL_CATALOG: OnceLock<ThreadCatalog> = OnceLock::new();

impl ThreadCatalog {
    pub fn global() -> &'static Self {
        GLOBAL_CATALOG.get_or_init(Self::load_embedded_dmc)
    }

    pub fn load_embedded_dmc() -> Self {
        let raw: Vec<RawDmcRecord> =
            serde_json::from_str(EMBEDDED_DMC_JSON).expect("embedded dmc_colors.json must be valid");
        let mut colors = Vec::with_capacity(raw.len());
        let mut by_id = HashMap::with_capacity(raw.len());
        for rec in raw {
            let lab = rgb_to_lab(rec.rgb);
            let id = ThreadId::dmc_line(rec.line, rec.code);
            let idx = colors.len();
            by_id.insert(id.clone(), idx);
            colors.push(ThreadColor {
                id,
                name: rec.name,
                rgb: rec.rgb,
                color_card_column: Some(rec.color_card_column),
                lab: [lab.l, lab.a, lab.b],
            });
        }
        Self { colors, by_id }
    }

    pub fn all(&self) -> &[ThreadColor] {
        &self.colors
    }

    pub fn len(&self) -> usize {
        self.colors.len()
    }

    pub fn is_empty(&self) -> bool {
        self.colors.is_empty()
    }

    pub fn get(&self, id: &ThreadId) -> Option<&ThreadColor> {
        self.by_id.get(id).map(|&idx| &self.colors[idx])
    }

    pub fn find_dmc_cotton(&self, code: &str) -> Option<&ThreadColor> {
        self.get(&ThreadId::dmc(code))
    }

    pub fn search(&self, query: &str, line_filter: Option<DmcLine>) -> Vec<&ThreadColor> {
        let q = query.trim().to_lowercase();
        self.colors
            .iter()
            .filter(|c| {
                if let Some(line) = line_filter {
                    if c.id.brand != ThreadBrand::Dmc(line) {
                        return false;
                    }
                }
                if q.is_empty() {
                    return true;
                }
                c.id.code.to_lowercase().contains(&q) || c.name.to_lowercase().contains(&q)
            })
            .collect()
    }
}

pub enum MatchFilter<'a> {
    /// All threads in the catalog (including specialty lines).
    AllCatalog,
    /// Only standard DMC Stranded Cotton (recommended default for pixel-art matching).
    StrandedCottonOnly,
    /// Only threads currently owned in the user's stash (optionally cotton-only).
    OwnedOnly {
        stash: &'a Stash,
        cotton_only: bool,
    },
    /// Restrict matching to a specific list of thread IDs (e.g., current project palette).
    RestrictedPalette(&'a [ThreadId]),
}

#[derive(Debug, Clone)]
pub struct ColorMatch<'a> {
    pub thread: &'a ThreadColor,
    pub delta_e: f32,
}

pub struct ColorMatcher<'a> {
    catalog: &'a ThreadCatalog,
}

impl<'a> ColorMatcher<'a> {
    pub fn new(catalog: &'a ThreadCatalog) -> Self {
        Self { catalog }
    }

    pub fn global() -> ColorMatcher<'static> {
        ColorMatcher::new(ThreadCatalog::global())
    }

    pub fn nearest(&self, rgb: [u8; 3], filter: MatchFilter<'_>, top_k: usize) -> Vec<ColorMatch<'a>> {
        if top_k == 0 {
            return Vec::new();
        }
        let target_lab = rgb_to_lab(rgb);
        let mut scored: Vec<ColorMatch<'a>> = self
            .catalog
            .all()
            .iter()
            .filter(|c| match &filter {
                MatchFilter::AllCatalog => true,
                MatchFilter::StrandedCottonOnly => c.id.brand.is_dmc_cotton(),
                MatchFilter::OwnedOnly { stash, cotton_only } => {
                    (!*cotton_only || c.id.brand.is_dmc_cotton()) && stash.is_owned(&c.id)
                }
                MatchFilter::RestrictedPalette(ids) => ids.contains(&c.id),
            })
            .map(|c| {
                let de = target_lab.difference(c.lab_value());
                ColorMatch {
                    thread: c,
                    delta_e: de,
                }
            })
            .collect();

        scored.sort_by(|a, b| {
            a.delta_e
                .partial_cmp(&b.delta_e)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        scored.truncate(top_k);
        scored
    }

    pub fn best(&self, rgb: [u8; 3], filter: MatchFilter<'_>) -> Option<ColorMatch<'a>> {
        self.nearest(rgb, filter, 1).into_iter().next()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_dmc_catalog_has_all_610_threads() {
        let catalog = ThreadCatalog::global();
        assert_eq!(catalog.len(), 610);
        // Verify Blanc and Ecru exist separately in Cotton and Etoile
        let cotton_blanc = catalog.get(&ThreadId::dmc_line(DmcLine::StrandedCotton, "Blanc"));
        let etoile_blanc = catalog.get(&ThreadId::dmc_line(DmcLine::Etoile, "Blanc"));
        assert!(cotton_blanc.is_some());
        assert!(etoile_blanc.is_some());
        assert_ne!(cotton_blanc.unwrap().id, etoile_blanc.unwrap().id);
        assert!(catalog.find_dmc_cotton("310").is_some());
    }

    #[test]
    fn ciede2000_exact_match_is_zero() {
        let catalog = ThreadCatalog::global();
        let black = catalog.find_dmc_cotton("310").unwrap();
        let matcher = ColorMatcher::new(catalog);
        let best = matcher
            .best(black.rgb, MatchFilter::StrandedCottonOnly)
            .unwrap();
        assert_eq!(best.thread.id.code, "310");
        assert!(best.delta_e < 0.001);
    }

    #[test]
    fn hex_parsing_round_trip() {
        assert_eq!(parse_hex_rgb("#FF8800"), Some([255, 136, 0]));
        assert_eq!(parse_hex_rgb("0f8"), Some([0, 255, 136]));
        assert_eq!(rgb_to_hex([255, 136, 0]), "#FF8800");
    }
}
