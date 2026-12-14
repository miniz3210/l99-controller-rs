//! Runs the two render tools inside the plugin (feature `inproc`): no second program, no tools folder.
//!
//! `render_pages_cli` and `render_page22_cli` are the sources of the tools `render_pages` and `render_page22`, copied into this crate by the
//! build script with three textual changes (see `cli_args`). Because they are the same code, the pictures are the same as the tools make;
//! the smoke test `designer_smoke` compares the two ways picture by picture.

/// Run one of the tools with the arguments it would get on the command line. Returns what it printed.
pub fn run(tool: &str, args: &[String]) -> Result<String, String> {
    crate::cli_args::set(args.to_vec());
    let result = std::panic::catch_unwind(|| match tool {
        "render_pages" => crate::render_pages_cli::run(),
        "render_page22" => crate::render_page22_cli::run(),
        other => Err(format!("unknown tool {}", other)),
    });
    let log = crate::cli_args::take_output();
    crate::cli_args::clear();
    match result {
        Ok(Ok(0)) => Ok(log),
        Ok(Ok(code)) => Err(format!("RENDER_FAILED exit code {} {}", code, last_lines(&log))),
        Ok(Err(e)) => Err(format!("RENDER_FAILED {}", e)),
        Err(_) => Err("RENDER_FAILED internal error (the render code panicked)".to_string()),
    }
}

fn last_lines(log: &str) -> String {
    let lines: Vec<&str> = log.lines().filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(4)..].join(" | ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unknown_tool_is_refused() {
        let e = run("nope", &[]).unwrap_err();
        assert!(e.starts_with("RENDER_FAILED unknown tool nope"), "{}", e);
    }

    #[test]
    fn a_tool_without_its_required_arguments_reports_the_reason() {
        let e = run("render_pages", &[]).unwrap_err();
        assert!(e.starts_with("RENDER_FAILED"), "{}", e);
        assert!(e.contains("--fonts"), "{}", e);
    }

    #[test]
    fn the_last_lines_are_kept_for_the_message() {
        let log = "a\nb\n\nc\nd\ne\nf";
        assert_eq!(last_lines(log), "c | d | e | f");
    }
}
