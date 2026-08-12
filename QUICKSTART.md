# Skill Manager 快速上手指南

## 环境准备

```bash
# 1. 检查 Rust 版本（需要在 1.92+）
rustc --version  # 应显示 rustc 1.92.0 或更高

# 2. 编译项目
cd F:/chain/skill-manager
cargo build --release

# 3. 添加到 PATH（可选）
cp target/release/skill-manager ~/.local/bin/
```

## 基础用法

### 环境变量加载（Linux/macOS）
```bash
export PATH="$HOME/.local/bin:$PATH"
```

### 环境变量加载（Windows）
```cmd
set PATH=%USERPROFILE%\.local\bin;%PATH%
```

## 常用命令

### 1. 查看所有技能
```bash
skill-manager list
```

输出示例：
```
#    Name                           Tool         Status   Description
----------------------------------------------------------------------------------------------------
1    android-dev                    ZCode        enabled  Build and run Android apps...
2    docx                           ZCode        enabled  Complete DOCX document...
3    create-security-implementation-plan Antigravity  enabled  Generate security plan...
```

### 2. 过滤技能列表
```bash
# 只看 ZCode 的技能
skill-manager list --tool zcode

# 只看 Antigravity 的技能
skill-manager list --tool antigravity

# 搜索以此为关键字的技能
skill-manager list --search security
skill-manager list --search docx
```

### 3. 跨工具安装技能
```bash
# 从 ZCode 安装到 Antigravity
skill-manager install skill-name --from zcode --to antigravity

# 从 Antigravity 安装到 ZCode
skill-manager install skill-name --from antigravity --to zcode

# 安装到 Claude Code
skill-manager install skill-name --from zcode --to claude-code
```

### 4. 切换技能启用/禁用状态
```bash
# 为 ZCode 某个技能启用/禁用
skill-manager toggle skill-name --tool zcode --enable false  # 禁用
skill-manager toggle skill-name --tool zcode --enable true   # 启用

# 为 Antigravity 某个技能启用/禁用
skill-manager toggle skill-name --tool antigravity --enable false
```

取消技能显示（隐藏）：技能目录重命名为 `.skill-name.disabled`
启用技能（恢复显示）：检查是否存在同名 `.disabled` 后缀的目录

### 5. 卸载技能
```bash
# 从工具卸载技能
skill-manager uninstall skill-name --tool zcode
skill-manager uninstall skill-name --tool antigravity
```

### 6. 初始化配置和同步仓库
```bash
# 创建配置文件和同步仓库
skill-manager init
```

这会在 `~/.skill-manager/` 目录下创建：
- `config.yaml` - 配置文件
- `repo/` - Git 同步仓库
- `skills.db` - SQLite 元数据存储

### 7. 同步技能到其他机器
```bash
# 1. 配置远程仓库（编辑 ~/.skill-manager/config.yaml）
# 添加：
# git_remote_url: https://github.com/yourname/skills-sync.git

# 2. 在机器 A 上推送
skill-manager sync --push

# 3. 在机器 B 上拉取
skill-manager sync --pull
```

## TUI 界面（推荐）

### 启动 TUI
```bash
skill-manager tui
```

界面分为三部分：
```
┌────────┬────────────────────────────────────────┐
│        │  tool: all  🔄 Refresh  ⚙️ Settings  │
│ Skills │  Search: [_____]                     │
│        ├────────────────────────────────────────┤
│  #  Name          Tool   Status  Tags         │
│ ─────────────────────────────────────────────  │
│ 1  android-dev    ZCode   ●      android      │
│ 2  docx           ZCode   ●      documents    │
│ ...                                              │
├────────┴────────────────────────────────────────┤
│ Enabled  Disabled  Install  Uninstall           │
├────────────────────────────────────────────────┤
│     Help: j/k  ↑/↓   Enter  /  scaling         │
└────────────────────────────────────────────────┘
```

### TUI 键盘快捷键

| 快捷键 | 操作 |
|--------|------|
| `j` / `k` | 向下/向上选择 |
| `↓` / `↑` | 菜单导航 |
| `Enter` | 查看技能详情 / 切换技能显示 |
| toglonght>`/` | 启动搜索模式 |
| `Esc` | 关闭搜索 / 详情页 |
| `t` | 切换工具过滤（all → ZC → AG → CC → CX → all）|
| `r` | 刷新技能列表 |
| `d` | 启用/禁用选中技能 |
| `s` | 触发同步（如果配置了远程仓库）|
| `i` | 将技能安装到其他工具 |
| `x` | 卸载选中技能（需确认）|
| `q` or `Ctrl+C` | 退出 |

### TUI 详情页操作

在详情页（`Enter` 后进入）：
- `j` / `k` | `PgUp` / `PgDn` | 鼠标滚轮: 滚动 body 内容
- `q` or `Esc`: 返回技能列表

### 技能详情内容

```
┌────────────────────────────────────────────────┐
│          securecoder-persona                    │
│          Antigravity                            │
│  ● Enabled | Path: /path/to/skill/SKILL.md     │
├────────────────────────────────────────────────┤
│  Description: Defines the agent's role...      │
│                                                  │
│  Metadata:                                       │
│    Category: security                           │
│    Risk:   critical                             │
│    Source: securecoder                          │
│    Tags:   [security, agent]                    │
│    Added:  2026-07-15                           │
│                                                  │
│  Sync: ✓                                        │
│                                                  │
│  ──── Content Preview ─────────────────────────│
│  ## Role                                        │
│  You are an expert...                           │
│                                                  │
│  [More content below, scroll with j/k]          │
├────────────────────────────────────────────────┤
│  🔴 Disable     📦 Install to...    🗑 Uninstall│
└────────────────────────────────────────────────┘
```

## 配置文件（config.yaml）

位置：`~/.skill-manager/config.yaml`

```yaml
# Sync Repository
sync_repo_path: ~/.skill-manager/repo
db_path: ~/.skill-manager/skills.db

# Git Remote URL (可选)
# git_remote_url: https://github.com/yourname/skills-sync.git

# Auto-scan Interval (0 = disable)
auto_scan_interval_secs: 30

# Custom Tool Connectors (可选)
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

## 支持的工具

| 工具 | 固定连接器 | 扫描目录 | Frontmatter 风格 |
|------|----------|---------|----------------|
| ZCode | ✅ 内置 | 插件缓存 + user skills | standard |
| Antigravity | ✅ 内置 | 安装目录 + `.autohand/skills/` | standard |
| Claude Code | ✅ 内置 | `~/.claude/skills/` | claude |
| Codex CLI | ✅ 内置 | `.agents/skills/`, `.codex/skills/` | codex |

## 实际使用案例

### 案例 1：迁移 Antigravity SecureCoder 到 ZCode

```bash
# 1. 启动 TUI（可选，不用也可以）
skill-manager tui

# 2. 在 TUI 中按 `i` 键，从 Antigravity 选择要安装的技能
# 3. 或者用 CLI 命令安装所有 SecureCoder 技能
skill-manager list --tool antigravity --search secure
# 查看 install 命令安装单个：skill-manager install securecoder-persona --from antigravity --to zcode
```

### 案例 2：管理技能库

```bash
# 1. 在 ZCode 安装你常用的技能
skill-manager list --tool zcode

# 2. 把它们安装到 Claude Code
skill-manager install docx --from zcode --to claude-code
skill-manager install pdf --from zcode --to claude-code

# 3. 为其他开发人员共享
skill-manager sync --push
```

### 案例 3：禁用临时技能

```bash
# 在 TUI 中按 `d` 键，临时禁用不想使用的技能，下次仍可启用
skill-manager toggle android-dev --tool zcode --enable false
```

## 常见问题

### 1. 为什么 `skill-manager list` 显示 0 个技能？
- **原因**：Connector 的默认路径与实际不符
- **解决**：项目已修复 Default paths，首次运行会自动扫描正确的位置

### 2. 如何安装自定义技能？
创建技能目录和 SKILL.md：
```bash
mkdir -p ~/.agents/skills/my-skill
cat > ~/.agents/skills/my-skill/SKILL.md << 'EOF'
---
name: my-skill
description: "My custom skill description"
category: utility
risk: safe
source: community
tags: [task], [context]
date_added: "2026-07-15"
---

## Purpose
This skill helps with...

## When to Using
Call this skill when...

EOF
```
然后运行 `skill-manager list --tool zcode`

### 3. 如何查看已安装技能的完整信息？
TUI 中选中技能后按 `Enter` 查看详情，或使用 CLI 查看具体技能文件内容。

### 4. TUI 无法输入中文？
在某些终端中，中文字符可能无法正常显示或输入。建议使用 Windows Terminal、VS Code Terminal 或 GTK-based 终端（Linux）。

### 5. GUI 界面无法启动？
GUI 目前有异步冲突问题，建议**暂时使用 TUI 界面**（功能更完整且稳定）。

## 技术细节

### 支持的 Frontmatter 字段

| 字段 | 类型 | 必需 | 说明 |
|------|------|-----|------|
| `name` | string | ✅ | 技能名称 |
| `description` | string | ✅ | 技能描述 |
| `category` | string | 否 | 分类（默认: general）|
| `risk` | string | 否 | 风险等级（默认: safe）|
| `source` | string | 否 | 来源（默认: community）|
| `date_added` | string | 否 | 添加日期（默认：今天）|
| `tags` | array | 否 | 标签列表 |
| `author` | string | 否 | 作者 |
| `disable-model-invocation` | bool | 否 | 是否禁用模型调用 |
| `user-invocable` | bool | 否 | 是否可被用户调用 |

### 添加自定义工具连接器

编辑 `config.yaml`：
```yaml
custom_tools:
  - name: marscode
    skill_dirs:
      - ~/.marscode/skills/
    frontmatter_schema: minimal  # standard | claude | codex | minimal
    file_pattern: SKILL.md       # 可自定义文件名
```

重启 TUI/CLI 后自动生效。

## 下一步

- 🔗 安装更多技能中
- 📤 同步到 GitHub 仓库与团队分享
- ⌨️ 练习 TUI 键盘快捷键
- 📝 创建自己的第一个技能

## 贡献与反馈

发现 Bug 或有功能建议？欢迎提交 Issue！
