//! The most memory that a read, a search or a change of a long file has at one time, as the
//! allocator sees it. One test, so nothing else allocates meanwhile.
#![allow(unsafe_code)]
use std::alloc::{GlobalAlloc, Layout, System};
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use vexcoder::tools::ToolOperator;

struct Counting;

static NOW: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

fn more(bytes: usize) {
    let now = NOW.fetch_add(bytes, Ordering::SeqCst) + bytes;
    PEAK.fetch_max(now, Ordering::SeqCst);
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        more(layout.size());
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        NOW.fetch_sub(layout.size(), Ordering::SeqCst);
        unsafe { System.dealloc(at, layout) }
    }

    /// Both are there while the bytes are copied.
    unsafe fn realloc(&self, at: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        more(size);
        let new = unsafe { System.realloc(at, layout, size) };
        NOW.fetch_sub(layout.size(), Ordering::SeqCst);
        new
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

const MIB: usize = 1024 * 1024;

fn peak<T>(act: impl FnOnce() -> T) -> (T, usize) {
    let before = NOW.load(Ordering::SeqCst);
    PEAK.store(before, Ordering::SeqCst);
    let result = act();
    (result, PEAK.load(Ordering::SeqCst) - before)
}

/// One line of 24 MiB, a small line after it, and nothing else.
fn long_line(dir: &Path) {
    let mut text = "é".repeat(8 * MIB);
    text.push_str(" needle ");
    text.push_str(&"b".repeat(8 * MIB));
    text.push_str("\nfn target() {}\n");
    fs::write(dir.join("long.rs"), text).unwrap();
}

#[test]
fn long_files_need_little_memory_and_changes_need_what_is_reserved() {
    let dir = tempfile::tempdir().unwrap();
    long_line(dir.path());
    let tools = ToolOperator::new(dir.path().to_path_buf());
    let small = |name: &str, bytes: usize| {
        println!("{name}: {bytes} bytes at most");
        assert!(bytes < MIB, "{name}: {bytes}");
    };

    let (page, bytes) = peak(|| tools.read_file_range("long.rs", Some(2), Some(1), 2_500));
    page.unwrap();
    small("read after the long line", bytes);
    let (page, bytes) = peak(|| tools.read_file_range("long.rs", Some(1), None, 30_000));
    page.unwrap();
    small("read inside the long line", bytes);
    let (found, bytes) = peak(|| tools.search_files("needle", None, 30).unwrap());
    assert!(found.starts_with("long.rs:1:") && found.len() < 3_000);
    small("search_files with a late match", bytes);
    let (found, bytes) = peak(|| tools.search_content("needle", None).unwrap());
    assert_eq!(found.len(), 1);
    small("search_content with a late match", bytes);
    let (found, bytes) = peak(|| tools.search_files("target needle", None, 30).unwrap());
    assert!(found.starts_with("No line has the text"), "{found}");
    small("both scans without a match", bytes);
    let (refused, bytes) = peak(|| tools.edit_file("long.rs", "fn target() {}", "x"));
    let refused = refused.unwrap_err().to_string();
    assert!(refused.starts_with("file_too_large:"), "{refused}");
    small("a refused change", bytes);

    // The three shapes that need the most: no letters, usual source, no lines.
    let source = "    let value = compute(value, 17);\n";
    let shapes = [
        ("only line ends", "\n".repeat(400_000)),
        ("source", source.repeat(4 * MIB / source.len() - 1)),
        ("one line", "a".repeat(4 * MIB - 64)),
    ];
    for (name, text) in shapes {
        let text = format!("first\nonly here\n{text}");
        let lines = text.matches('\n').count();
        let reserved = 4 * text.len() + 128 * lines;
        fs::write(dir.path().join("f.rs"), &text).unwrap();
        let changes = [("edit_file", "only here", "now there")];
        for (tool, old, new) in changes {
            let (done, bytes) = peak(|| tools.edit_file("f.rs", old, new));
            assert_eq!(done.unwrap(), 2);
            println!("{tool}, {name}: {bytes} of {reserved}");
            assert!(bytes <= reserved, "{tool} {name}: {bytes} > {reserved}");
        }
        let patch = "@@ -1,2 +1,2 @@\n first\n-now there\n+only here\n";
        let (pending, bytes) = peak(|| tools.propose_patch("f.rs", patch));
        println!("propose_patch, {name}: {bytes} of {reserved}");
        assert!(bytes <= reserved, "propose_patch {name}: {bytes}");
        assert_eq!(pending.unwrap().new_content, text);
        let (failed, bytes) = peak(|| tools.edit_file("f.rs", "nowhere\nat all", "x"));
        assert!(failed.is_err());
        println!("no place, {name}: {bytes} of {reserved}");
        assert!(bytes <= reserved, "no place {name}: {bytes}");
    }

    // More lines than there is room for: refused before the lines are taken apart.
    let text = format!("only here\n{}", "\n".repeat(3 * MIB));
    fs::write(dir.path().join("f.rs"), &text).unwrap();
    let (refused, bytes) = peak(|| tools.edit_file("f.rs", "only here", "x"));
    let refused = refused.unwrap_err().to_string();
    assert!(refused.starts_with("memory_full:"), "{refused}");
    assert!(bytes < 4 * MIB, "{bytes}");
    assert_eq!(fs::read_to_string(dir.path().join("f.rs")).unwrap(), text);
}
