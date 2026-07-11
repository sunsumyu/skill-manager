# skill-manager

**Unified cross-AI-tool skills manager** — discover, install, enable/disable, and sync AI coding agent skills across multiple tools from one TUI.

![TUI screenshot placeholder](docs/tui-screenshot.png)

---

## Features

- **Unified view** — See skills from ZCode, Antigravity, Claude Code, Codex CLI (and any custom tool) in one place
- **Cross-tool install** — Install a skill from one tool into another; frontmatter is translated automatically
- **Enable / disable** — Toggle skills per tool without deleting files
- **Cross-machine sync** — Git-based push/pull keeps your skills fleet in sync
- **Extensible** — Add any AI coding tool (domestic or international) via `config.yaml` with no code changes
- **TUI & CLI** — Full keyboard-navigable terminal UI plus CLI commands for scripting

## Supported Tools

| Tool        | Discovery dir              | Frontmatter format |
|-------------|----------------------------|--------------------|
| ZCode       | `~/.agents/skills/`        | standard           |
| Antigravity | `~/.autohand/skills/`      | standard           |
| Claude Code | `~/.claude/skills/`        | claude             |
| Codex CLI   | `~/.agents/skills/`<br>`<project>/.agents/skills/` | codex    |
| *Custom*    | (user-defined)             | user-selectable    |

## Installation

```bash
# Build from source
git clone <repo-url>
cd skill-manager
cargo build --release

# Optional: add to PATH
cp target/release/skill-manager ~/.local/bin/
```

### Prerequisites

- **Rust 1.77+** (install via [rustup](https://rustup.rs/))
- **libgit2** is statically linked via the `git2` crate — no system dependency needed
- **SQLite** is statically linked via `rusqlite` (bundled feature) — no system dependency needed

## Quick Start

```bash
# Launch the TUI
skill-manager

# List all skills (CLI mode)
skill-manager list

# List skills for a specific tool
skill-manager list --tool zcode

# Search skills
skill-manager list --search review

# Install a skill from ZCode to Claude Code
skill-manager install ask-matt --from zcode --to claude-code

# Uninstall a skill
skill-manager uninstall ask-matt --tool claude-code

# Enable/disable a skill
skill-manager toggle ask-matt --tool zcode --enable false

# Sync skills to another machine
skill-manager sync --push
skill-manager sync --pull
```

## TUI Keyboard Shortcuts

| Key              | Action                        |
|------------------|-------------------------------|
| `q` / `Ctrl+C`   | Quit                          |
| `↓` / `j`        | Move selection down           |
| `↑` / `k`        | Move selection up             |
| `Enter`          | Toggle skill detail view      |
| `/`              | Enter search mode             |
| `Esc`            | Exit search / close detail    |
| `i`              | Install selected skill to a tool |
| `d`              | Toggle enable/disable         |
| `x`              | Uninstall selected skill      |
| `t`              | Cycle tool filter             |
| `r`              | Refresh skills list           |
| `s`              | Trigger sync                  |
| `PgUp` / `PgDn`  | Scroll detail view            |

## Configuration

Config lives at `~/.skill-manager/config.yaml` (auto-created with defaults on first run).

See [`config.example.yaml`](config.example.yaml) for all available options.

## Cross-Machine Sync

1. Set a Git remote in `config.yaml`:
   ```yaml
   git_remote_url: https://github.com/yourname/skills-sync.git
   ```
2. On machine A: `skill-manager sync --push`
3. On machine B: `skill-manager sync --pull`

The sync engine copies all SKILL.md files to the local Git repo (`~/.skill-manager/repo/`),
commits, and pushes. Per-machine metadata (install state, enabled/disabled)
is stored in local SQLite databases and is **not** synced — each machine
maintains its own state.

## Adding Custom Tools

Edit `~/.skill-manager/config.yaml`:

```yaml
custom_tools:
  - name: cursor
    skill_dirs:
      - ~/.cursor/skills/
    frontmatter_schema: standard
  - name: tongyi-lingma
    skill_dirs:
      - ~/.lingma/skills/
    frontmatter_schema: minimal
```

Supported frontmatter schemas: `standard`, `claude`, `codex`, `minimal`.

## Architecture

```
skill-manager/
├── src/
│   ├── main.rs              # Entry point (CLI dispatch / TUI launch)
│   ├── config.rs            # YAML configuration
│   ├── cli.rs               # Clap CLI argument parser
│   ├── core/                # Domain model
│   │   ├── skill.rs         # Skill, Frontmatter, ToolKind, SyncStatus
│   │   ├── registry.rs      # Connector registry & skill discovery
│   │   └── manager.rs       # SkillManager orchestration
│   ├── connector/           # Tool adapters
│   │   ├── traits.rs        # Connector trait
│   │   ├── zcode.rs         # ZCode adapter
│   │   ├── antigravity.rs   # Antigravity adapter
│   │   ├── claude.rs        # Claude Code adapter
│   │   └── codex.rs         # Codex CLI adapter
│   ├── tui/                 # Terminal UI
│   │   ├── app.rs           # App state & event loop
│   │   └── views/           # Skill list & detail views
│   └── sync/                # Sync engine
│       ├── git.rs           # Git push/pull
│       └── store.rs         # SQLite metadata store
├── config.example.yaml
└── README.md
```

### Key Design Decisions

- **Connector trait** — Each tool implements `Connector` (discover, install, uninstall, set_enabled, format translation). Adding a new tool means writing one struct + one impl.
- **Unified Skill model** — A single `Skill` struct with normalized `Frontmatter` bridges all tool formats. Raw frontmatter fields are preserved in a `HashMap` for tool-specific data.
- **Git-based sync** — Skills are files (SKILL.md). Git is the natural sync layer. No proprietary protocol needed.
- **SQLite per machine** — Install state, enable flags, and sync metadata stay local. Only the SKILL.md files (not state) are synced across machines.

## Roadmap

- **v0.1** — Basic discovery & list (ZCode, Antigravity connectors; TUI list view; CLI list)
- **v0.2** — Cross-tool operations (Claude Code, Codex CLI connectors; install/uninstall/toggle; TUI detail view)
- **v0.3** — Cross-machine sync (Git engine; SQLite store; sync status; push/pull)
- **v0.4** — Polish (search/filter; custom tools config; auto-refresh; docs)

## License

MIT
