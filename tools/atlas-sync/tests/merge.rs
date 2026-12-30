use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const BASE: &str = r#"{"measured":"2026-11-29","items":[{"name":"Base","category":"시계열·표 데이터 예측",
"org":"Org","org_type":"기업 연구소","use":"설명","is_mit":false,"featured":false,"is_new":false,"ref":null}]}"#;

fn bundle(use_desc: &str) -> String {
    format!(
        r#"{{"additions":[{{"name":"New","category":"시계열·표 데이터 예측","org":"Org",
"org_type":"기업 연구소","use":"{use_desc}","is_mit":false,"featured":false,"is_new":false,"ref":null}}]}}"#
    )
}

fn merge(dir: &Path, base: &str, bundle: &str) -> (Output, PathBuf) {
    fs::create_dir_all(dir).unwrap();
    let (base_path, bundle_path, out) = (
        dir.join("base.json"),
        dir.join("bundle.json"),
        dir.join("out.json"),
    );
    fs::write(&base_path, base).unwrap();
    fs::write(&bundle_path, bundle).unwrap();
    fs::write(&out, "before").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_atlas-sync"))
        .arg("merge")
        .arg("--base")
        .arg(&base_path)
        .arg("--bundle")
        .arg(&bundle_path)
        .arg("--data")
        .arg(&out)
        .output()
        .unwrap();
    (output, out)
}

#[test]
fn merge_writes_a_valid_bundle() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("merge-valid");
    let (output, out) = merge(&dir, BASE, &bundle("설명"));
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(fs::read_to_string(out).unwrap().contains("\"New\""));
}

#[test]
fn merge_leaves_the_file_alone_when_the_result_is_invalid() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("merge-invalid");
    let (output, out) = merge(&dir, BASE, &bundle(" "));
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("empty use description"));
    assert_eq!(fs::read_to_string(out).unwrap(), "before");
}
