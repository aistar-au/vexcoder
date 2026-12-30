use crate::tools::ToolOperator;
use std::fs;
use std::path::{Path, PathBuf};

#[test]
fn preview_of_a_live_patch() {
    let Some(case) = std::env::var_os("EDIT_CASE").map(PathBuf::from) else {
        return;
    };
    let text = fs::read(case.join("case.json")).unwrap();
    let asked: serde_json::Value = serde_json::from_slice(&text).unwrap();
    let word = |name: &str| asked[name].as_str().unwrap();
    let file = Path::new(word("root")).join(word("path"));
    let before = fs::read(&file).unwrap();
    let _ = fs::remove_file(case.join("proposed"));
    let tools = ToolOperator::new(word("root").into());
    match tools.propose_unified_patch(word("path"), word("patch")) {
        Ok(pending) => {
            assert_eq!(pending.path, file.canonicalize().unwrap());
            fs::write(case.join("proposed"), pending.new_content).unwrap();
        }
        Err(error) => fs::write(case.join("refused.txt"), format!("{error:#}")).unwrap(),
    }
    assert_eq!(fs::read(&file).unwrap(), before);
}
