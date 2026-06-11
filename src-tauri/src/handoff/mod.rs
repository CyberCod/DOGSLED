use crate::models::PanelSide;
use crate::pty::PtyManager;
use anyhow::Result;

pub enum HandoffMode {
    Verification,
    PlannerExecutor,
}

pub struct HandoffRouter;

impl HandoffRouter {
    pub fn send(
        pty: &PtyManager,
        from: PanelSide,
        to: PanelSide,
        content: &str,
        mode: HandoffMode,
    ) -> Result<()> {
        let prompt = match mode {
            HandoffMode::Verification => format!(
                "Review this draft. Find holes, bugs, and missing edge cases:\n\n{content}"
            ),
            HandoffMode::PlannerExecutor => {
                format!("Execute this plan precisely:\n\n{content}")
            }
        };
        let _ = from;
        pty.write_bracketed_paste(to, &prompt)
    }
}
