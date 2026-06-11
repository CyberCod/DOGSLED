use crate::models::AgentState;
use serde::{Deserialize, Serialize};
use std::path::Path;
use vt100::Parser;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScreenSnapshot {
    pub rows: usize,
    pub cols: usize,
    pub text: String,
    pub detected_state: String,
}

pub struct VtScreenParser {
    parser: Parser,
    state: AgentState,
    cols: u16,
    rows: u16,
}

impl Default for VtScreenParser {
    fn default() -> Self {
        Self::new(120, 40)
    }
}

impl VtScreenParser {
    pub fn new(cols: u16, rows: u16) -> Self {
        Self {
            parser: Parser::new(rows, cols, 0),
            state: AgentState::Running,
            cols,
            rows,
        }
    }

    pub fn resize(&mut self, cols: u16, rows: u16) {
        self.cols = cols;
        self.rows = rows;
        self.parser = Parser::new(rows, cols, 0);
    }

    pub fn feed(&mut self, bytes: &[u8]) {
        self.parser.process(bytes);
        self.state = self.detect_state();
    }

    pub fn state(&self) -> AgentState {
        self.state
    }

    pub fn detect_state(&self) -> AgentState {
        let screen = self.parser.screen();
        let contents = screen.contents();
        let lower = contents.to_lowercase();

        if lower.contains("error") && lower.contains("failed") {
            return AgentState::Errored;
        }
        if lower.contains('>') || lower.contains('?') || lower.contains("type your") {
            return AgentState::WaitingForInput;
        }
        if lower.contains("thinking") || lower.contains('⠋') || lower.contains('⠙') {
            return AgentState::Running;
        }
        if contents.trim().is_empty() {
            return AgentState::Done;
        }
        AgentState::WaitingForInput
    }

    pub fn screen_text(&self) -> String {
        self.parser.screen().contents()
    }

    pub fn snapshot(&self) -> ScreenSnapshot {
        ScreenSnapshot {
            rows: self.rows as usize,
            cols: self.cols as usize,
            text: self.screen_text(),
            detected_state: format!("{:?}", self.detect_state()),
        }
    }
}

pub fn replay_fixture(path: &Path) -> anyhow::Result<Vec<AgentState>> {
    let bytes = std::fs::read(path)?;
    let mut parser = VtScreenParser::default();
    let chunk = 64;
    let mut states = Vec::new();
    for chunk in bytes.chunks(chunk) {
        parser.feed(chunk);
        states.push(parser.state());
    }
    states.dedup();
    Ok(states)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn golden_waiting_prompt() {
        let mut p = VtScreenParser::new(80, 24);
        p.feed(b"\x1b[2J\x1b[H> ");
        assert_eq!(p.detect_state(), AgentState::WaitingForInput);
    }
}
