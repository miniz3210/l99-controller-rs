//! l99-plugin library: helpers shared by the executables of this package.
//!
//! * `sbtools`: the firmware tools `sbprobe` and `sbpatch`.
//! * `designer_render`: how the plugin's Designer draws its previews (inside the plugin, no Python).
//! * `designer_extra`: the HTTP routes of the Designer's Firmware and Live tabs.
//! * `firmware_build`: building an OFFLINE screen image with the status bar of a skin (library form of `sbpatch`).
//! * `live`, `live_config`, `live_protocol`, `live_stats`, `live_weather`, `live_hid`: live data for the keyboard's clock and the screen's readout
//!   (off by default; the only device access of the plugin is `live_hid`).
//! * `cli_transform`, `cli_args`, `inproc`: the render tools compiled into the plugin (feature `inproc`; build.rs prepares them from the render crate).
//!
//! There is NO flash code in this crate.

pub mod cli_transform;
pub mod designer_extra;
pub mod designer_render;
pub mod firmware_build;
pub mod flash_ui;
pub mod glass;
pub mod live;
pub mod live_config;
pub mod live_hid;
pub mod live_protocol;
pub mod live_search;
pub mod live_stats;
pub mod live_weather;
pub mod sbtools;
pub mod fwbuild;
pub mod flash_port;
pub mod flash_profiles;

#[cfg(feature = "inproc")]
pub mod cli_args;
#[cfg(feature = "inproc")]
pub mod inproc;
#[cfg(feature = "inproc")]
#[allow(dead_code, unused, clippy::all)]
mod render_page22_cli {
    include!(concat!(env!("OUT_DIR"), "/render_page22_cli.rs"));
}
#[cfg(feature = "inproc")]
#[allow(dead_code, unused, clippy::all)]
mod render_pages_cli {
    include!(concat!(env!("OUT_DIR"), "/render_pages_cli.rs"));
}
#[cfg(test)]
mod flash_engine_contract;
