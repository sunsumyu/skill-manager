mod cli;
mod config;
mod connector;
mod core;
mod gui;
mod sync;
mod tui;

use clap::Parser;
use eframe::egui;
use std::path::PathBuf;
use std::str::FromStr;
use tracing_subscriber::EnvFilter;

use crate::cli::{Cli, Command};
use crate::config::Config;
use crate::core::manager::SkillManager;
use crate::core::registry::Registry;
use crate::core::skill::ToolKind;
use crate::core::utils::truncate_str;
use std::sync::Arc;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Initialize tracing
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    // Parse CLI arguments
    let cli = Cli::parse();

    // Load config
    let config_path = if cli.config.is_empty() {
        Config::default_path()
    } else {
        PathBuf::from(&cli.config)
    };
    let config = Config::load(&config_path);

    // Handle subcommand. GUI runs directly on the main thread (winit requires
    // main thread on Windows); CLI/TUI commands use a dedicated runtime.
    match &cli.command {
        Some(Command::Gui) => run_gui(config.clone(), config_path)?,
        Some(cmd) => {
            let rt = tokio::runtime::Runtime::new()?;
            rt.block_on(handle_command(cmd, &config, &config_path))?;
        }
        None => {
            let rt = tokio::runtime::Runtime::new()?;
            rt.block_on(run_tui(config))?;
        }
    }

    Ok(())
}

async fn handle_command(cmd: &Command, config: &Config, config_path: &PathBuf) -> Result<(), Box<dyn std::error::Error>> {
    match cmd {
        Command::Tui => run_tui(config.clone()).await?,
        Command::Gui => run_gui(config.clone(), config_path.clone())?,
        Command::List { tool, search } => {
            let registry = Arc::new(Registry::new(config));
            let manager = SkillManager::new(registry);
            let skills = manager.discover_all().await?;

            let filtered: Vec<_> = skills
                .into_iter()
                .filter(|s| {
                    if let Some(t) = tool {
                        if s.source_tool.to_string().to_lowercase() != t.to_lowercase() {
                            return false;
                        }
                    }
                    if let Some(q) = search {
                        if !s.matches(q) {
                            return false;
                        }
                    }
                    true
                })
                .collect();

            if filtered.is_empty() {
                println!("No skills found.");
            } else {
                println!(
                    "{:<4} {:<30} {:<12} {:<8} {}",
                    "#", "Name", "Tool", "Status", "Description"
                );
                println!("{}", "-".repeat(100));
                for (i, skill) in filtered.iter().enumerate() {
                    let status = if skill.enabled { "enabled" } else { "disabled" };
                    let desc = truncate_str(&skill.description, 55);
                    println!(
                        "{:<4} {:<30} {:<12} {:<8} {}",
                        i + 1,
                        skill.name,
                        skill.source_tool.display_name(),
                        status,
                        desc
                    );
                }
            }
        }
        Command::Install { name, from, to } => {
            let registry = Arc::new(Registry::new(config));
            let manager = SkillManager::new(registry);
            let skills = manager.discover_all().await?;

            let target_tool = ToolKind::from_str(to)
                .map_err(|e| format!("Invalid target tool '{}': {}", to, e))?;

            let source = skills.iter().find(|s| {
                s.name == *name
                    && from.as_ref().map_or(true, |f| {
                        s.source_tool.to_string().to_lowercase() == f.to_lowercase()
                    })
            });

            match source {
                Some(skill) => {
                    manager.install_to(skill, &target_tool).await?;
                    println!(
                        "✓ Installed '{}' from {} to {}",
                        name,
                        skill.source_tool.display_name(),
                        target_tool.display_name()
                    );
                }
                None => {
                    eprintln!("Skill '{}' not found", name);
                    std::process::exit(1);
                }
            }
        }
        Command::Uninstall { name, tool } => {
            let registry = Arc::new(Registry::new(config));
            let manager = SkillManager::new(registry);

            let tool_kind = ToolKind::from_str(tool)
                .map_err(|e| format!("Invalid tool '{}': {}", tool, e))?;

            manager.uninstall_from(name, &tool_kind).await?;
            println!("✓ Uninstalled '{}' from {}", name, tool_kind.display_name());
        }
        Command::Toggle { name, tool, enable } => {
            let registry = Arc::new(Registry::new(config));
            let manager = SkillManager::new(registry);

            let tool_kind = ToolKind::from_str(tool)
                .map_err(|e| format!("Invalid tool '{}': {}", tool, e))?;

            manager.toggle_enabled(name, &tool_kind, *enable).await?;
            println!(
                "✓ {} '{}' on {}",
                if *enable { "Enabled" } else { "Disabled" },
                name,
                tool_kind.display_name()
            );
        }
        Command::Sync { push, pull } => {
            let sync = crate::sync::GitSync::new(
                config.sync_repo_path.clone(),
                config.git_remote_url.clone(),
                config.ssh_key_path.clone(),
            );
            sync.init()?;
            if *push {
                // Collect all skills from all connectors
                let registry = Arc::new(Registry::new(config));
                let rt = tokio::runtime::Runtime::new()?;
                let skills = rt.block_on(async {
                    registry.discover_all().await
                })?;

                // Build list of (name, source_path) for sync
                let skill_paths: Vec<(String, PathBuf)> = skills
                    .into_iter()
                    .map(|s| (s.name, s.source_path))
                    .collect();

                sync.push(&skill_paths)?;
                println!("✓ Skills pushed to sync repo");
            }
            if *pull {
                // Collect all target directories from connectors
                let home = std::env::var("HOME")
                    .or_else(|_| std::env::var("USERPROFILE"))
                    .unwrap_or_else(|_| ".".to_string());
                let home_path = std::path::PathBuf::from(home);
                let target_dirs: Vec<PathBuf> = vec![
                    // ZCode user skills
                    home_path.join(".agents").join("skills"),
                    // Antigravity user skills
                    home_path.join(".autohand").join("skills"),
                    // Claude Code
                    home_path.join(".claude").join("skills"),
                    // Codex CLI
                    home_path.join(".agents").join("skills"),
                ];
                sync.pull(&target_dirs)?;
                println!("✓ Skills pulled from sync repo");
            }
        }
        Command::Init => {
            // Create config directory
            let config_dir = config_path
                .parent()
                .ok_or_else(|| "Invalid config path")?;
            std::fs::create_dir_all(config_dir)?;

            // Save default config
            config.save(&config_path)?;
            println!("✓ Config created at {}", config_path.display());

            // Initialize sync repo
            let sync = crate::sync::GitSync::new(
                config.sync_repo_path.clone(),
                config.git_remote_url.clone(),
                config.ssh_key_path.clone(),
            );
            sync.init()?;
            println!("✓ Sync repo initialized");

            // Initialize store
            let mut store = crate::sync::Store::new(config.db_path.clone());
            store.init()?;
            println!("✓ Metadata store initialized");
        }
    }

    Ok(())
}

async fn run_tui(config: Config) -> Result<(), Box<dyn std::error::Error>> {
    let mut app = crate::tui::app::App::new(config);
    app.run().await?;
    Ok(())
}

fn run_gui(config: Config, config_path: PathBuf) -> Result<(), Box<dyn std::error::Error>> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1000.0, 700.0])
            .with_title("Skill Manager"),
        ..Default::default()
    };
    let app = crate::gui::app::GuiApp::new(config, config_path);
    eframe::run_native(
        "Skill Manager",
        options,
        Box::new(|_cc| Ok(Box::new(app))),
    )?;
    Ok(())
}
