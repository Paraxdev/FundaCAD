//! FundaCAD 1's McpSection setup snippets (live/mcpConnect.ts), for FundaCAD 2's standalone `fundacad-mcp` server,
//! which needs no `--mcp` and is looked for beside this executable. A `portable` build is the server itself with `--mcp`.

use std::path::PathBuf;

#[cfg(test)]
#[path = "mcp_tests.rs"]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Host {
    ClaudeCode,
    ClaudeDesktop,
    Other,
}

impl Host {
    pub const ALL: [Host; 3] = [Host::ClaudeCode, Host::ClaudeDesktop, Host::Other];

    /// The catalog key part of its name and its hint.
    pub fn key(self) -> &'static str {
        match self {
            Host::ClaudeCode => "claudeCode",
            Host::ClaudeDesktop => "claudeDesktop",
            Host::Other => "other",
        }
    }
}

pub fn exe_name() -> &'static str {
    if cfg!(windows) {
        "fundacad-mcp.exe"
    } else {
        "fundacad-mcp"
    }
}

/// What follows the server's path on its command line.
pub const ARGS: &[&str] = if cfg!(feature = "portable") { &["--mcp"] } else { &[] };

/// The server beside this executable, or this executable in a `portable` build, None when it is not there.
pub fn server_path() -> Option<PathBuf> {
    if cfg!(feature = "portable") {
        return std::env::current_exe().ok();
    }
    let p = std::env::current_exe().ok()?.parent()?.join(exe_name());
    p.is_file().then_some(p)
}

/// A Windows path in double quotes untouched, a POSIX one in single quotes with only the quote rewritten.
pub fn quoted(path: &str) -> String {
    let windows = path.contains('\\') || path.as_bytes().get(1) == Some(&b':');
    if windows {
        format!("\"{path}\"")
    } else {
        format!("'{}'", path.replace('\'', r"'\''"))
    }
}

/// What to paste for one host.
pub fn setup(host: Host, server: &str, args: &[&str]) -> String {
    let line = std::iter::once(quoted(server)).chain(args.iter().map(|a| a.to_string())).collect::<Vec<_>>().join(" ");
    match host {
        Host::ClaudeCode => format!("claude mcp add --scope user fundacad -- {line}"),
        Host::ClaudeDesktop => {
            let block =
                serde_json::json!({ "mcpServers": { "fundacad": { "command": server, "args": args, "env": {} } } });
            serde_json::to_string_pretty(&block).unwrap_or_default()
        }
        Host::Other => line,
    }
}
