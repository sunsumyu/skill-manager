use clap::{Parser, Subcommand};

/// Unified cross-AI-tool skills manager.
///
/// Discover, manage, install, and sync skills across ZCode, Antigravity,
/// Claude Code, Codex CLI and other AI coding tools.
#[derive(Parser, Debug)]
#[command(name = "skill-manager", version, author, about)]
pub struct Cli {
    /// Path to config file
    #[arg(short, long, default_value = "")]
    pub config: String,

    /// Subcommand to execute
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Start the TUI (default if no subcommand).
    Tui,

    /// Start the desktop GUI (egui window).
    Gui,

    /// List all discovered skills.
    List {
        /// Filter by tool name (zcode, antigravity, claude, codex, etc.)
        #[arg(short, long)]
        tool: Option<String>,

        /// Search query
        #[arg(short, long)]
        search: Option<String>,
    },

    /// Install a skill to a target tool.
    Install {
        /// Skill name to install.
        name: String,
        /// Source tool.
        #[arg(short, long)]
        from: Option<String>,
        /// Target tool.
        #[arg(short, long)]
        to: String,
    },

    /// Uninstall a skill from a tool.
    Uninstall {
        /// Skill name to uninstall.
        name: String,
        /// Tool to uninstall from.
        #[arg(short, long)]
        tool: String,
    },

    /// Toggle enable/disable for a skill.
    Toggle {
        /// Skill name.
        name: String,
        /// Tool.
        #[arg(short, long)]
        tool: String,
        /// Enable (true) or disable (false).
        #[arg(short, long)]
        enable: bool,
    },

    /// Sync skills to/from remote git repository.
    Sync {
        /// Push local skills to remote.
        #[arg(long)]
        push: bool,
        /// Pull remote skills to local.
        #[arg(long)]
        pull: bool,
    },

    /// Initialize configuration and sync repo.
    Init,
}
