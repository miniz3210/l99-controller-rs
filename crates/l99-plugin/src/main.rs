//! l99-plugin: skeleton. The existing plugin is built from a separate project until the Rust stages replace it.

fn main() {
    println!(
        "l99-plugin skeleton: {} units per row, {}x{} screen",
        l99_core::COLS,
        l99_render::SCREEN_WIDTH,
        l99_render::SCREEN_HEIGHT
    );
}
