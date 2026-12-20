use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::estimator::ProjectEstimate;
use crate::pattern::Project;
use crate::thread::ThreadId;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StashEntry {
    pub thread_id: ThreadId,
    pub full_skeins: u32,
    pub has_partial: bool,
    pub bobbin_label: String,
    pub location: String,
    pub notes: String,
}

impl StashEntry {
    pub fn new(thread_id: ThreadId, full_skeins: u32) -> Self {
        Self {
            thread_id,
            full_skeins,
            has_partial: false,
            bobbin_label: String::new(),
            location: String::new(),
            notes: String::new(),
        }
    }

    pub fn is_owned(&self) -> bool {
        self.full_skeins > 0 || self.has_partial
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Stash {
    pub entries: HashMap<ThreadId, StashEntry>,
}

impl Stash {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, id: &ThreadId) -> Option<&StashEntry> {
        self.entries.get(id)
    }

    pub fn is_owned(&self, id: &ThreadId) -> bool {
        self.entries.get(id).map_or(false, StashEntry::is_owned)
    }

    pub fn full_skeins(&self, id: &ThreadId) -> u32 {
        self.entries.get(id).map_or(0, |e| e.full_skeins)
    }

    pub fn set_entry(&mut self, entry: StashEntry) {
        self.entries.insert(entry.thread_id.clone(), entry);
    }

    pub fn adjust_skeins(&mut self, id: &ThreadId, delta: i32) {
        let entry = self
            .entries
            .entry(id.clone())
            .or_insert_with(|| StashEntry::new(id.clone(), 0));
        let next = (entry.full_skeins as i64 + delta as i64).max(0) as u32;
        entry.full_skeins = next;
    }

    pub fn owned_count(&self) -> usize {
        self.entries.values().filter(|e| e.is_owned()).count()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StockStatus {
    Owned,
    Low,
    Missing,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShoppingItem {
    pub thread_id: ThreadId,
    pub needed_skeins: u32,
    pub owned_skeins: u32,
    pub has_partial: bool,
    pub to_buy_skeins: u32,
    pub status: StockStatus,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ShoppingList {
    pub items: Vec<ShoppingItem>,
}

impl ShoppingList {
    pub fn from_projects(projects: &[&Project], stash: &Stash) -> Self {
        let mut needed_map: HashMap<ThreadId, u32> = HashMap::new();
        for project in projects {
            let est = ProjectEstimate::compute(project);
            for color in est.per_color {
                if color.skeins_needed > 0 {
                    *needed_map.entry(color.thread_id).or_insert(0) += color.skeins_needed;
                }
            }
        }

        let mut items: Vec<ShoppingItem> = needed_map
            .into_iter()
            .map(|(thread_id, needed_skeins)| {
                let entry = stash.get(&thread_id);
                let owned_skeins = entry.map_or(0, |e| e.full_skeins);
                let has_partial = entry.map_or(false, |e| e.has_partial);
                let to_buy_skeins = needed_skeins.saturating_sub(owned_skeins);
                let status = if owned_skeins >= needed_skeins {
                    StockStatus::Owned
                } else if owned_skeins > 0 || has_partial {
                    StockStatus::Low
                } else {
                    StockStatus::Missing
                };
                ShoppingItem {
                    thread_id,
                    needed_skeins,
                    owned_skeins,
                    has_partial,
                    to_buy_skeins,
                    status,
                }
            })
            .collect();

        items.sort_by(|a, b| a.thread_id.cmp(&b.thread_id));
        Self { items }
    }

    pub fn missing_or_low(&self) -> Vec<&ShoppingItem> {
        self.items
            .iter()
            .filter(|i| i.status != StockStatus::Owned)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pattern::StitchCell;

    #[test]
    fn shopping_list_diffs_project_against_stash() {
        let mut project = Project::new("Shop", 10, 10);
        let c1 = project.ensure_palette_thread(ThreadId::dmc("310"));
        let c2 = project.ensure_palette_thread(ThreadId::dmc("666"));
        project.layers[0].cells[0] = StitchCell::Full(c1);
        project.layers[0].cells[1] = StitchCell::Full(c2);

        let mut stash = Stash::new();
        stash.set_entry(StashEntry::new(ThreadId::dmc("310"), 2));

        let list = ShoppingList::from_projects(&[&project], &stash);
        assert_eq!(list.items.len(), 2);
        let missing = list.missing_or_low();
        assert_eq!(missing.len(), 1);
        assert_eq!(missing[0].thread_id, ThreadId::dmc("666"));
        assert_eq!(missing[0].to_buy_skeins, 1);
    }
}
