use serde::{Deserialize, Serialize};

use crate::pattern::{PaletteIndex, Project, StitchCell};
use crate::thread::ThreadId;

/// Standard DMC 6-strand skein length: 8.0 meters = 48.0 meters of single-strand thread.
pub const STANDARD_SKEIN_SINGLE_STRAND_CM: f32 = 4800.0;
const CM_PER_INCH: f32 = 2.54;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FabricDimensions {
    pub finished_width_in: f32,
    pub finished_height_in: f32,
    pub finished_width_cm: f32,
    pub finished_height_cm: f32,
    pub cut_width_in: f32,
    pub cut_height_in: f32,
    pub cut_width_cm: f32,
    pub cut_height_cm: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColorEstimate {
    pub palette_index: PaletteIndex,
    pub thread_id: ThreadId,
    pub full_stitches: u32,
    pub backstitch_cells: f32,
    pub estimated_single_strand_cm: f32,
    pub skeins_needed: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectEstimate {
    pub fabric: FabricDimensions,
    pub total_full_stitches: u32,
    pub total_backstitch_segments: usize,
    pub per_color: Vec<ColorEstimate>,
}

impl ProjectEstimate {
    pub fn compute(project: &Project) -> Self {
        let spi = project.fabric.stitches_per_inch().max(1.0);
        let finished_w_in = project.width as f32 / spi;
        let finished_h_in = project.height as f32 / spi;
        let margin = project.fabric.margin_inches.max(0.0);
        let cut_w_in = finished_w_in + 2.0 * margin;
        let cut_h_in = finished_h_in + 2.0 * margin;

        let fabric = FabricDimensions {
            finished_width_in: finished_w_in,
            finished_height_in: finished_h_in,
            finished_width_cm: finished_w_in * CM_PER_INCH,
            finished_height_cm: finished_h_in * CM_PER_INCH,
            cut_width_in: cut_w_in,
            cut_height_in: cut_h_in,
            cut_width_cm: cut_w_in * CM_PER_INCH,
            cut_height_cm: cut_h_in * CM_PER_INCH,
        };

        let mut full_counts = vec![0u32; project.palette.len()];
        let mut bs_lengths = vec![0.0f32; project.palette.len()];

        let composite = project.composite_grid();
        let mut total_full_stitches = 0u32;
        for cell in composite {
            if let StitchCell::Full(idx) = cell {
                if let Some(count) = full_counts.get_mut(idx as usize) {
                    *count += 1;
                    total_full_stitches += 1;
                }
            }
        }

        let visible_bs = project.visible_backstitches();
        let total_backstitch_segments = visible_bs.len();
        for bs in visible_bs {
            if let Some(len) = bs_lengths.get_mut(bs.palette_index as usize) {
                *len += bs.length_in_cells();
            }
        }

        // Physical stitch size in cm.
        let cell_cm = CM_PER_INCH / spi;
        // One full cross stitch uses ~2*sqrt(2) front + 2 back = ~4.83 cell lengths per strand,
        // multiplied by 1.25 for start/stop tails & travel.
        let full_factor = 4.83 * 1.25;
        // Backstitch uses ~2.0 cell lengths (front + back) * 1.25 waste factor.
        let bs_factor = 2.0 * 1.25;

        let mut per_color = Vec::with_capacity(project.palette.len());
        for (idx, entry) in project.palette.iter().enumerate() {
            let full = full_counts[idx];
            let bs_cells = bs_lengths[idx];
            let cm_full = (full as f32) * cell_cm * full_factor * (entry.full_strands.max(1) as f32);
            let cm_bs = bs_cells * cell_cm * bs_factor * (entry.backstitch_strands.max(1) as f32);
            let total_cm = cm_full + cm_bs;
            let skeins_needed = if total_cm <= 0.0 {
                0
            } else {
                (total_cm / STANDARD_SKEIN_SINGLE_STRAND_CM).ceil() as u32
            };
            per_color.push(ColorEstimate {
                palette_index: idx as PaletteIndex,
                thread_id: entry.thread_id.clone(),
                full_stitches: full,
                backstitch_cells: bs_cells,
                estimated_single_strand_cm: total_cm,
                skeins_needed,
            });
        }

        Self {
            fabric,
            total_full_stitches,
            total_backstitch_segments,
            per_color,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::thread::ThreadId;

    #[test]
    fn fabric_dimensions_and_skein_estimation() {
        let mut project = Project::new("Sampler", 140, 140);
        project.fabric.count = 14;
        project.fabric.margin_inches = 3.0;
        let c1 = project.ensure_palette_thread(ThreadId::dmc("310"));
        for cell in project.layers[0].cells.iter_mut().take(1800) {
            *cell = StitchCell::Full(c1);
        }

        let est = ProjectEstimate::compute(&project);
        assert!((est.fabric.finished_width_in - 10.0).abs() < 1e-4);
        assert!((est.fabric.cut_width_in - 16.0).abs() < 1e-4);
        assert_eq!(est.total_full_stitches, 1800);
        // On 14ct with 2 strands, ~1800 stitches is right around 1 skein (~39.5m single-strand)
        assert_eq!(est.per_color[0].skeins_needed, 1);
    }
}
