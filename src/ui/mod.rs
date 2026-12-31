//! The interface: egui layout on top of our own Direct3D renderer.

pub mod aero;
mod appearance;
pub mod app;
pub mod art;
pub mod editor;
pub mod glyphs;
pub mod motion;
pub mod panels;
pub mod preview;
pub mod raster;
pub mod render;
pub mod settings;
pub mod settings_audio;
pub mod settings_keys;
mod settings_stream;
pub mod skin;
pub mod symbols;
pub mod theme;
pub mod themes_page;
pub mod widgets;

#[cfg(test)]
mod tests;
