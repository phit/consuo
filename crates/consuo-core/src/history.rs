use chrono::Utc;
use uuid::Uuid;

use crate::pattern::{Backstitch, PaletteIndex, Project, StitchCell};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellDelta {
    pub x: u32,
    pub y: u32,
    pub before: StitchCell,
    pub after: StitchCell,
}

#[derive(Debug, Clone)]
pub enum EditCommand {
    PaintCells {
        layer_index: usize,
        deltas: Vec<CellDelta>,
        /// Optional stroke ID so dragging with Pencil/Eraser coalesces into one undo step.
        stroke_id: Option<u64>,
    },
    AddBackstitch {
        layer_index: usize,
        backstitch: Backstitch,
    },
    RemoveBackstitch {
        layer_index: usize,
        backstitch: Backstitch,
    },
    ReplacePaletteColor {
        from: PaletteIndex,
        to: PaletteIndex,
        cell_deltas: Vec<(usize, CellDelta)>,
        backstitch_ids: Vec<(usize, Uuid)>,
    },
}

impl EditCommand {
    pub fn apply(&self, project: &mut Project) {
        match self {
            EditCommand::PaintCells {
                layer_index,
                deltas,
                ..
            } => {
                if let Some(layer) = project.layers.get_mut(*layer_index) {
                    for d in deltas {
                        if d.x < project.width && d.y < project.height {
                            let idx = (d.y * project.width + d.x) as usize;
                            layer.cells[idx] = d.after;
                        }
                    }
                }
            }
            EditCommand::AddBackstitch {
                layer_index,
                backstitch,
            } => {
                if let Some(layer) = project.layers.get_mut(*layer_index) {
                    if !layer.backstitches.iter().any(|b| b.id == backstitch.id) {
                        layer.backstitches.push(backstitch.clone());
                    }
                }
            }
            EditCommand::RemoveBackstitch {
                layer_index,
                backstitch,
            } => {
                if let Some(layer) = project.layers.get_mut(*layer_index) {
                    layer.backstitches.retain(|b| b.id != backstitch.id);
                }
            }
            EditCommand::ReplacePaletteColor {
                to,
                cell_deltas,
                backstitch_ids,
                ..
            } => {
                for (layer_idx, d) in cell_deltas {
                    if let Some(layer) = project.layers.get_mut(*layer_idx) {
                        let idx = (d.y * project.width + d.x) as usize;
                        layer.cells[idx] = d.after;
                    }
                }
                for (layer_idx, bs_id) in backstitch_ids {
                    if let Some(layer) = project.layers.get_mut(*layer_idx) {
                        if let Some(bs) = layer.backstitches.iter_mut().find(|b| b.id == *bs_id) {
                            bs.palette_index = *to;
                        }
                    }
                }
            }
        }
        project.updated_at = Utc::now();
    }

    pub fn undo(&self, project: &mut Project) {
        match self {
            EditCommand::PaintCells {
                layer_index,
                deltas,
                ..
            } => {
                if let Some(layer) = project.layers.get_mut(*layer_index) {
                    for d in deltas.iter().rev() {
                        if d.x < project.width && d.y < project.height {
                            let idx = (d.y * project.width + d.x) as usize;
                            layer.cells[idx] = d.before;
                        }
                    }
                }
            }
            EditCommand::AddBackstitch {
                layer_index,
                backstitch,
            } => {
                if let Some(layer) = project.layers.get_mut(*layer_index) {
                    layer.backstitches.retain(|b| b.id != backstitch.id);
                }
            }
            EditCommand::RemoveBackstitch {
                layer_index,
                backstitch,
            } => {
                if let Some(layer) = project.layers.get_mut(*layer_index) {
                    if !layer.backstitches.iter().any(|b| b.id == backstitch.id) {
                        layer.backstitches.push(backstitch.clone());
                    }
                }
            }
            EditCommand::ReplacePaletteColor {
                from,
                cell_deltas,
                backstitch_ids,
                ..
            } => {
                for (layer_idx, d) in cell_deltas.iter().rev() {
                    if let Some(layer) = project.layers.get_mut(*layer_idx) {
                        let idx = (d.y * project.width + d.x) as usize;
                        layer.cells[idx] = d.before;
                    }
                }
                for (layer_idx, bs_id) in backstitch_ids {
                    if let Some(layer) = project.layers.get_mut(*layer_idx) {
                        if let Some(bs) = layer.backstitches.iter_mut().find(|b| b.id == *bs_id) {
                            bs.palette_index = *from;
                        }
                    }
                }
            }
        }
        project.updated_at = Utc::now();
    }
}

#[derive(Debug, Default)]
pub struct CommandHistory {
    undo_stack: Vec<EditCommand>,
    redo_stack: Vec<EditCommand>,
    max_entries: usize,
}

impl CommandHistory {
    pub fn new(max_entries: usize) -> Self {
        Self {
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            max_entries: max_entries.max(16),
        }
    }

    pub fn execute(&mut self, project: &mut Project, cmd: EditCommand) {
        cmd.apply(project);
        self.redo_stack.clear();

        // Coalesce consecutive PaintCells sharing the same stroke_id on the same layer.
        if let (
            Some(EditCommand::PaintCells {
                layer_index: prev_layer,
                deltas: prev_deltas,
                stroke_id: Some(prev_sid),
            }),
            EditCommand::PaintCells {
                layer_index: new_layer,
                deltas: new_deltas,
                stroke_id: Some(new_sid),
            },
        ) = (self.undo_stack.last_mut(), &cmd)
        {
            if *prev_layer == *new_layer && *prev_sid == *new_sid {
                prev_deltas.extend_from_slice(new_deltas);
                return;
            }
        }

        self.undo_stack.push(cmd);
        if self.undo_stack.len() > self.max_entries {
            self.undo_stack.remove(0);
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo(&mut self, project: &mut Project) -> bool {
        if let Some(cmd) = self.undo_stack.pop() {
            cmd.undo(project);
            self.redo_stack.push(cmd);
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self, project: &mut Project) -> bool {
        if let Some(cmd) = self.redo_stack.pop() {
            cmd.apply(project);
            self.undo_stack.push(cmd);
            true
        } else {
            false
        }
    }

    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::thread::ThreadId;

    #[test]
    fn undo_redo_with_stroke_coalescing() {
        let mut project = Project::new("History", 8, 8);
        let c1 = project.ensure_palette_thread(ThreadId::dmc("310"));
        let mut history = CommandHistory::new(100);

        history.execute(
            &mut project,
            EditCommand::PaintCells {
                layer_index: 0,
                deltas: vec![CellDelta {
                    x: 1,
                    y: 1,
                    before: StitchCell::Empty,
                    after: StitchCell::Full(c1),
                }],
                stroke_id: Some(42),
            },
        );
        history.execute(
            &mut project,
            EditCommand::PaintCells {
                layer_index: 0,
                deltas: vec![CellDelta {
                    x: 2,
                    y: 1,
                    before: StitchCell::Empty,
                    after: StitchCell::Full(c1),
                }],
                stroke_id: Some(42),
            },
        );

        assert_eq!(project.composite_cell(1, 1), StitchCell::Full(c1));
        assert_eq!(project.composite_cell(2, 1), StitchCell::Full(c1));

        // Single undo reverts both cells because they share stroke_id 42
        assert!(history.undo(&mut project));
        assert_eq!(project.composite_cell(1, 1), StitchCell::Empty);
        assert_eq!(project.composite_cell(2, 1), StitchCell::Empty);
        assert!(!history.can_undo());

        assert!(history.redo(&mut project));
        assert_eq!(project.composite_cell(2, 1), StitchCell::Full(c1));
    }
}
