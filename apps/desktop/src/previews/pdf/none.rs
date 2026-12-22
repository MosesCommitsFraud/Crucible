//! No system draws PDFs here, so other programs have to open them.

use std::path::Path;

use super::Drawn;

pub const DRAWS: bool = false;

pub struct Document;

impl Document {
    pub fn open(_: &Path) -> Option<Self> {
        None
    }

    pub fn sizes(&self, _: usize) -> Vec<[f32; 2]> {
        Vec::new()
    }

    pub fn draw(&self, _: usize, _: u32) -> Option<Drawn> {
        None
    }
}
