//! The live MCP endpoint in the shell ([`crate::live_mcp`]): starts and stops it with the
//! setting, runs the client's messages once a frame, and writes what the client did in the
//! Assistant pane's conversation.

use super::*;

impl<B: AudioBackend> Shell<B> {
    /// The live endpoint and its client (tests read the port and the token from it).
    pub fn live_mcp(&self) -> &crate::live_mcp::McpSession {
        &self.live_mcp
    }

    /// Whether MCP clients may work on the song: the assistant is on and the user agreed.
    pub(super) fn live_mcp_wanted(&self) -> bool {
        self.assistant.prefs().mcp_clients
    }

    /// What the Assistant tab says about the endpoint (English, translated where it is drawn).
    pub(super) fn live_mcp_status(&self) -> &'static str {
        if !self.live_mcp_wanted() {
            ""
        } else if self.live_mcp.client().is_some() {
            "An MCP client is connected"
        } else if self.live_mcp.listening() {
            "Waiting for an MCP client on this computer"
        } else {
            "The connection for MCP clients could not be opened; see the log"
        }
    }

    /// The command that connects Claude Code, when the bridge program is beside this one.
    pub(super) fn live_mcp_command(&self) -> String {
        crate::live_mcp::bridge_path()
            .filter(|p| p.is_file())
            .map(|p| crate::live_mcp::claude_command(&p))
            .unwrap_or_default()
    }

    /// Per frame: listens while the setting is on, runs what the client sent, and shows its
    /// tools and proposals in the pane.
    pub(super) fn drive_live_mcp(&mut self) {
        if !self.live_mcp_wanted() {
            if self.live_mcp.listening() {
                self.live_mcp.stop(&mut self.core);
                self.live_mcp_failed = false;
                self.repaint = true;
            }
            return;
        }
        if !self.live_mcp.listening() && !self.live_mcp_failed {
            let file = self
                .settings_path
                .as_deref()
                .map(crate::live_mcp::port_file);
            let app = format!("Atomik Rack {}", env!("CARGO_PKG_VERSION"));
            if let Err(e) = self.live_mcp.start(file, &app) {
                log::error!("the live MCP endpoint could not start: {e}");
                self.live_mcp_failed = true;
                self.notify(format!("MCP clients cannot connect: {e}"));
            }
        }
        if !self.live_mcp.listening() {
            return;
        }
        let clock = self.agent.clock();
        let created = crate::logging::utc_stamp(crate::logging::unix_seconds());
        let out = self.live_mcp.drive(
            &mut self.core,
            self.agent.registry(),
            &|| clock.now_us(),
            &created,
            crate::assist::agent::FRAME_BUDGET_US,
        );
        if !out.changed {
            return;
        }
        if let Some(name) = &out.connected {
            log::info!("an MCP client connected: {name}");
            self.agent
                .note_external(Some("An MCP client connected"), &[]);
        }
        if out.disconnected {
            self.agent
                .note_external(Some("The MCP client disconnected"), &[]);
        }
        for tool in &out.activity {
            // Only a call that worked is listed, so the name is a tool's.
            if let Some(line) = self.agent.registry().activity_line(tool, false) {
                self.agent.note_external(Some(line), &[]);
            }
        }
        if !out.cards.is_empty() {
            self.agent.note_external(None, &out.cards);
            // The cards wait for the user in the pane: show it.
            if !self.ui.assistant_visible {
                self.ui.assistant_visible = true;
            }
        }
        self.refresh_assistant_tab();
        self.repaint = true;
    }
}
