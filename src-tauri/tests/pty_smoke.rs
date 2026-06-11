#[test]
fn pty_spawn_echo() {
    use portable_pty::{native_pty_system, CommandBuilder, PtySize};
    let pty_system = native_pty_system();
    let pair = pty_system
        .openpty(PtySize {
            rows: 24,
            cols: 80,
            pixel_width: 0,
            pixel_height: 0,
        })
        .expect("openpty");
    let mut cmd = if cfg!(windows) {
        let mut c = CommandBuilder::new("cmd.exe");
        c.arg("/C");
        c.arg("echo DOGSLED_PTY_OK");
        c
    } else {
        let mut c = CommandBuilder::new("sh");
        c.arg("-c");
        c.arg("echo DOGSLED_PTY_OK");
        c
    };
    let _child = pair.slave.spawn_command(cmd).expect("spawn");
    drop(pair.slave);
    let mut reader = pair.master.try_clone_reader().expect("reader");
    let mut buf = vec![0u8; 4096];
    let n = reader.read(&mut buf).expect("read");
    let out = String::from_utf8_lossy(&buf[..n]);
    assert!(out.contains("DOGSLED_PTY_OK"), "output was: {out}");
}
