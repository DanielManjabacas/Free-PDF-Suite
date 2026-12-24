//! In place of `device` on systems where printing is not possible yet.

use std::convert::Infallible;

use engine::PageImage;

use crate::Job;
use crate::layout::{Paper, Placement};

pub struct Device(Infallible);

pub fn choose(_: &str, _: usize) -> Result<Option<Job>, String> {
    Ok(None)
}

impl Device {
    pub fn paper(&self) -> Paper {
        match self.0 {}
    }

    pub fn print_page(&mut self, _: PageImage, _: Placement) -> Result<(), String> {
        match self.0 {}
    }

    pub fn finish(self) -> Result<(), String> {
        match self.0 {}
    }
}
