//! Build script of l99-plugin. With the feature `inproc` it prepares the two render tools as modules of this crate (see src/cli_transform.rs):
//! it reads `../l99-render/src/bin/render_pages.rs` and `render_page22.rs`, changes them and writes `render_pages_cli.rs` and `render_page22_cli.rs` into OUT_DIR,
//! where lib.rs includes them. If a tool's source does not have the expected shape the build stops with the reason; build with `--no-default-features`
//! then, and the Designer starts the tools as separate programs.

#[path = "src/cli_transform.rs"]
mod cli_transform;

use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/cli_transform.rs");
    if env::var("CARGO_FEATURE_INPROC").is_err() {
        return;
    }
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    for name in ["render_pages", "render_page22"].iter() {
        let src = manifest.join("..").join("l99-render").join("src").join("bin").join(format!("{}.rs", name));
        println!("cargo:rerun-if-changed={}", src.display());
        let text = fs::read_to_string(&src).unwrap_or_else(|e| panic!("inproc: cannot read {}: {}", src.display(), e));
        let module = cli_transform::transform(name, &text).unwrap_or_else(|e| panic!("inproc: {}", e));
        fs::write(out.join(format!("{}_cli.rs", name)), module).unwrap_or_else(|e| panic!("inproc: cannot write the module of {}: {}", name, e));
    }
}
