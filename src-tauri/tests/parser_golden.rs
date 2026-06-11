use std::path::PathBuf;

#[test]
fn fixture_waiting_prompt() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
    let fixture = root.join("fixtures/waiting_prompt.bin");
    if !fixture.exists() {
        return;
    }
    let states = dogsled_lib::parser::replay_fixture(&fixture).expect("replay");
    assert!(!states.is_empty());
}
