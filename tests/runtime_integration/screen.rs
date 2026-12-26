//! The released program in a pseudo-terminal, and the screen that a user would see.

use super::surfaces::Workspace;
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const LIMIT: Duration = Duration::from_secs(30);
pub const CTRL_C: &str = "\x03";
pub const ENTER: &str = "\r";
pub const ESC: &str = "\x1b";

type Keys = Arc<Mutex<Box<dyn Write + Send>>>;

pub struct Screen {
    program: Box<dyn Child + Send + Sync>,
    master: Box<dyn MasterPty + Send>,
    keys: Keys,
    shown: Arc<Mutex<vt100::Parser>>,
    #[cfg(unix)]
    modes: String,
}

fn size((columns, rows): (u16, u16)) -> PtySize {
    PtySize {
        rows,
        cols: columns,
        pixel_width: 0,
        pixel_height: 0,
    }
}

/// Shows what the program writes, and answers its question where the cursor is.
fn follow(mut output: Box<dyn Read + Send>, shown: Arc<Mutex<vt100::Parser>>, keys: Keys) {
    const QUESTION: &[u8] = b"\x1b[6n";
    let (mut part, mut end) = ([0; 65_536], Vec::new());
    while let Ok(length @ 1..) = output.read(&mut part) {
        let position = {
            let mut shown = shown.lock().unwrap();
            shown.process(&part[..length]);
            shown.screen().cursor_position()
        };
        end.extend_from_slice(&part[..length]);
        if end.windows(QUESTION.len()).any(|bytes| bytes == QUESTION) {
            let (row, column) = position;
            let answer = format!("\x1b[{};{}R", row + 1, column + 1);
            // The program may be gone already.
            let _ = keys.lock().unwrap().write_all(answer.as_bytes());
            end.clear();
        }
        // A question may come in two parts.
        end.drain(..end.len().saturating_sub(QUESTION.len() - 1));
    }
}

impl Screen {
    /// Starts the program and waits until it is ready for a request.
    pub async fn start(space: &Workspace, options: &[&str]) -> Self {
        let pair = native_pty_system().openpty(size((120, 40))).unwrap();
        #[cfg(unix)]
        let modes = format!("{:?}", pair.master.get_termios());
        let clean = space.program();
        let mut command = CommandBuilder::new(clean.as_std().get_program());
        for (name, value) in clean.as_std().get_envs() {
            match value {
                Some(value) => command.env(name, value),
                None => command.env_remove(name),
            }
        }
        command.env("TERM", "xterm-256color");
        command.cwd(space.dir.path());
        command.args(options);
        let program = pair.slave.spawn_command(command).unwrap();
        let shown = Arc::new(Mutex::new(vt100::Parser::new(40, 120, 0)));
        let keys = Arc::new(Mutex::new(pair.master.take_writer().unwrap()));
        let output = pair.master.try_clone_reader().unwrap();
        let (screen, answers) = (Arc::clone(&shown), Arc::clone(&keys));
        std::thread::spawn(move || follow(output, screen, answers));
        let mut screen = Self {
            program,
            master: pair.master,
            keys,
            shown,
            #[cfg(unix)]
            modes,
        };
        screen.until("the first screen", Self::ready).await;
        screen
    }

    pub fn text(&self) -> String {
        self.shown.lock().unwrap().screen().contents()
    }

    // Layout assertions need physical rows. contents() joins rows that wrapped.
    pub fn rows(&self) -> Vec<String> {
        let shown = self.shown.lock().unwrap();
        let screen = shown.screen();
        screen.rows(0, screen.size().1).collect()
    }

    pub fn shows(&self, text: &str) -> bool {
        self.text().contains(text)
    }

    pub fn ready(&self) -> bool {
        self.shows("mode:ready")
    }

    /// The tool that the open permission window names.
    pub fn asks_for(&self, tool: &str) -> bool {
        self.shows("Tool Permission") && self.shows(&format!("Tool: {tool}"))
    }

    pub async fn within(&mut self, limit: Duration, wanted: impl Fn(&Self) -> bool) -> bool {
        let start = Instant::now();
        while !wanted(self) {
            if start.elapsed() > limit {
                return false;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        true
    }

    pub async fn until(&mut self, what: &str, wanted: impl Fn(&Self) -> bool) {
        let seen = self.within(LIMIT, wanted).await;
        assert!(seen, "{what} did not come:\n{}", self.text());
    }

    pub fn press(&self, keys: &str) {
        self.keys
            .lock()
            .unwrap()
            .write_all(keys.as_bytes())
            .unwrap();
    }

    /// One letter after the other, as a person types.
    pub async fn write(&self, text: &str) {
        for letter in text.chars() {
            self.press(letter.encode_utf8(&mut [0; 4]));
            tokio::time::sleep(Duration::from_millis(3)).await;
        }
    }

    pub async fn ask(&mut self, text: &str) {
        self.write(text).await;
        self.until("the typed request", |screen| screen.shows(text))
            .await;
        self.press(ENTER);
    }

    pub fn resize(&self, columns: u16, rows: u16) {
        self.shown.lock().unwrap().set_size(rows, columns);
        self.master.resize(size((columns, rows))).unwrap();
    }

    pub fn ended(&mut self) -> Option<u32> {
        self.program.try_wait().unwrap().map(|end| end.exit_code())
    }

    /// Ends the program with Ctrl+C twice and checks what it leaves behind.
    pub async fn quit(self) {
        self.press(CTRL_C);
        tokio::time::sleep(Duration::from_millis(100)).await;
        self.press(CTRL_C);
        self.left().await;
    }

    /// The program ended well, and the terminal is again as it was.
    pub async fn left(mut self) {
        let start = Instant::now();
        let code = loop {
            if let Some(code) = self.ended() {
                break code;
            }
            assert!(start.elapsed() < LIMIT, "it did not end:\n{}", self.text());
            tokio::time::sleep(Duration::from_millis(10)).await;
        };
        assert_eq!(code, 0, "{}", self.text());
        #[cfg(unix)]
        assert_eq!(self.modes, format!("{:?}", self.master.get_termios()));
        let normal = |screen: &Self| {
            let shown = screen.shown.lock().unwrap();
            let shown = shown.screen();
            !shown.hide_cursor() && !shown.bracketed_paste() && !shown.alternate_screen()
        };
        self.until("the cursor and normal pasting", normal).await;
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        // It may have ended.
        let _ = self.program.kill();
    }
}
