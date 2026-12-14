//! Turns the source of a render tool (`l99-render/src/bin/render_*.rs`) into a module of this crate, so that the plugin can run it itself.
//!
//! Used by `build.rs` (feature `inproc`) and tested here. The tool's code is not copied into the repository: it is read from the render crate at every
//! build, so the plugin always has the same code as the tool. Four textual changes, each checked:
//!   * `fn main()` is renamed (the plugin never calls it);
//!   * `fn run() -> Result<i32, String>` becomes `pub fn run()` (the plugin calls it);
//!   * `std::env::args()` becomes `crate::cli_args::args()` (the plugin sets the arguments);
//!   * `println!(` and `eprintln!(` become `crate::cli_println!(` (the plugin collects what the tool prints);
//! and inner doc comments and inner attributes are dropped (they cannot be included into a module).
//! This file has no dependencies: build.rs includes it with `#[path]`.

fn replace_plain_println(s: &str) -> String {
    let pat = "println!(";
    let mut out = String::new();
    let mut rest = s;
    while let Some(pos) = rest.find(pat) {
        let before = rest[..pos].chars().last();
        let plain = !matches!(before, Some(c) if c.is_alphanumeric() || c == '_');
        out.push_str(&rest[..pos]);
        if plain {
            out.push_str("crate::cli_println!(");
        } else {
            out.push_str(pat);
        }
        rest = &rest[pos + pat.len()..];
    }
    out.push_str(rest);
    out
}

/// The source of the module. `name` is only used in the error messages.
pub fn transform(name: &str, src: &str) -> Result<String, String> {
    let mut out = String::with_capacity(src.len() + 256);
    let mut mains = 0usize;
    let mut runs = 0usize;
    for line in src.lines() {
        if line.starts_with("//!") || line.starts_with("#![") {
            continue;
        }
        let mut l = line.to_string();
        if l.starts_with("fn main()") {
            out.push_str("#[allow(dead_code)]\n");
            l = l.replacen("fn main()", "fn bin_main_unused()", 1);
            mains += 1;
        } else if l.starts_with("fn run()") && l.contains("Result<i32") {
            l = l.replacen("fn run()", "pub fn run()", 1);
            runs += 1;
        }
        l = l.replace("std::env::args()", "crate::cli_args::args()");
        l = l.replace("eprintln!(", "crate::cli_println!(");
        l = replace_plain_println(&l);
        out.push_str(&l);
        out.push('\n');
    }
    if mains != 1 {
        return Err(format!("{}: expected one `fn main()` at the start of a line, found {}", name, mains));
    }
    if runs != 1 {
        return Err(format!("{}: expected one `fn run() -> Result<i32, String>` at the start of a line, found {}", name, runs));
    }
    if out.contains("std::env::args") || out.contains("std::process::exit(") && !out.contains("fn bin_main_unused") {
        return Err(format!("{}: still uses std::env::args or std::process::exit outside main", name));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "//! A tool.\n#![allow(unused)]\nuse std::io;\n\nfn parse() -> Vec<String> {\n    std::env::args().skip(1).collect()\n}\n\nfn run() -> Result<i32, String> {\n    println!(\"HELLO {}\", 1);\n    eprintln!(\"WARN\");\n    println!();\n    Ok(0)\n}\n\nfn main() {\n    let code = match run() {\n        Ok(c) => c,\n        Err(e) => {\n            eprintln!(\"ERROR: {}\", e);\n            2\n        }\n    };\n    std::process::exit(code);\n}\n";

    #[test]
    fn the_four_changes_are_made_and_the_doc_lines_are_dropped() {
        let t = transform("sample", SAMPLE).expect("valid");
        assert!(!t.contains("//! A tool"));
        assert!(!t.contains("#![allow"));
        assert!(t.contains("crate::cli_args::args().skip(1)"));
        assert!(t.contains("pub fn run() -> Result<i32, String>"));
        assert!(t.contains("#[allow(dead_code)]\nfn bin_main_unused()"));
        assert!(t.contains("crate::cli_println!(\"HELLO {}\", 1);"));
        assert!(t.contains("crate::cli_println!(\"WARN\");"));
        assert!(t.contains("crate::cli_println!();"));
        assert!(t.contains("crate::cli_println!(\"ERROR: {}\", e);"));
        assert!(!t.contains("    println!"));
        assert!(!t.contains("eprintln!"));
    }

    #[test]
    fn a_macro_name_that_merely_ends_in_println_is_left_alone() {
        assert_eq!(replace_plain_println("my_println!(1)"), "my_println!(1)");
        assert_eq!(replace_plain_println("x; println!(1); my_println!(2)"), "x; crate::cli_println!(1); my_println!(2)");
        assert_eq!(replace_plain_println("crate::cli_println!(3)"), "crate::cli_println!(3)");
    }

    #[test]
    fn a_source_without_main_or_run_is_refused_with_the_reason() {
        let no_main = "fn run() -> Result<i32, String> { Ok(0) }\n";
        assert!(transform("t", no_main).unwrap_err().contains("fn main()"));
        let no_run = "fn main() {}\nfn run() -> Result<(), String> { Ok(()) }\n";
        assert!(transform("t", no_run).unwrap_err().contains("fn run()"));
        let two = "fn main() {}\nfn main() {}\nfn run() -> Result<i32, String> { Ok(0) }\n";
        assert!(transform("t", two).unwrap_err().contains("found 2"));
    }

    #[test]
    fn indented_code_named_run_or_main_is_not_touched() {
        let src = "fn main() {}\nfn run() -> Result<i32, String> { Ok(0) }\nmod m {\n    fn run() -> Result<i32, String> { Ok(1) }\n}\n";
        let t = transform("t", src).unwrap();
        assert_eq!(t.matches("pub fn run()").count(), 1);
    }
}
