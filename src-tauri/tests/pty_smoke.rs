use std::io::Read;
use std::time::{Duration, Instant};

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
    let cmd = if cfg!(windows) {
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

    // ConPTY emits mode-setting escapes (e.g. `\x1b[?9001h\x1b[?1004h`) before the
    // child's stdout drains. Keep reading until the sentinel arrives or we time out.
    let mut accumulated = Vec::<u8>::new();
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut buf = [0u8; 4096];
    while Instant::now() < deadline {
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                accumulated.extend_from_slice(&buf[..n]);
                let view = String::from_utf8_lossy(&accumulated);
                if view.contains("DOGSLED_PTY_OK") {
                    return;
                }
            }
            Err(e) => panic!("read error: {e}"),
        }
    }
    let view = String::from_utf8_lossy(&accumulated);
    panic!("sentinel not seen within timeout; output was: {view}");
}
