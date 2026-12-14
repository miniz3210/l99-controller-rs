//! Arguments and printed lines of the render command lines when they run INSIDE the plugin (feature `inproc`).
//!
//! The two render tools (render_pages, render_page22) are compiled into the plugin as modules: the build script copies their source and
//! replaces `std::env::args()` with `crate::cli_args::args()` and `println!`/`eprintln!` with `crate::cli_println!`. The plugin then calls
//! `run()` of such a module in its own thread: the arguments come from here, and what the tool prints is collected here (a plugin has no console,
//! and OpenDeck may not read its standard output). Both are kept per thread, so two renders at the same time do not mix.

use std::cell::RefCell;

thread_local! {
    static ARGS: RefCell<Vec<String>> = RefCell::new(Vec::new());
    static OUT: RefCell<Vec<String>> = RefCell::new(Vec::new());
}

/// Set the arguments (without the program name) and clear the collected output.
pub fn set(v: Vec<String>) {
    ARGS.with(|a| *a.borrow_mut() = v);
    OUT.with(|o| o.borrow_mut().clear());
}

pub fn clear() {
    ARGS.with(|a| a.borrow_mut().clear());
}

/// Like `std::env::args()`: the first item is a program name, the rest are the arguments set before.
pub fn args() -> std::vec::IntoIter<String> {
    let mut v: Vec<String> = vec!["program".to_string()];
    ARGS.with(|a| v.extend(a.borrow().iter().cloned()));
    v.into_iter()
}

pub fn push_line(s: String) {
    OUT.with(|o| o.borrow_mut().push(s));
}

/// The lines printed since `set`, joined with newlines; the buffer is emptied.
pub fn take_output() -> String {
    OUT.with(|o| {
        let text = o.borrow().join("\n");
        o.borrow_mut().clear();
        text
    })
}

/// What `println!` and `eprintln!` become inside the plugin.
#[macro_export]
macro_rules! cli_println {
    () => {{
        $crate::cli_args::push_line(String::new());
    }};
    ($($t:tt)*) => {{
        $crate::cli_args::push_line(format!($($t)*));
    }};
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn args_start_with_a_program_name_and_follow_set() {
        set(vec!["--fonts".to_string(), "x".to_string()]);
        let v: Vec<String> = args().collect();
        assert_eq!(v, vec!["program", "--fonts", "x"]);
        let skipped: Vec<String> = args().skip(1).collect();
        assert_eq!(skipped.len(), 2);
        clear();
        assert_eq!(args().count(), 1);
    }

    #[test]
    fn printed_lines_are_collected_per_thread() {
        set(Vec::new());
        crate::cli_println!("one {}", 1);
        crate::cli_println!();
        crate::cli_println!("two");
        assert_eq!(take_output(), "one 1\n\ntwo");
        assert_eq!(take_output(), "");
        set(Vec::new());
        crate::cli_println!("main thread");
        let other = std::thread::spawn(|| {
            crate::cli_println!("other thread");
            take_output()
        })
        .join()
        .unwrap();
        assert_eq!(other, "other thread");
        assert_eq!(take_output(), "main thread");
    }
}
