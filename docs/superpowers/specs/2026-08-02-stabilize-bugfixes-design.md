# 设计文档：稳定现有功能 — 正确性修复与清理

日期：2026-08-02
项目：skill-manager（统一跨 AI 工具技能管理器）
状态：已获用户批准（分节确认）

## 1. 背景与目标

当前仓库处于一次大规模未提交重构的中间状态（17 个文件，+1449/-737 行），引入了多个破坏功能的正确性 bug。本次工作目标是**修复这些 bug 并清理死代码，让现有功能真正可用**，为后续重构建立安全网。

成功标准：
- 六个关键正确性 bug 修复并有回归测试保护
- 次要正确性 bug（tilde 路径、硬编码分支、summary panic、GUI 批处理、ToolKind 匹配统一）全部修复
- 死代码与未用依赖移除，`cargo clippy` 无新增告警
- 所有修复先写失败测试（TDD），`cargo test` 全绿
- 先提交当前 WIP 作为检查点，不丢失未提交的工作

### 关键背景

- **C1 双重 frontmatter**：`Connector::parse_skill`（traits.rs:77）把 `body` 设为**包含 frontmatter 的整个文件内容**，而 `to_tool_format`（zcode.rs:123 等 4 处）又生成新的 frontmatter 块再拼 body → 每次跨工具安装写出两个 `---` 块，文件损坏。根因是 `Skill.body` 模型声称"不含 frontmatter"但从不成立，且序列化逻辑复制了 4 份。
- **C3 unified-dir 破坏 per-tool 语义**：默认 `use_unified_dir: true` 让 4 个 connector 把同一个 `~/.skill-manager/skills` 当作唯一读写目标（registry.rs:29-39，fs.rs:43-48）：装到第二个工具报 AlreadyExists、卸载删掉所有工具共享的副本、列表 4 倍重复（registry.rs:73-98 不去重）。

## 2. 设计约束（用户已确认）

| 决策 | 选择 |
|------|------|
| 首要目标 | 先修 bug 稳定现有功能 |
| unified-dir 语义 | 改为 per-tool 子目录 |
| 测试策略 | TDD：回归测试 + 修复 |
| 修复范围 | 全部正确性 bug + 清理 |
| Store 去留 | 砍到只剩 `init()` |
| 修复路线 | 路线 A：共享序列化器 |
| 旧数据迁移 | 不做自动迁移 |
| status() / UI 同步列 | 删除 |
| pull 目标剪枝 | 不做 |

## 3. 第一节：核心模型与共享序列化器（C1）

### 3.1 修复 body 不变量

- 新增共享辅助 `split_frontmatter(content: &str) -> (Option<&str>, &str)`，放在新模块 `src/connector/format.rs`。一次扫描同时得到 frontmatter YAML（去掉 `---` 定界符）和正文。要求：`split_frontmatter` 必须处理 `---` 定界符在第一行的情况；frontmatter 块内出现 `---` 时取第一个结束定界符；无 frontmatter 时返回 `(None, 原内容)`。
- `Connector::parse_skill` 默认实现（traits.rs:60-82）改用 `split_frontmatter`，`body` 只存 frontmatter 之后的正文。**模型承诺从此成立**。
- `registry.rs` 的 `extract_frontmatter`（registry.rs:162-171）删除，统一复用 `split_frontmatter`，消除重复解析。

### 3.2 共享序列化器 `src/connector/format.rs`

- 新增 `to_tool_format(skill: &Skill, schema: ToolFormat) -> String`，4 个 connector 的 `to_tool_format` 改为一行委托，只传各自的 schema 常量。
- 定义枚举 `ToolFormat { Standard, Claude, Codex, Minimal }`，每类声明：
  - 字段命名（kebab / snake）
  - 输出哪些标准字段
  - `disable-model-invocation` / `user-invocable` 等布尔字段
- 序列化改用 `serde_yaml::Value` 输出，不再手写 `format!("description: \"{}\"", ...)` 字符串拼接（当前实现遇到含引号的描述会产出非法 YAML）。
- 保留 raw 字段的 round-trip（当前 4 处 `for (k,v) in raw { ... }` 循环抽成共享逻辑）。

### 3.3 回归测试（先红后绿）

- `test_roundtrip_*`：每种 schema 走"解析 → 序列化 → 再解析"，断言 name/description/tags/raw 字段等价。
- `test_body_excludes_frontmatter`：body 不含 `---`。
- `test_split_frontmatter`：定界符在首行 / 块内 `---` / 无 frontmatter 三种情况。

## 4. 第二节：unified-dir per-tool 子目录（C3）

- **布局**：`unified_skills_dir/<tool-key>/<name>/SKILL.md`。`ToolKind` 新增 `key()` 方法，规范化键：`zcode` / `antigravity` / `claude-code` / `codex-cli`（custom 用名字本身）。
- `FsConnector::primary_dir()` → `unified_dir.join(tool_key)`；`discover()` 只扫自己工具的命名空间子目录 → 列表不再 4 倍重复。
- 多工具安装同名技能互不冲突；卸载只删本工具子目录。
- Registry 构造 connector 时传入各工具 key。
- **不做旧数据自动迁移**——新布局直接生效，旧数据手动挪（避免为一次性场景引入迁移代码）。
- **测试**：
  - 两个工具装同名技能 → 各自目录存在；
  - 卸载一个 → 另一个副本仍在；
  - 发现列表每个技能每个工具只出现一次。

## 5. 第三节：同步层（C2 / C8 / C9 / C10 / C4）

- **C2 修复 git pull 不更新工作区**：fast-forward 移动分支引用后，追加 `reset`（`checkout_tree` + 更新 HEAD）使工作区与远端一致；`pull()` 再拷贝文件才是新内容。回归测试：repo 中 push 文件 → 变更后 pull → 断言工作区文件内容已更新。
- **C8 push 传播删除**：`push()` 对比 repo 目录与本地技能集，删除本地已不存在的 repo 技能目录；提交改用 `git add -A`（让删除进入提交）。**保守边界**：pull 只跳过 `.disabled` 目录（不复活已禁用技能），**不做目标目录剪枝**——目标机可能有本地专属技能，自动删风险高，文档说明即可。
- **C9 假成功**：`push_remote`/`pull_remote` 失败时返回 `Err(SyncError)`，main.rs 只在 `Ok` 时打印 "✓ pushed/pulled"。
- **C10 硬编码分支**：用 `repository.head()` 读取实际默认分支，不再硬编码 `refs/heads/main`（init 时同样尊重 git 默认分支设置）。
- **C4 `status()` 无调用方且 ahead/behind 逻辑相同**：直接删除该方法（连同 UI 中永远显示 `○` 的同步状态列一并移除——没有真实数据源，留着是摆设）。

## 6. 第四节：CLI / UI（C5 / C6 / C12 / C14 / C7）

- **C5 工具匹配统一**：`ToolKind::from_str` 增加 `claude-code` 别名；CLI 的 `list --tool` 等过滤先经 `from_str` 规范化再比较 key/display_name，消除两套匹配方案（main.rs:73 的 display_name 小写比较）。
- **C6 auto-scan 热循环**：`auto_scan_interval_secs == 0` 时 TUI 不启动定时刷新（`refresh_interval: Option<Duration>`，None = 不自动刷新）。
- **C12 GUI 批量操作**：`selected_skills` 从 `HashSet<String>` 改为 `HashSet<(ToolKind, String)>`（名字 + 工具）；`batch_uninstall`/`batch_disable` 收集错误并显示，不再 `let _ =` 吞掉。
- **C14 `summary()` 字节切片 panic**：改用已有的 `truncate_str`（utils.rs:18），并补一个含多字节 UTF-8 描述的测试。
- **C7 tilde 展开**：`Config::load` 后统一对 `sync_repo_path`/`db_path`/`unified_skills_dir`/`ssh_key_path` 展开 `~`（把 registry.rs 里的 `shellexpand` 上移到 utils.rs 复用，删除重复实现）。

## 7. 第五节：清理

- **Store 砍到只剩 `init()`**：保留建库建表，删除 `upsert_skill`/`mark_synced`/`get_sync_hash`/`set_local_state`/`get_local_state` 等全部死方法。
- **移除未用依赖**：`anyhow`、`walkdir`、`notify` + `fs-watch` feature（已确认零引用）。
- **其余死代码**：`AppAction::ToggleEnable/InstallTo` 死变体、`ClaudeConnector::add_project_dir`/`CodexConnector::add_project_dir`、`_status_color` 未用变量、仓库根目录的 `nul` 文件。
- **测试竞态修复**：registry.rs 测试的 `temp_dir()` 改为唯一目录（当前按进程 id 命名、并行测试互删，registry.rs:202-209）。

## 8. 第六节：测试与验证

- 每个 bug 一条回归测试（先红后绿），共约 15 条新测试，集中覆盖：format 往返、unified per-tool、git push/pull/删除传播、ToolKind 解析、summary 多字节、auto-scan 0 语义、批量操作键。
- 验证命令：`cargo build` → `cargo test` → `cargo clippy`（当前无 CI，本地跑通为准）。
- 手动验证：真实跨工具安装（zcode → claude-code）检查产物只有一份 frontmatter；unified 池多工具安装/卸载互不影响；git push/pull 真实往返。
- **提交策略**：先把当前 17 个文件 WIP 提交为检查点，再按上述六节逻辑分提交推进。

## 9. 范围外（YAGNI）

- 不做真正的同步状态追踪（`sync_status` 列、`SyncStatus` 枚举保留但 UI 不再显示）。
- 不做数据驱动的全配置化 frontmatter schema（路线 C）。
- 不做 pull 目标目录剪枝。
- 不做旧 unified 数据自动迁移。

## 10. 影响文件清单

| 文件 | 变更 |
|------|------|
| `src/connector/format.rs` | 新增：`split_frontmatter`、`to_tool_format`、`ToolFormat` |
| `src/connector/traits.rs` | `parse_skill` 改用 split_frontmatter |
| `src/connector/zcode.rs` / `antigravity.rs` / `claude.rs` / `codex.rs` | `to_tool_format` 委托共享序列化器 |
| `src/connector/fs.rs` | primary_dir 指向 `<unified>/<tool-key>`，discover 只扫自己的命名空间 |
| `src/core/skill.rs` | `ToolKind::key()`、`summary()` 用 truncate_str |
| `src/core/registry.rs` | 复用 split_frontmatter、shellexpand 上移、测试竞态修复 |
| `src/core/utils.rs` | 承接 shellexpand |
| `src/sync/git.rs` | pull 工作区更新、push 删除传播、远端失败返回 Err、分支动态读取、删除 status() |
| `src/sync/store.rs` | 砍到只剩 init() |
| `src/config.rs` | tilde 展开 |
| `src/main.rs` | CLI 工具匹配统一、sync 成功/失败输出 |
| `src/tui/app.rs` | auto-scan 0 语义、移除同步状态列 |
| `src/gui/app.rs` / `settings.rs` / `skill_list.rs` | 批量操作键、移除同步状态列、错误显示 |
| `src/tui/views/skill_list.rs` | `_status_color` 未用变量 |
| `Cargo.toml` | 移除 anyhow / walkdir / notify + fs-watch |
