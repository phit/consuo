use std::collections::HashSet;

use bitvec::prelude::*;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::pattern::{PaletteIndex, Project, StitchCell};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ParkCorner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParkedThread {
    pub x: u32,
    pub y: u32,
    pub corner: ParkCorner,
    pub palette_index: PaletteIndex,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StitchSession {
    pub started_at: DateTime<Utc>,
    pub ended_at: DateTime<Utc>,
    pub stitches_completed: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StitchProgress {
    pub width: u32,
    pub height: u32,
    pub completed_cells: BitVec,
    pub completed_backstitches: HashSet<Uuid>,
    pub parked_threads: Vec<ParkedThread>,
    pub sessions: Vec<StitchSession>,
}

impl StitchProgress {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            completed_cells: bitvec![0; (width * height) as usize],
            completed_backstitches: HashSet::new(),
            parked_threads: Vec::new(),
            sessions: Vec::new(),
        }
    }

    #[inline]
    fn idx(&self, x: u32, y: u32) -> Option<usize> {
        if x < self.width && y < self.height {
            Some((y * self.width + x) as usize)
        } else {
            None
        }
    }

    pub fn is_completed(&self, x: u32, y: u32) -> bool {
        self.idx(x, y)
            .and_then(|i| self.completed_cells.get(i).as_deref().copied())
            .unwrap_or(false)
    }

    pub fn set_completed(&mut self, x: u32, y: u32, completed: bool) {
        if let Some(i) = self.idx(x, y) {
            if i < self.completed_cells.len() {
                self.completed_cells.set(i, completed);
            }
        }
    }

    pub fn toggle_completed(&mut self, x: u32, y: u32) -> bool {
        let next = !self.is_completed(x, y);
        self.set_completed(x, y, next);
        next
    }

    pub fn toggle_backstitch(&mut self, id: Uuid) -> bool {
        if self.completed_backstitches.contains(&id) {
            self.completed_backstitches.remove(&id);
            false
        } else {
            self.completed_backstitches.insert(id);
            true
        }
    }

    pub fn completion_summary(&self, project: &Project) -> (u32, u32) {
        let composite = project.composite_grid();
        let mut total = 0u32;
        let mut done = 0u32;
        for (i, cell) in composite.iter().enumerate() {
            if !cell.is_empty() {
                total += 1;
                if self.completed_cells.get(i).as_deref().copied().unwrap_or(false) {
                    done += 1;
                }
            }
        }
        (done, total)
    }

    pub fn remaining_for_color(&self, project: &Project, palette_index: PaletteIndex) -> u32 {
        let composite = project.composite_grid();
        let mut remaining = 0u32;
        for (i, cell) in composite.iter().enumerate() {
            if *cell == StitchCell::Full(palette_index)
                && !self.completed_cells.get(i).as_deref().copied().unwrap_or(false)
            {
                remaining += 1;
            }
        }
        remaining
    }
}
