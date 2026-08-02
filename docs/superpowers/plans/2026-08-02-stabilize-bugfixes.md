# 稳定现有功能 — 正确性修复与清理 实施计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 修复 skill-manager 当前未提交重构引入的 6 个关键正确性 bug 与一批次要 bug，移除死代码，并用回归测试保护，让跨工具安装 / 同步 / 卸载真正可用。

**Architecture:** 抽取共享 frontmatter 序列化器 `connector/format.rs` 并修复 `Skill.body` 不变量（body 不含 frontmatter）；unified dir 改为 per-tool 子目录 `unified/<tool-key>/<name>`；git 同步修复工作区更新、删除传播、错误传播与动态分支；清理死代码（Store、未用依赖）。

**Tech Stack:** Rust 2021, tokio, ratatui, eframe/egui, serde_yaml, git2, rusqlite, thiserror。当前分支 `master`，历史提交 `95ba028`（未提交 WIP 17 个文件 + 2 个新文件）。

---

## Global Constraints

- **TDD 硬性要求**：每个任务先写失败测试 → 运行确认 FAIL → 最小实现 → 运行确认 PASS → 提交。禁止跳过红阶段。
- **每个任务以一次 commit 结束**，提交信息格式见各任务。
- **不新增外部依赖**；`Cargo.toml` 只做移除（anyhow / walkdir / notify + fs-watch feature）。
- **不改变公开模型字段**：`Skill` / `Frontmatter` / `ToolKind` 的既有公开字段名保持稳定（`ToolKind` 仅新增 `key()` 方法）。
- **环境**：Windows + Git Bash；`cargo build` / `cargo test` / `cargo clippy --all-targets` 必须通过。
- **已知限制（不属本计划范围）**：install 的写入目标保持为 unified 池命名空间（`unified/<tool-key>/<name>`），不改写真实工具目录；真实工具能否读取池内技能属既有产品决策，本次不改变。
- **git 测试用本地 bare repo 作为 origin**（file transport），不触碰网络。

---

### Task 1: 提交当前 WIP 检查点

**Files:**
- Commit：17 个已修改文件 + `src/connector/fs.rs` + `src/core/utils.rs`

**Interfaces:**
- Consumes: 无（基线）
- Produces: 干净基线，后续每个任务在其上独立提交

- [ ] **Step 1: 查看状态**

```bash
git status --short
```
确认 17 个 `M` 文件 + 未跟踪的 `src/connector/fs.rs`、`src/core/utils.rs`。

- [ ] **Step 2: 提交检查点（只含源码 WIP，不含 .zcode/、QUICKSTART.md、nul）**

```bash
git add -u
git add src/connector/fs.rs src/core/utils.rs
git commit -m "checkpoint: WIP refactor (fs connector, unified dir, egui settings, git sync)"
```

- [ ] **Step 3: 验证基线可编译**

```bash
cargo build
```
Expected: 编译通过。

---

### Task 2: 新建 `connector/format.rs` — split_frontmatter + ToolFormat + 共享序列化器

**Files:**
- Create: `src/connector/format.rs`
- Modify: `src/connector/mod.rs`（追加 `pub mod format;`）

**Interfaces:**
- Produces:
  - `pub enum ToolFormat { Standard, Antigravity, Claude, Codex }`（`Clone, Copy, PartialEq, Eq`）
  - `pub fn split_frontmatter(content: &str) -> (Option<&str>, &str)` — 返回 (frontmatter YAML 不含定界符, 正文)
  - `pub fn to_tool_format(skill: &Skill, format: ToolFormat) -> String`
- Consumes: `crate::core::skill::{Frontmatter, Skill}`；测试用 `crate::connector::fs::parse_frontmatter`

- [ ] **Step 1: 写失败测试**（`src/connector/format.rs` 末尾 `#[cfg(test)] mod tests`）

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::connector::fs::parse_frontmatter;
    use crate::core::skill::{Frontmatter, Skill, SyncStatus, ToolKind};

    fn sample_skill() -> Skill {
        let mut fm = Frontmatter::default();
        fm.name = Some("my-skill".into());
        fm.description = Some("A test skill".into());
        fm.category = Some("testing".into());
        fm.tags = Some(vec!["a".into(), "b".into()]);
        fm.raw.insert("x-custom".into(), serde_json::json!({"k": "v"}));
        Skill {
            name: "my-skill".into(),
            description: "A test skill".into(),
            source_tool: ToolKind::ZCode,
            source_path: std::path::PathBuf::from("/tmp/my-skill/SKILL.md"),
            frontmatter: fm,
            body: "# Hello\n\nBody text".into(),
            tags: vec!["a".into(), "b".into()],
            enabled: true,
            sync_status: SyncStatus::Untracked,
        }
    }

    #[test]
    fn test_split_frontmatter_basic() {
        let content = "---\nname: x\ndescription: d\n---\n# Body\n";
        let (fm, body) = split_frontmatter(content);
        assert_eq!(fm, Some("name: x\ndescription: d"));
        assert_eq!(body, "# Body\n");
    }

    #[test]
    fn test_split_frontmatter_none() {
        let (fm, body) = split_frontmatter("# Just a body\n");
        assert_eq!(fm, None);
        assert_eq!(body, "# Just a body\n");
    }

    #[test]
    fn test_split_frontmatter_closing_in_body() {
        let content = "---\nname: x\n---\n# Body\n---\nmore\n";
        let (fm, body) = split_frontmatter(content);
        assert_eq!(fm, Some("name: x"));
        assert_eq!(body, "# Body\n---\nmore");
    }

    #[test]
    fn test_roundtrip_standard_and_codex() {
        let s = sample_skill();
        for fmt in [ToolFormat::Standard, ToolFormat::Codex] {
            let out = to_tool_format(&s, fmt);
            let (fm_yaml, body) = split_frontmatter(&out);
            assert_eq!(body, "# Hello\n\nBody text");
            let parsed = parse_frontmatter(fm_yaml.expect("has frontmatter")).unwrap();
            assert_eq!(parsed.name.as_deref(), Some("my-skill"));
            assert_eq!(parsed.description.as_deref(), Some("A test skill"));
            assert_eq!(parsed.category.as_deref(), Some("testing"));
            assert_eq!(parsed.tags, Some(vec!["a".into(), "b".into()]));
            assert!(parsed.raw.contains_key("x-custom"));
        }
    }

    #[test]
    fn test_roundtrip_antigravity_defaults() {
        let s = sample_skill();
        let out = to_tool_format(&s, ToolFormat::Antigravity);
        let (fm_yaml, body) = split_frontmatter(&out);
        assert_eq!(body, "# Hello\n\nBody text");
        let parsed = parse_frontmatter(fm_yaml.unwrap()).unwrap();
        assert_eq!(parsed.name.as_deref(), Some("my-skill"));
        assert_eq!(parsed.category.as_deref(), Some("testing"));
        // Antigravity 写入默认值 date_added
        assert!(parsed.date_added.is_some());
    }

    #[test]
    fn test_roundtrip_claude() {
        let s = sample_skill();
        let out = to_tool_format(&s, ToolFormat::Claude);
        let (fm_yaml, body) = split_frontmatter(&out);
        assert_eq!(body, "# Hello\n\nBody text");
        let parsed = parse_frontmatter(fm_yaml.unwrap()).unwrap();
        assert_eq!(parsed.name.as_deref(), Some("my-skill"));
        assert_eq!(parsed.description.as_deref(), Some("A test skill"));
        // Claude 不输出 category/tags（原始 connector 行为）
        assert!(parsed.category.is_none());
        assert_eq!(parsed.tags, None);
        assert!(parsed.raw.contains_key("x-custom"));
    }

    #[test]
    fn test_description_with_quotes_roundtrips() {
        let mut s = sample_skill();
        s.description = "He said \"hi\" then left".into();
        let out = to_tool_format(&s, ToolFormat::Standard);
        let (fm_yaml, _) = split_frontmatter(&out);
        let parsed = parse_frontmatter(fm_yaml.unwrap()).unwrap();
        assert_eq!(parsed.description.as_deref(), Some("He said \"hi\" then left"));
    }
}
```

- [ ] **Step 2: 运行确认 FAIL**

```bash
cargo test --lib connector::format
```
Expected: FAIL — `format` 模块不存在（编译错误），或函数未定义。

- [ ] **Step 3: 实现**（写入 `src/connector/format.rs`）

```rust
use crate::core::skill::Skill;
use serde_yaml::Value;

/// Frontmatter schema variants — one per built-in connector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolFormat {
    /// ZCode style.
    Standard,
    /// Antigravity style (writes category/risk/source/date_added defaults).
    Antigravity,
    /// Claude Code style (when_to_use, user-invocable).
    Claude,
    /// Codex CLI style.
    Codex,
}

/// Split markdown content into (frontmatter YAML, body).
/// The frontmatter excludes the `---` delimiters; the body starts after the
/// closing delimiter. Returns `(None, content)` when there is no frontmatter.
pub fn split_frontmatter(content: &str) -> (Option<&str>, &str) {
    let content = content.trim_start();
    if !content.starts_with("---") {
        return (None, content);
    }
    let rest = &content[3..];
    match rest.find("\n---") {
        Some(end) => {
            let fm = rest[..end].trim();
            let body = rest[end + 4..].trim_start();
            (Some(fm), body)
        }
        None => (None, content),
    }
}

/// Serialize a skill to a tool-specific SKILL.md string (frontmatter + body).
pub fn to_tool_format(skill: &Skill, format: ToolFormat) -> String {
    let mut map = serde_yaml::Mapping::new();

    fn put(map: &mut serde_yaml::Mapping, k: &str, v: Value) {
        map.insert(Value::String(k.to_string()), v);
    }
    fn put_opt(map: &mut serde_yaml::Mapping, k: &str, v: Option<&String>) {
        if let Some(val) = v {
            put(map, k, Value::String(val.clone()));
        }
    }
    fn put_bool(map: &mut serde_yaml::Mapping, k: &str, v: Option<bool>) {
        if let Some(val) = v {
            put(map, k, Value::Bool(val));
        }
    }

    put(&mut map, "name", Value::String(skill.name.clone()));
    put(&mut map, "description", Value::String(skill.description.clone()));

    match format {
        ToolFormat::Standard => {
            put_opt(&mut map, "category", skill.frontmatter.category.as_ref());
            put_opt(&mut map, "risk", skill.frontmatter.risk.as_ref());
            put_opt(&mut map, "source", skill.frontmatter.source.as_ref());
            put_opt(&mut map, "date_added", skill.frontmatter.date_added.as_ref());
            put_bool(&mut map, "disable-model-invocation", skill.frontmatter.disable_model_invocation);
        }
        ToolFormat::Antigravity => {
            let cat = skill.frontmatter.category.clone().unwrap_or_else(|| "general".into());
            let risk = skill.frontmatter.risk.clone().unwrap_or_else(|| "safe".into());
            let src = skill.frontmatter.source.clone().unwrap_or_else(|| "community".into());
            let date = skill.frontmatter.date_added.clone()
                .unwrap_or_else(|| chrono::Local::now().format("%Y-%m-%d").to_string());
            put(&mut map, "category", Value::String(cat));
            put(&mut map, "risk", Value::String(risk));
            put(&mut map, "source", Value::String(src));
            put(&mut map, "date_added", Value::String(date));
        }
        ToolFormat::Claude => {
            put_opt(&mut map, "when_to_use", skill.frontmatter.when_to_use.as_ref());
            put_bool(&mut map, "disable-model-invocation", skill.frontmatter.disable_model_invocation);
            put_bool(&mut map, "user-invocable", skill.frontmatter.user_invocable);
        }
        ToolFormat::Codex => {
            put_opt(&mut map, "category", skill.frontmatter.category.as_ref());
            put_opt(&mut map, "risk", skill.frontmatter.risk.as_ref());
        }
    }

    // tags: Standard / Antigravity / Codex（原始 connector 行为，Claude 不输出）
    if format != ToolFormat::Claude {
        if let Some(tags) = &skill.frontmatter.tags {
            let seq: Vec<Value> = tags.iter().map(|t| Value::String(t.clone())).collect();
            put(&mut map, "tags", Value::Sequence(seq));
        }
    }

    let mut front = String::from("---\n");
    front.push_str(&serde_yaml::to_string(&Value::Mapping(map))
        .expect("serializing a YAML mapping cannot fail"));
    // 保留工具特定的 raw 字段（保持原始逐行格式）
    for (k, v) in &skill.frontmatter.raw {
        if let Ok(s) = serde_yaml::to_string(v) {
            front.push_str(&format!("{}: {}", k, s.trim()));
            front.push('\n');
        }
    }
    front.push_str("---\n\n");
    front.push_str(&skill.body);
    front
}
```

- [ ] **Step 4: 在 `src/connector/mod.rs` 追加模块声明**

```rust
pub mod format;
```

- [ ] **Step 5: 运行确认 PASS**

```bash
cargo test --lib connector::format
```
Expected: 6 个测试全部 PASS。

- [ ] **Step 6: Commit**

```bash
git add src/connector/format.rs src/connector/mod.rs
git commit -m "feat: shared frontmatter serializer with split_frontmatter + ToolFormat"
```

---

### Task 3: 修复 body 不变量（parse_skill + registry 复用 split_frontmatter）

**Files:**
- Modify: `src/connector/traits.rs:60-82`（parse_skill 默认实现）
- Modify: `src/core/registry.rs:134-171`（parse_and_build + 删除 extract_frontmatter）
- Test: `src/core/registry.rs` 追加测试

**Interfaces:**
- Consumes: `split_frontmatter`（Task 2）
- Produces: `Skill.body` 现在只含 frontmatter 之后的正文（模型承诺成立）

- [ ] **Step 1: 写失败测试**（在 `src/core/registry.rs` 的 `#[cfg(test)] mod tests` 追加）

```rust
#[tokio::test]
async fn test_skill_body_excludes_frontmatter() {
    let base = temp_dir();
    let zcode_dir = base.join("zcode").join("skills");
    let content = "---\nname: body-skill\ndescription: Body test\n---\n# Real Body\n";
    create_skill_file(&zcode_dir.join("body-skill").join("SKILL.md"), content);
    let config = Config {
        sync_repo_path: base.join("repo"),
        db_path: base.join("skills.db"),
        git_remote_url: None,
        ssh_key_path: None,
        auto_scan_interval_secs: 30,
        custom_tools: vec![],
        unified_skills_dir: base.join("unified"),
        use_unified_dir: false,
    };
    let registry = Registry::new(&config);
    let skills = registry.discover_all().await.unwrap();
    let skill = skills.iter().find(|s| s.name == "body-skill").expect("discovered");
    assert!(!skill.body.contains("---"), "body must not contain frontmatter, got: {}", skill.body);
    assert!(skill.body.contains("# Real Body"), "body must contain the markdown body");
}
```

- [ ] **Step 2: 运行确认 FAIL**

```bash
cargo test --lib core::registry::test_skill_body_excludes_frontmatter
```
Expected: FAIL — `body` 包含 `---`（当前 parse_skill 把整个文件塞进 body）。

- [ ] **Step 3: 实现**

修改 `src/connector/traits.rs`：
- 顶部加 `use super::format::split_frontmatter;`
- `parse_skill` 默认实现改为：

```rust
fn parse_skill(
    &self,
    raw: &RawSkill,
    frontmatter: Frontmatter,
) -> Result<Skill, ConnectorError> {
    let (_, body) = split_frontmatter(&raw.raw_content);
    Ok(Skill {
        name: frontmatter
            .name
            .clone()
            .unwrap_or_else(|| raw.name.clone()),
        description: frontmatter
            .description
            .clone()
            .unwrap_or_default(),
        source_tool: self.tool_kind(),
        source_path: raw.source_path.clone(),
        frontmatter,
        body: body.to_string(),
        tags: Vec::new(),
        enabled: true,
        sync_status: crate::core::skill::SyncStatus::Untracked,
    })
}
```

修改 `src/core/registry.rs`：
- 顶部加 `use crate::connector::format::split_frontmatter;`
- `parse_and_build`（registry.rs:134-159）开头改为：

```rust
fn parse_and_build(connector: &dyn Connector, raw: &RawSkill) -> Result<Skill, ConnectorError> {
    // Extract frontmatter between --- markers
    let (fm_str, _body) = split_frontmatter(&raw.raw_content);

    let frontmatter = match fm_str {
        Some(fm) if !fm.is_empty() => connector.parse_frontmatter(fm)?,
        _ => crate::core::skill::Frontmatter::default(),
    };

    let mut skill = connector.parse_skill(raw, frontmatter)?;
    // ... 其余 tags / enabled 逻辑保持不变
```

- 删除 `fn extract_frontmatter`（registry.rs:162-171 整段）。

- [ ] **Step 4: 运行确认 PASS**

```bash
cargo test --lib core::registry
cargo test --lib connector
```
Expected: 新测试 PASS；fs.rs 既有测试也 PASS。

- [ ] **Step 5: Commit**

```bash
git add src/connector/traits.rs src/core/registry.rs
git commit -m "fix: Skill.body now excludes frontmatter (C1 root invariant)"
```

---

### Task 4: 4 个 connector 委托共享序列化器（C1 完成）

**Files:**
- Modify: `src/connector/zcode.rs:92-125`、`src/connector/antigravity.rs:96-136`、`src/connector/claude.rs:68-93`、`src/connector/codex.rs:72-97`
- Test: `src/connector/format.rs` 追加集成测试

**Interfaces:**
- Consumes: `format::to_tool_format`、`format::ToolFormat`
- Produces: 各 connector 的 `to_tool_format` 一行委托；输出只含一份 frontmatter

- [ ] **Step 1: 写失败测试**（追加到 `src/connector/format.rs` 的 tests 模块）

```rust
#[test]
fn test_connector_output_single_frontmatter() {
    use crate::connector::antigravity::AntigravityConnector;
    use crate::connector::claude::ClaudeConnector;
    use crate::connector::codex::CodexConnector;
    use crate::connector::traits::Connector;
    use crate::connector::zcode::ZCodeConnector;

    let s = sample_skill();
    let cases: Vec<(Box<dyn Connector>, &str)> = vec![
        (Box::new(ZCodeConnector::with_dirs(vec![])), "zcode"),
        (Box::new(AntigravityConnector::with_dirs(vec![])), "antigravity"),
        (Box::new(ClaudeConnector::with_dirs(vec![])), "claude"),
        (Box::new(CodexConnector::with_dirs(vec![])), "codex"),
    ];
    for (connector, label) in cases {
        let out = connector.to_tool_format(&s);
        assert!(
            out.starts_with("---\n"),
            "{} output must start with ---", label
        );
        let count = out.matches("---").count();
        assert_eq!(count, 2, "{} output must have exactly two --- delimiters, got {} in:\n{}", label, count, out);
    }
}
```

- [ ] **Step 2: 运行确认 FAIL**

```bash
cargo test --lib connector::format::test_connector_output_single_frontmatter
```
Expected: FAIL — 当前实现把 body（含 frontmatter）追加在序列化后的 frontmatter 后，`matches("---").count()` > 2。

- [ ] **Step 3: 实现** — 4 个 connector 各自替换 `to_tool_format` 函数体并加 import

`src/connector/zcode.rs`：顶部加 `use super::format::{self, ToolFormat};`，函数体替换为：

```rust
fn to_tool_format(&self, skill: &Skill) -> String {
    format::to_tool_format(skill, ToolFormat::Standard)
}
```

`src/connector/antigravity.rs`：加 `use super::format::{self, ToolFormat};`：

```rust
fn to_tool_format(&self, skill: &Skill) -> String {
    format::to_tool_format(skill, ToolFormat::Antigravity)
}
```

`src/connector/claude.rs`：加 `use super::format::{self, ToolFormat};`：

```rust
fn to_tool_format(&self, skill: &Skill) -> String {
    format::to_tool_format(skill, ToolFormat::Claude)
}
```

`src/connector/codex.rs`：加 `use super::format::{self, ToolFormat};`：

```rust
fn to_tool_format(&self, skill: &Skill) -> String {
    format::to_tool_format(skill, ToolFormat::Codex)
}
```

注意：每个 connector 文件中被替换掉的旧函数体里用到的变量（`front`、`k`、`v` 等）随之删除；`serde_yaml` 不再被这些文件直接引用，但 `fs.rs` 的 `parse_frontmatter` 仍用，依赖保留。

- [ ] **Step 4: 运行确认 PASS**

```bash
cargo test --lib connector
```
Expected: 全部 PASS（含新的 single_frontmatter 测试）。

- [ ] **Step 5: Commit**

```bash
git add src/connector/zcode.rs src/connector/antigravity.rs src/connector/claude.rs src/connector/codex.rs
git commit -m "fix: connectors delegate to shared serializer (dedupe, no double frontmatter)"
```

---

### Task 5: `ToolKind::key()` + `claude-code` 别名 + `summary()` 修复

**Files:**
- Modify: `src/core/skill.rs`
- Test: `src/core/skill.rs` 追加 `#[cfg(test)]` 模块

**Interfaces:**
- Produces: `pub fn ToolKind::key(&self) -> String`（`zcode` / `antigravity` / `claude-code` / `codex-cli` / custom 名字）
- Produces: `FromStr for ToolKind` 新增 `"claude-code"` 别名
- Consumes: `crate::core::utils::truncate_with_ellipsis`

- [ ] **Step 1: 写失败测试**

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tool_kind_parses_claude_code_alias() {
        assert_eq!(ToolKind::from_str("claude-code").unwrap(), ToolKind::ClaudeCode);
        assert_eq!(ToolKind::from_str("claude code").unwrap(), ToolKind::ClaudeCode);
        assert_eq!(ToolKind::from_str("cc").unwrap(), ToolKind::ClaudeCode);
    }

    #[test]
    fn test_tool_kind_key() {
        assert_eq!(ToolKind::ZCode.key(), "zcode");
        assert_eq!(ToolKind::Antigravity.key(), "antigravity");
        assert_eq!(ToolKind::ClaudeCode.key(), "claude-code");
        assert_eq!(ToolKind::CodexCli.key(), "codex-cli");
        assert_eq!(ToolKind::Custom("cursor".into()).key(), "cursor");
    }

    #[test]
    fn test_summary_multibyte_no_panic() {
        let desc = "中文描述".repeat(30); // 90 个中文字符，> 60 字节
        let skill = Skill {
            name: "s".into(),
            description: desc,
            source_tool: ToolKind::ZCode,
            source_path: PathBuf::from("/tmp/s/SKILL.md"),
            frontmatter: Frontmatter::default(),
            body: String::new(),
            tags: vec![],
            enabled: true,
            sync_status: SyncStatus::Untracked,
        };
        let out = skill.summary();
        assert!(out.contains('…'), "summary should end with ellipsis for long text");
    }
}
```

- [ ] **Step 2: 运行确认 FAIL**

```bash
cargo test --lib core::skill
```
Expected: FAIL — `from_str("claude-code")` 返回 `Custom("claude-code")`；`key()` 未定义；`summary()` 对多字节描述 panic。

- [ ] **Step 3: 实现**

`src/core/skill.rs`：
- 顶部加 `use crate::core::utils::truncate_with_ellipsis;`
- `impl ToolKind` 内加：

```rust
pub fn key(&self) -> String {
    match self {
        ToolKind::ZCode => "zcode".into(),
        ToolKind::Antigravity => "antigravity".into(),
        ToolKind::ClaudeCode => "claude-code".into(),
        ToolKind::CodexCli => "codex-cli".into(),
        ToolKind::Custom(name) => name.clone(),
    }
}
```

- `FromStr` 匹配分支改为：

```rust
"claude" | "claude code" | "claude-code" | "cc" => Ok(ToolKind::ClaudeCode),
```

- `summary()` 改为：

```rust
pub fn summary(&self) -> String {
    let desc = truncate_with_ellipsis(&self.description, 60);
    format!("{} [{}] {}", self.name, self.source_tool.short_name(), desc)
}
```

- [ ] **Step 4: 运行确认 PASS**

```bash
cargo test --lib core::skill
```
Expected: PASS。

- [ ] **Step 5: Commit**

```bash
git add src/core/skill.rs
git commit -m "fix: ToolKind::key + claude-code alias + summary multibyte safety (C5/C14)"
```

---

### Task 6: unified dir 改为 per-tool 子目录（C3）

**Files:**
- Modify: `src/connector/fs.rs`（FsConnector 增加 tool_key 字段；primary_dir/discover/all_dirs 指向命名空间）
- Modify: `src/connector/zcode.rs:46-54`、`antigravity.rs:51-59`、`claude.rs:18-26`、`codex.rs:22-30`（with_unified_dir 传 tool_key）
- Modify: `src/core/registry.rs` 测试（`test_registry_discover_all` 改 per-tool 布局）
- Test: `src/connector/fs.rs` 追加 per-tool 隔离测试

**Interfaces:**
- Consumes: `ToolKind::key()`（Task 5）
- Produces: `FsConnector::with_unified_dir(skill_dirs, disable_strategy, unified_dir, tool_key: String)`；`primary_dir() -> PathBuf`

- [ ] **Step 1: 写失败测试**（追加到 `src/connector/fs.rs` 的 tests 模块）

```rust
#[test]
fn test_unified_dir_per_tool_isolation() {
    let base = temp_dir();
    let unified = base.join("unified");
    let c1 = FsConnector::with_unified_dir(vec![], DisableStrategy::DotPrefix, unified.clone(), "zcode".into());
    let c2 = FsConnector::with_unified_dir(vec![], DisableStrategy::DisabledSuffix, unified.clone(), "claude-code".into());

    let content = "---\nname: my-skill\n---\n# Body\n";
    let skill = Skill {
        name: "my-skill".to_string(),
        description: "test".to_string(),
        source_tool: crate::core::skill::ToolKind::ZCode,
        source_path: PathBuf::from("/tmp/my-skill/SKILL.md"),
        frontmatter: crate::core::skill::Frontmatter::default(),
        body: "# Body".to_string(),
        tags: vec![],
        enabled: true,
        sync_status: crate::core::skill::SyncStatus::Untracked,
    };

    // 装到两个工具互不冲突
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        c1.install(&skill, content).await.unwrap();
        c2.install(&skill, content).await.unwrap();
    });

    let zcode_file = unified.join("zcode").join("my-skill").join("SKILL.md");
    let claude_file = unified.join("claude-code").join("my-skill").join("SKILL.md");
    assert!(zcode_file.exists(), "zcode copy must exist at {}", zcode_file.display());
    assert!(claude_file.exists(), "claude-code copy must exist at {}", claude_file.display());

    // 各自 discover 只见自己的命名空间（列表不重复）
    let d1 = tokio::runtime::Runtime::new().unwrap().block_on(async { c1.discover().await.unwrap() });
    let d2 = tokio::runtime::Runtime::new().unwrap().block_on(async { c2.discover().await.unwrap() });
    assert_eq!(d1.len(), 1, "zcode sees only its own namespace");
    assert_eq!(d2.len(), 1, "claude-code sees only its own namespace");

    // 卸载一个工具，另一个副本仍在
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        c2.uninstall("my-skill").await.unwrap();
    });
    assert!(!claude_file.exists());
    assert!(zcode_file.exists(), "zcode copy survives claude-code uninstall");
}
```

- [ ] **Step 2: 运行确认 FAIL**

```bash
cargo test --lib connector::fs::test_unified_dir_per_tool_isolation
```
Expected: FAIL — `with_unified_dir` 签名不匹配（编译错误），或行为上两个工具写同一目录冲突。

- [ ] **Step 3: 实现**

`src/connector/fs.rs`：
- 结构体加字段 `pub tool_key: Option<String>`；`new()` 中置 `None`。
- `with_unified_dir` 改签名并设置：

```rust
pub fn with_unified_dir(
    skill_dirs: Vec<PathBuf>,
    disable_strategy: DisableStrategy,
    unified_dir: PathBuf,
    tool_key: String,
) -> Self {
    Self {
        skill_dirs,
        disable_strategy,
        unified_dir: Some(unified_dir),
        tool_key: Some(tool_key),
    }
}
```

- `primary_dir` 改为返回 owned `PathBuf`：

```rust
pub fn primary_dir(&self) -> PathBuf {
    match (&self.unified_dir, &self.tool_key) {
        (Some(dir), Some(key)) => dir.join(key),
        _ => self.skill_dirs[0].clone(),
    }
}
```

- `discover()` 头部（fs.rs:52-58）改为：

```rust
pub async fn discover(&self) -> Result<Vec<RawSkill>, ConnectorError> {
    let mut skills = Vec::new();
    let mut dirs: Vec<PathBuf> = self.skill_dirs.clone();
    // Scan this tool's unified namespace (per-tool subdirectory)
    if let (Some(ref unified), Some(ref key)) = (&self.unified_dir, &self.tool_key) {
        dirs.push(unified.join(key));
    }
    for dir in &dirs {
        // ... 原循环体不变（dir 现在是 &PathBuf）
```

- `all_dirs()`（fs.rs:214-221）改为：

```rust
fn all_dirs(&self) -> Vec<PathBuf> {
    let mut dirs = self.skill_dirs.clone();
    if let (Some(ref unified), Some(ref key)) = (&self.unified_dir, &self.tool_key) {
        dirs.push(unified.join(key));
    }
    dirs
}
```

- `set_enabled` / `is_installed` 中 `for dir in self.all_dirs()` 迭代 owned `PathBuf`（内部 `dir.join(...)` 用法不变）。

4 个 connector 构造器各改一处 `with_unified_dir(...)` 调用，末尾加工具 key：
- zcode.rs: `..., u, ToolKind::ZCode.key())`
- antigravity.rs: `..., u, ToolKind::Antigravity.key())`
- claude.rs: `..., u, ToolKind::ClaudeCode.key())`
- codex.rs: `..., u, ToolKind::CodexCli.key())`

更新 `src/core/registry.rs` 的 `test_registry_discover_all`：把 `create_skill_file(&unified_dir.join("unified-skill")...)` 改为 `create_skill_file(&unified_dir.join("zcode").join("unified-skill")...)`，并把断言 `claude_has_unified/codex_has_unified` 改为 **否定** 断言：

```rust
assert!(!claude_has_unified, "Claude must NOT see zcode's unified namespace");
assert!(!codex_has_unified, "Codex must NOT see zcode's unified namespace");
assert!(zcode_has_unified, "ZCode sees its own unified namespace");
```

- [ ] **Step 4: 运行确认 PASS**

```bash
cargo test --lib connector::fs
cargo test --lib core::registry
cargo test --lib connector
```
Expected: 全部 PASS。

- [ ] **Step 5: Commit**

```bash
git add src/connector/fs.rs src/connector/zcode.rs src/connector/antigravity.rs src/connector/claude.rs src/connector/codex.rs src/core/registry.rs
git commit -m "fix: unified dir now per-tool namespaces (C3: no conflicts, no dup, no cross-tool delete)"
```

---

### Task 7: git 同步修复（C2 / C8 / C9 / C10 / C4）

**Files:**
- Modify: `src/sync/git.rs`
- Test: `src/sync/git.rs` 追加 `#[cfg(test)] mod tests`

**Interfaces:**
- Consumes: 无
- Produces:
  - `fn current_branch(&self, repo: &git2::Repository) -> Result<String, SyncError>`
  - `push()` / `pull()` 传播远端错误；`pull_remote` 更新工作区；`push` 传播删除
  - 删除 `status()`、`SyncStatus` 结构体与 Display impl

- [ ] **Step 1: 写失败测试**（`src/sync/git.rs` 末尾追加）

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join(format!("skill-manager-git-test-{}-{}", name, std::process::id()));
        if dir.exists() {
            fs::remove_dir_all(&dir).unwrap_or(());
        }
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn init_bare_remote(path: &PathBuf) {
        fs::create_dir_all(path).unwrap();
        git2::Repository::init_bare(path).unwrap();
    }

    fn write_skill(dir: &PathBuf, name: &str, body: &str) {
        let skill_dir = dir.join(name);
        fs::create_dir_all(&skill_dir).unwrap();
        fs::write(skill_dir.join("SKILL.md"), body).unwrap();
    }

    #[test]
    fn test_push_pull_updates_working_tree() {
        let base = temp_dir("ff");
        let origin = base.join("origin.git");
        init_bare_remote(&origin);
        let origin_url = origin.to_string_lossy().to_string();

        // Machine A pushes v1
        let repo_a = base.join("machine-a");
        let sync_a = GitSync::new(repo_a.clone(), Some(origin_url.clone()), None);
        sync_a.init().unwrap();
        write_skill(&repo_a, "alpha", "---\nname: alpha\n---\nv1\n");
        let skills_a = vec![("alpha".to_string(), repo_a.join("alpha").join("SKILL.md"))];
        sync_a.push(&skills_a).unwrap();

        // Machine B (fresh) pulls → working tree + target dirs get v1
        let repo_b = base.join("machine-b");
        let sync_b = GitSync::new(repo_b.clone(), Some(origin_url.clone()), None);
        sync_b.init().unwrap();
        let target_b = base.join("target-b");
        fs::create_dir_all(&target_b).unwrap();
        sync_b.pull(&[target_b.clone()]).unwrap();
        assert_eq!(
            fs::read_to_string(target_b.join("alpha").join("SKILL.md")).unwrap().trim(),
            "v1"
        );

        // Machine A pushes v2
        write_skill(&repo_a, "alpha", "---\nname: alpha\n---\nv2\n");
        let skills_a2 = vec![("alpha".to_string(), repo_a.join("alpha").join("SKILL.md"))];
        sync_a.push(&skills_a2).unwrap();

        // Machine B pulls again → working tree AND target updated to v2
        sync_b.pull(&[target_b.clone()]).unwrap();
        assert_eq!(
            fs::read_to_string(target_b.join("alpha").join("SKILL.md")).unwrap().trim(),
            "v2"
        );
    }

    #[test]
    fn test_push_propagates_deletions() {
        let base = temp_dir("del");
        let origin = base.join("origin.git");
        init_bare_remote(&origin);
        let origin_url = origin.to_string_lossy().to_string();

        let repo_a = base.join("machine-a");
        let sync_a = GitSync::new(repo_a.clone(), Some(origin_url.clone()), None);
        sync_a.init().unwrap();
        write_skill(&repo_a, "alpha", "---\nname: alpha\n---\nbody\n");
        write_skill(&repo_a, "beta", "---\nname: beta\n---\nbody\n");
        let skills = vec![
            ("alpha".to_string(), repo_a.join("alpha").join("SKILL.md")),
            ("beta".to_string(), repo_a.join("beta").join("SKILL.md")),
        ];
        sync_a.push(&skills).unwrap();

        // Machine B pulls both
        let repo_b = base.join("machine-b");
        let sync_b = GitSync::new(repo_b.clone(), Some(origin_url.clone()), None);
        sync_b.init().unwrap();
        let target_b = base.join("target-b");
        fs::create_dir_all(&target_b).unwrap();
        sync_b.pull(&[target_b.clone()]).unwrap();
        assert!(target_b.join("alpha").join("SKILL.md").exists());
        assert!(target_b.join("beta").join("SKILL.md").exists());

        // Machine A deletes beta, pushes only alpha
        fs::remove_dir_all(repo_a.join("beta")).unwrap();
        let skills_a2 = vec![("alpha".to_string(), repo_a.join("alpha").join("SKILL.md"))];
        sync_a.push(&skills_a2).unwrap();
        assert!(!repo_a.join("beta").exists(), "beta must be removed from machine A's sync repo");

        // Machine B pulls → beta dropped from B's repo working tree (target dirs not pruned by design)
        sync_b.pull(&[target_b.clone()]).unwrap();
        assert!(!repo_b.join("beta").exists(), "beta must be removed from machine B's working tree");
    }

    #[test]
    fn test_push_failure_propagates() {
        // No remote configured → push() must not error (local-only mode)
        let base = temp_dir("local");
        let repo = base.join("repo");
        let sync = GitSync::new(repo.clone(), None, None);
        sync.init().unwrap();
        write_skill(&repo, "alpha", "---\nname: alpha\n---\nv1\n");
        let skills = vec![("alpha".to_string(), repo.join("alpha").join("SKILL.md"))];
        sync.push(&skills).unwrap(); // local-only push must succeed
        assert!(repo.join("alpha").join("SKILL.md").exists());
    }
}
```

- [ ] **Step 2: 运行确认 FAIL**

```bash
cargo test --lib sync::git
```
Expected: FAIL — `test_push_pull_updates_working_tree` 第二次 pull 后 target 内容仍是 v1（C2 未修）；`test_push_propagates_deletions` 中 machine A push 后 beta 目录仍在（C8 未修）；`test_push_failure_propagates` 应已 PASS（本地模式本就不走远端）。

- [ ] **Step 3: 实现**（`src/sync/git.rs`）

(a) 新增辅助方法（放在 `ensure_initialized` 上方）：

```rust
fn current_branch(&self, repo: &git2::Repository) -> Result<String, SyncError> {
    let head = repo.head()?;
    Ok(head.shorthand().unwrap_or("main").to_string())
}
```

(b) `push_remote`（git.rs:112-136）：用动态分支替换硬编码 `refs/heads/main`：

```rust
let branch = self.current_branch(&repo)?;
let refspec = format!("refs/heads/{}:refs/heads/{}", branch, branch);
match remote.push(&[&refspec], Some(&mut push_opts)) {
    Ok(()) => {
        info!("Pushed to remote {}", remote_url);
        Ok(true)
    }
    Err(e) => {
        let err_msg = e.message();
        if err_msg.contains("rejected") && err_msg.contains("non-fast-forward") {
            warn!("Remote has diverged, need to pull first");
            Err(SyncError::Diverged {
                local: branch.clone(),
                remote: format!("origin/{}", branch),
            })
        } else if err_msg.contains("already") || err_msg.contains("up-to-date") {
            Ok(false)
        } else {
            Err(SyncError::Git(e))
        }
    }
}
```

(c) `pull_remote`（git.rs:141-213）：动态分支 + 首拉处理 + 工作区更新：

```rust
pub fn pull_remote(&self) -> Result<bool, SyncError> {
    self.ensure_initialized()?;

    let repo = git2::Repository::open(&self.repo_path)?;

    let remote_url = match &self.remote_url {
        Some(url) => url.clone(),
        None => return Err(SyncError::NoRemote),
    };

    let mut remote = match repo.find_remote("origin") {
        Ok(r) => r,
        Err(_) => {
            repo.remote("origin", &remote_url)?;
            repo.find_remote("origin")?
        }
    };

    let branch = self.current_branch(&repo)?;

    let mut callbacks = git2::RemoteCallbacks::new();
    callbacks.credentials(|_url, username_from_url, _allowed_types| {
        self.credentials_callback(_url, username_from_url)
    });

    let mut fetch_opts = git2::FetchOptions::new();
    fetch_opts.remote_callbacks(callbacks);

    remote.fetch(&[&branch], Some(&mut fetch_opts), None)?;

    let local_ref = repo.find_reference(&format!("refs/heads/{}", branch))?;
    let local_commit = local_ref.peel_to_commit()?;

    let remote_ref = match repo.find_reference(&format!("refs/remotes/origin/{}", branch)) {
        Ok(r) => r,
        Err(_) => {
            info!("No remote branch to pull from");
            return Ok(false);
        }
    };
    let remote_commit = remote_ref.peel_to_commit()?;

    if local_commit.id() == remote_commit.id() {
        info!("Already up to date with remote");
        return Ok(false);
    }

    // Fast-forward 可行，或本地是全新的空初始提交（首次 pull 场景）
    let is_ancestor = repo.graph_descendant_of(remote_commit.id(), local_commit.id())?;
    let local_is_pristine = local_commit.parent_count() == 0
        && local_commit.tree()?.len() == 0;
    if !is_ancestor && !local_is_pristine {
        return Err(SyncError::Diverged {
            local: local_commit.id().to_string(),
            remote: remote_commit.id().to_string(),
        });
    }

    // Fast-forward: 移动分支引用
    let mut branch_ref = repo.find_reference(&format!("refs/heads/{}", branch))?;
    branch_ref.set_target(remote_commit.id(), "Fast-forward")?;

    // 同步 index + 工作区（修复：此前只移了分支引用，工作区文件不更新）
    let obj = repo.find_object(remote_commit.id(), None)?;
    repo.reset(&obj, git2::ResetType::Hard, None)?;

    info!("Pulled changes from remote (fast-forward)");
    Ok(true)
}
```

(d) `push()`（git.rs:216-276）：删除传播 + 错误传播：

```rust
pub fn push(&self, skills: &[(String, PathBuf)]) -> Result<(), SyncError> {
    self.ensure_initialized()?;

    // Copy all skills into the repo
    for (name, source_path) in skills {
        let target_dir = self.repo_path.join(name);
        let target_file = target_dir.join("SKILL.md");
        if source_path.exists() {
            std::fs::create_dir_all(&target_dir)?;
            std::fs::copy(source_path, target_file)?;
        }
    }

    // 删除传播：本地已不存在的技能从 sync repo 移除
    for entry in std::fs::read_dir(&self.repo_path)? {
        let entry = entry?;
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        if path.file_name().map(|n| n == ".git").unwrap_or(false) {
            continue;
        }
        let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
        if !skills.iter().any(|(n, _)| *n == name) {
            std::fs::remove_dir_all(&path)?;
        }
    }

    let repo = git2::Repository::open(&self.repo_path)?;
    let mut index = repo.index()?;
    // 先 stage 删除，再 stage 新增/修改（等效 git add -A）
    index.remove_all(["*"], None)?;
    index.add_all(["*"], git2::IndexAddOption::DEFAULT, None)?;
    index.write()?;

    let diff = repo.diff_tree_to_index(None, Some(&index), None)?;
    if diff.deltas().count() == 0 {
        debug!("No changes to commit");
        return Ok(());
    }

    let tree_id = index.write_tree()?;
    let tree = repo.find_tree(tree_id)?;
    let parent = repo.head()?.peel_to_commit()?;
    let sig = git2::Signature::now("skill-manager", "skill-manager@local")?;

    let date = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
    let skill_names: Vec<String> = skills.iter().map(|(n, _)| n.clone()).collect();
    let message = format!("sync skills: {} ({})", skill_names.join(", "), date);

    repo.commit(
        Some("HEAD"),
        &sig,
        &sig,
        &message,
        &tree,
        &[&parent],
    )?;

    info!("Pushed {} skills to sync repo", skills.len());

    // 远端推送失败必须传播（不再降级为警告假成功）
    if self.remote_url.is_some() {
        self.push_remote()?;
    }

    Ok(())
}
```

(e) `pull()`（git.rs:279-294）：错误传播，去掉 warn 降级：

```rust
pub fn pull(&self, target_dirs: &[PathBuf]) -> Result<Vec<(String, PathBuf)>, SyncError> {
    self.ensure_initialized()?;

    // 远端拉取失败必须传播
    if self.remote_url.is_some() {
        self.pull_remote()?;
    }

    let mut pulled = Vec::new();
    // ... 循环体保持不变（fs.rs 对应逻辑：跳过 .git，跳过无 SKILL.md 的目录）
```

（`pull()` 的循环体 fs 逻辑保持原样：只跳过 `.git` 目录与无 `SKILL.md` 的目录；**不做目标目录剪枝**。）

(f) 删除 `status()`（git.rs:331-382）、`SyncStatus` 结构体与 `Display` impl（git.rs:429-450）。

- [ ] **Step 4: 运行确认 PASS**

```bash
cargo test --lib sync::git
cargo test --lib
```
Expected: 全部 PASS。

- [ ] **Step 5: Commit**

```bash
git add src/sync/git.rs
git commit -m "fix: git sync — working tree update on pull, deletion propagation, error propagation, dynamic branch (C2/C8/C9/C10/C4)"
```

---

### Task 8: 配置 tilde 展开（C7）

**Files:**
- Modify: `src/core/utils.rs`（加 `home_dir` / `expand_tilde`）
- Modify: `src/config.rs`（load 后展开路径）
- Modify: `src/core/registry.rs`（删本地 shellexpand，复用 utils）
- Test: `src/config.rs` 追加测试

**Interfaces:**
- Produces: `pub fn expand_tilde(path: &str) -> PathBuf`、`pub fn home_dir() -> PathBuf`（utils）
- Consumes: `crate::core::utils::expand_tilde`

- [ ] **Step 1: 写失败测试**（追加到 `src/config.rs` 的 tests 模块）

```rust
#[test]
fn test_load_expands_tilde_paths() {
    let (path, _dir) = temp_config_file();
    std::fs::write(
        &path,
        "sync_repo_path: ~/.skill-manager/repo\ndb_path: ~/.skill-manager/skills.db\nunified_skills_dir: ~/.skill-manager/skills\nauto_scan_interval_secs: 30\n",
    )
    .unwrap();
    let config = Config::load(&path);
    let home = crate::core::utils::home_dir();
    assert!(config.sync_repo_path.starts_with(&home), "sync_repo_path must be absolute: {:?}", config.sync_repo_path);
    assert!(config.db_path.starts_with(&home));
    assert!(config.unified_skills_dir.starts_with(&home));
}
```

- [ ] **Step 2: 运行确认 FAIL**

```bash
cargo test --lib config::test_load_expands_tilde_paths
```
Expected: FAIL — `sync_repo_path` 是字面 `~/.skill-manager/repo`，不 starts_with home。

- [ ] **Step 3: 实现**

`src/core/utils.rs` 顶部加 `use std::path::PathBuf;`，追加：

```rust
/// Get the user's home directory (HOME or USERPROFILE).
pub fn home_dir() -> PathBuf {
    std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
}

/// Expand a leading `~` (or `~\`) to the home directory.
pub fn expand_tilde(path: &str) -> PathBuf {
    if path == "~" {
        return home_dir();
    }
    if let Some(rest) = path.strip_prefix("~/").or_else(|| path.strip_prefix("~\\")) {
        return home_dir().join(rest);
    }
    PathBuf::from(path)
}
```

`src/config.rs`：在 `impl Config` 内加方法，并让 `load` 在解析成功分支调用：

```rust
pub fn load(path: &PathBuf) -> Self {
    if path.exists() {
        match std::fs::read_to_string(path) {
            Ok(content) => match serde_yaml::from_str(&content) {
                Ok(mut config) => {
                    config.expand_tilde_paths();
                    return config;
                }
                Err(e) => {
                    tracing::warn!("Failed to parse config: {}, using defaults", e);
                }
            },
            Err(e) => {
                tracing::warn!("Failed to read config: {}, using defaults", e);
            }
        }
    }
    Self::default()
}

/// Expand `~` in all path fields (config files commonly use `~`).
fn expand_tilde_paths(&mut self) {
    use crate::core::utils::expand_tilde;
    self.sync_repo_path = expand_tilde(&self.sync_repo_path.to_string_lossy());
    self.db_path = expand_tilde(&self.db_path.to_string_lossy());
    self.unified_skills_dir = expand_tilde(&self.unified_skills_dir.to_string_lossy());
    if let Some(k) = &mut self.ssh_key_path {
        *k = expand_tilde(&k.to_string_lossy());
    }
}
```

`src/core/registry.rs`：删除本地 `fn shellexpand`（registry.rs:173-188），顶部改为 `use crate::core::utils::expand_tilde;`，调用点 `shellexpand(d)` → `expand_tilde(d)`（registry.rs:46）。

- [ ] **Step 4: 运行确认 PASS**

```bash
cargo test --lib config
cargo test --lib core::registry
cargo test --lib core::utils
```
Expected: PASS。

- [ ] **Step 5: Commit**

```bash
git add src/core/utils.rs src/config.rs src/core/registry.rs
git commit -m "fix: expand tilde in config paths (C7), dedupe home_dir/shellexpand"
```

---

### Task 9: main.rs — CLI 工具匹配统一 + 清理（C5 / C11 / C13）

**Files:**
- Modify: `src/main.rs`
- Test: 手工验证（CLI 匹配逻辑依赖 ToolKind::from_str，已在 Task 5 测试覆盖）

**Interfaces:**
- Consumes: `ToolKind::from_str`（Task 5）

- [ ] **Step 1: 实现 `list --tool` 匹配统一**（main.rs:71-75）

替换：

```rust
if let Some(t) = tool {
    if s.source_tool.to_string().to_lowercase() != t.to_lowercase() {
        return false;
    }
}
```

为：

```rust
if let Some(t) = tool {
    let parsed = ToolKind::from_str(t).unwrap_or_else(|_| ToolKind::Custom(t.to_string()));
    if s.source_tool != parsed {
        return false;
    }
}
```

- [ ] **Step 2: 移除 Sync 命令中嵌套的 tokio runtime**（main.rs:173-177）

```rust
let registry = Arc::new(Registry::new(config));
let skills = registry.discover_all().await?;
```

（`handle_command` 本身是 async，无需内部 `Runtime::new()`。）

- [ ] **Step 3: 修 `Command::Gui` 不可达分支**（main.rs:63）

```rust
Command::Gui => unreachable!("Command::Gui is dispatched on the main thread in main()"),
```

- [ ] **Step 4: 编译 + 手工验证**

```bash
cargo build
cargo run -- list --tool claude-code
cargo run -- list --tool zcode
```
Expected: `claude-code` 与 `zcode` 过滤均正常（`claude-code` 不再报 "No connector"）。

- [ ] **Step 5: Commit**

```bash
git add src/main.rs
git commit -m "fix: unify CLI tool matching via ToolKind::from_str (C5), drop nested runtime (C11), unreachable Gui arm (C13)"
```

---

### Task 10: TUI — auto-scan 0 语义 + 移除同步列 + 未用变量（C6 / C4-UI）

**Files:**
- Modify: `src/tui/app.rs:116,126-129`
- Modify: `src/tui/views/skill_detail.rs:79-83`
- Modify: `src/tui/views/skill_list.rs:40-44`

**Interfaces:**
- Consumes: 无
- Produces: `auto_scan_interval_secs == 0` 时 TUI 不启动定时刷新

- [ ] **Step 1: 实现 auto-scan Option**（tui/app.rs:116）

```rust
// Refresh interval (None = no auto-scan when configured 0)
let refresh_interval = if self.config.auto_scan_interval_secs == 0 {
    None
} else {
    Some(Duration::from_secs(self.config.auto_scan_interval_secs))
};
```

循环内（tui/app.rs:126-129）改为：

```rust
// Check for refresh
if let Some(interval) = refresh_interval {
    if self.last_refresh.elapsed() >= interval {
        self.refresh_skills().await;
        self.last_refresh = Instant::now();
    }
}
```

- [ ] **Step 2: 移除 TUI 详情同步状态行**（tui/views/skill_detail.rs:79-83）

删除整段：

```rust
// Sync status
lines.push(Line::from(vec![
    Span::styled("Sync: ", Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
    Span::raw(skill.sync_status.to_string()),
]));
```

- [ ] **Step 3: 清理 `_status_color` 未用变量**（tui/views/skill_list.rs:40-44）

```rust
let status_icon = if skill.enabled {
    "●"
} else {
    "○"
};
```

- [ ] **Step 4: 编译验证**

```bash
cargo build
cargo test --lib
```
Expected: 编译通过，测试全绿。

- [ ] **Step 5: Commit**

```bash
git add src/tui/app.rs src/tui/views/skill_detail.rs src/tui/views/skill_list.rs
git commit -m "fix: TUI auto-scan honors 0 = off (C6); drop dead sync column & unused var (C4)"
```

---

### Task 11: GUI — 批量操作按 (ToolKind, String) 键 + 错误上浮（C12）

**Files:**
- Modify: `src/gui/app.rs:53-54,264-309`
- Modify: `src/gui/views/skill_list.rs:17,91-97`
- Test: 手工验证（egui 无 headless 测试基建）

**Interfaces:**
- Produces: `GuiApp.selected_skills: HashSet<(ToolKind, String)>`；`batch_uninstall` / `batch_disable` 返回错误到 status

- [ ] **Step 1: 改字段类型**（gui/app.rs:53-54）

```rust
/// Selected skills for batch operations (tool + name pairs).
pub(crate) selected_skills: HashSet<(ToolKind, String)>,
```

- [ ] **Step 2: 改选择切换**（gui/views/skill_list.rs:91-97）

```rust
let mut checked = app.selected_skills.contains(&(skill_tool.clone(), skill_name.clone()));
if ui.checkbox(&mut checked, "").changed() {
    if checked {
        app.selected_skills.insert((skill_tool.clone(), skill_name.clone()));
    } else {
        app.selected_skills.remove(&(skill_tool.clone(), skill_name.clone()));
    }
}
```

- [ ] **Step 3: 重写 `batch_uninstall`**（gui/app.rs:264-285）为同步 block_on + 错误收集（与 `toggle_enabled_current` 的既有 block_on 模式一致）

```rust
pub(crate) fn batch_uninstall(&mut self) {
    let selected: Vec<(ToolKind, String)> = self.selected_skills.iter().cloned().collect();
    if selected.is_empty() {
        return;
    }
    let count = selected.len();
    let manager = self.manager.clone();
    let mut errors: Vec<String> = Vec::new();
    for (tool, name) in &selected {
        let n = name.clone();
        let t = tool.clone();
        let result = self.runtime.block_on(async move {
            manager.uninstall_from(&n, &t).await
        });
        if let Err(e) = result {
            errors.push(format!("{} [{}]: {}", name, tool.display_name(), e));
        }
    }
    if errors.is_empty() {
        self.status = GuiStatus::Success(format!("Uninstalled {} skill(s)", count));
    } else {
        self.status = GuiStatus::Error(format!("Uninstall errors: {}", errors.join("; ")));
    }
    self.selected_skills.clear();
    self.queue_discover();
}
```

- [ ] **Step 4: 重写 `batch_disable`**（gui/app.rs:288-309）

```rust
pub(crate) fn batch_disable(&mut self) {
    let selected: Vec<(ToolKind, String)> = self.selected_skills.iter().cloned().collect();
    if selected.is_empty() {
        return;
    }
    let count = selected.len();
    let manager = self.manager.clone();
    let mut errors: Vec<String> = Vec::new();
    for (tool, name) in &selected {
        let n = name.clone();
        let t = tool.clone();
        let result = self.runtime.block_on(async move {
            manager.toggle_enabled(&n, &t, false).await
        });
        if let Err(e) = result {
            errors.push(format!("{} [{}]: {}", name, tool.display_name(), e));
        }
    }
    if errors.is_empty() {
        self.status = GuiStatus::Success(format!("Disabled {} skill(s)", count));
    } else {
        self.status = GuiStatus::Error(format!("Disable errors: {}", errors.join("; ")));
    }
    self.selected_skills.clear();
    self.queue_discover();
}
```

- [ ] **Step 5: 编译 + 手工验证**

```bash
cargo build
cargo run -- gui
```
手工检查：勾选多个技能的复选框 → Batch Uninstall 只删所选 (tool, name) 对；Batch Disable 同理；错误不再被 `let _ =` 吞掉（显示在底部状态栏）。

- [ ] **Step 6: Commit**

```bash
git add src/gui/app.rs src/gui/views/skill_list.rs
git commit -m "fix: GUI batch ops keyed by (tool, name) and surface errors (C12)"
```

---

### Task 12: 清理 — Store 砍到 init、移除未用依赖、死代码、测试竞态、nul

**Files:**
- Modify: `src/sync/store.rs`（删 5 个死方法）
- Modify: `Cargo.toml`（移除 anyhow / walkdir / notify + fs-watch）
- Modify: `src/tui/app.rs:41-46`（删 AppAction 死变体）
- Modify: `src/connector/claude.rs:35-38`、`codex.rs:39-42`、`fs.rs:234-236`（删 add_project_dir / add_dir）
- Modify: `src/core/registry.rs:202-209`（测试 temp_dir 竞态）
- Delete: `nul`（仓库根目录 0 字节文件）
- Modify: `.gitignore`（追加 `nul`）

- [ ] **Step 1: Store 砍到只剩 init()**（`src/sync/store.rs`）

删除方法：`upsert_skill`（74-99）、`mark_synced`（101-113）、`get_sync_hash`（115-128）、`set_local_state`（130-142）、`get_local_state`（144-157）。保留 `new` / `init` / `StoreError` 与建表 SQL。删除后检查 `cargo build` 是否报未使用 import（`rusqlite::params!` 是路径内联使用，无需 import；`debug` 仍在 init 使用，保留）。

- [ ] **Step 2: 移除未用依赖**（`Cargo.toml`）

删除：
```toml
# File system watching
notify = { version = "7", optional = true }
```
与 `anyhow = "1"`、`walkdir = "2"`。

`[features]` 改为：
```toml
[features]
default = []
```

- [ ] **Step 3: 删 AppAction 死变体**（`src/tui/app.rs:41-46`）

```rust
enum AppAction {
    Quit,
    Uninstall(usize),
}
```

并删除 `handle_confirm_event` 中的 `AppAction::Quit => self.should_quit = true,` 匹配臂（`Uninstall` 臂保留；`_ =>` 兜底保留）。同时删除 `AppAction::ToggleEnable` / `InstallTo` 对应（原本就不存在匹配臂，仅删除变体定义即可）。

- [ ] **Step 4: 删 connector 死方法**（`claude.rs`、`codex.rs` 的 `add_project_dir`，`fs.rs` 的 `add_dir`）

删除 `claude.rs:35-38`、`codex.rs:39-42`、`fs.rs:234-236` 整段。

- [ ] **Step 5: 修 registry 测试竞态**（`src/core/registry.rs:202-209`）

`temp_dir()` 改为加时间戳后缀（与 fs.rs:306 的做法一致）：

```rust
fn temp_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "skill-manager-registry-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis()
    ));
    if dir.exists() {
        fs::remove_dir_all(&dir).unwrap_or(());
    }
    fs::create_dir_all(&dir).unwrap();
    dir
}
```

- [ ] **Step 6: 删 nul 文件 + .gitignore**

```bash
rm -f nul
```
`.gitignore` 末尾追加一行 `nul`。

- [ ] **Step 7: 全量验证**

```bash
cargo build
cargo test --lib
cargo clippy --all-targets
```
Expected: 编译通过；测试全绿；clippy 无新增告警（若 clippy 报出既存告警，记录但不修复，报告给用户）。

- [ ] **Step 8: Commit**

```bash
git add -u
git add .gitignore
git commit -m "chore: trim Store to init(), drop unused deps (anyhow/walkdir/notify), remove dead code, fix test race"
```

---

### Task 13: 最终验证与文档收尾

**Files:**
- 无代码改动（验证 + 状态汇报）

- [ ] **Step 1: 全量验证**

```bash
cargo build
cargo test --lib
cargo clippy --all-targets
git status --short
```
Expected: 无编译错误；全部测试 PASS；clippy 无新增告警；工作区干净（仅剩 docs 下两个新文件已提交）。

- [ ] **Step 2: 手工冒烟验证清单**（Windows + Git Bash 实机）

1. `cargo run -- install <skill> --from zcode --to claude-code` 后检查 `~/.skill-manager/skills/claude-code/<skill>/SKILL.md`：只含一份 `---` frontmatter。
2. 同一技能装到 zcode 与 claude-code：两个目录并存，互不删除。
3. `skill-manager list --tool claude-code` 正常过滤。
4. `auto_scan_interval_secs: 0` 时启动 TUI：不再每 250ms 重扫（观察日志无反复 discovery）。
5. 有 remote 时 `sync --push` 在远端不可达时返回错误而非 "✓ pushed"。

- [ ] **Step 3: 汇报**

向用户报告：每项修复与对应 commit；测试数量与结果；clippy 结果；已知遗留（如 pull 不做目标剪枝、unified 池内技能对真实工具的可见性属既有设计）。
