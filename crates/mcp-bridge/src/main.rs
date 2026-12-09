//! `atomik-mcp-bridge`: connects an MCP client to the song open in the running Atomik Rack. All
//! logic lives in the library.
//!
//! ```text
//! atomik-mcp-bridge [--port-file FILE]
//! ```

use std::sync::{Arc, Mutex};

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!(
            "atomik-mcp-bridge {}: connects an MCP client (such as Claude Code) to the song open in Atomik Rack.\n\n\
usage: atomik-mcp-bridge [--port-file FILE]\n\n\
Turn on Settings > Assistant > Let MCP clients work on the open song in Atomik Rack, then add this\n\
program to your MCP client, for Claude Code: claude mcp add atomik-rack -- <path of this program>\n\
The app says where it listens in {}.",
            env!("CARGO_PKG_VERSION"),
            atomik_mcp_bridge::show(atomik_mcp_bridge::default_port_file().as_deref())
        );
        return std::process::ExitCode::SUCCESS;
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("atomik-mcp-bridge {}", env!("CARGO_PKG_VERSION"));
        return std::process::ExitCode::SUCCESS;
    }
    let port_file = match atomik_mcp_bridge::port_file_arg(&args) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("atomik-mcp-bridge: {e}\nusage: atomik-mcp-bridge [--port-file FILE]");
            return std::process::ExitCode::from(2);
        }
    };
    let out: atomik_mcp_bridge::Out = Arc::new(Mutex::new(Box::new(std::io::stdout())));
    let stdin = std::io::stdin();
    atomik_mcp_bridge::run(port_file, &mut stdin.lock(), out);
    std::process::ExitCode::SUCCESS
}
