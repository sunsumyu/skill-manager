## 跨 IDE 共享 Skills 方案设计

### 现状分析

当前代码的状态：
- ✅ GitSync 框架存在（init/push/pull），但**远程 push/fetch 被注释**
- ✅ SQLite Store 存在，但**未与 GitSync 集成**
- ✅ CLI 有 `sync --push/--pull` 命令，但**skills_dir 路径错误**
- ❌ TUI/GUI 没有同步 UI（README 说 `s` 键触发但**未实现**）
- ❌ 无自动同步机制

### 方案设计（基于用户选择：混合模式+Git仓库+版本历史）

#### 架构图

```
┌─────────────────────────────────────────────────────┐
│  Git 远程仓库（中心枢纽）                              │
│  github.com/yourname/shared-skills.git              │
└──────────────┬──────────────────────────────────────┘
               │
       ┌───────┴───────────────┐
       │                       │
┌──────▼────────┐       ┌────▼─────────┐
│  IDE A (ZCode) │       │  IDE B (Claude) │
│ ~/.agents/skills/│      │ ~/.claude/skills/│
└──────┬─────────┘       └────┬──────────┘
       │                        │
       │ Pull (手动/启动时)     │ Pull (手动/启动时)
       │ Push (安装/修改后自动) │ Push (安装/修改后自动)
       └────────────┬───────────┘
                    │
           ┌───────▼──────┐
           │ Local Git    │
           │ Repo         │
           │ ~/.skill-    │
           │   manager/   │
           │   repo/      │
           └──────────────┘
```

### 实施阶段

#### Phase 1：修复 Sync 基础（P0）
1. **修复 `skills_dir` 路径**
   - 当前 `main.rs` 指向 `~/.skill-manager/`（错误）
   - 改为通过 Registry 收集所有 skills，统一复制到 sync repo

2. **实现远程 push/fetch**
   - 在 `src/sync/git.rs` 中实现真正的 `Remote::fetch()` 和 `Remote::push()`
   - 添加 SSH key 认证回调（默认读取 `~/.ssh/id_rsa`）
   - 处理内容哈希，避免不必要的 commit（基于 SKILL.md 内容计算 SHA256）

3. **GitSync ↔ Store 集成**
   - push/pull 后更新 SQLite store 的 sync_status、sync_hash、last_sync_time
   - 在 TUI/GUI 中显示 last synced 时间

#### Phase 2：自动 Push（P0）
1. **SkillManager Hooks**
   - 在 `SkillManager` 添加可选的 `post_op_callback`
   - `install_to()` → 成功后自动 `GitSync::push()`
   - `uninstall_from()` → 成功后自动 `GitSync::push()`
   - `toggle_enabled()` → 成功后自动 `GitSync::push()`

2. **Push 失败处理**
   - 网络失败：显示警告，不阻塞操作，下次操作时重试
   - 认证失败：引导用户配置 SSH key

#### Phase 3：TUI/GUI 同步 UI（P1）
1. **TUI 同步**
   - `s` 键：触发 sync（显示 push/pull 选项菜单）
   - 底部状态栏显示 `Last synced: 2 min ago` / `● 3 unsynced`
   - `Shift+S`：强制 pull（从远程拉取最新）

2. **GUI 同步**
   - 工具栏添加 `🔄 Sync` 按钮
   - 状态栏显示 sync 状态和上次时间
   - Sync 下拉菜单：Push / Pull / Status

3. **配置扩展（config.yaml）**
   ```yaml
   git_remote_url: https://github.com/yourname/shared-skills.git
   auto_push: true           # 安装/修改后自动 push
   auto_pull_on_start: false # 启动时自动 pull（默认关闭）
   ssh_key_path: ~/.ssh/id_rsa
   ```

#### Phase 4：版本历史 + 冲突处理（P1）
1. **版本历史**
   - 基于 Git commit history（自然支持）
   - TUI/GUI 中添加 "History" 选项查看某 skill 的修改记录

2. **冲突处理**
   - Fast-forward：无冲突，自动合并
   - Diverged（远程有新修改）：显示冲突提示，让用户选择保留本地/远程/手动合并
   - 实现 `skill-manager sync --resolve-conflict` CLI 命令

### 修改文件清单

| 阶段 | 文件 | 修改 |
|------|------|------|
| Phase 1 | `src/sync/git.rs` | 实现 fetch/push、SSH 认证、内容哈希 |
| Phase 1 | `src/main.rs` | 修复 Sync 命令 skills_dir |
| Phase 1 | `src/sync/store.rs` | 添加 sync 状态追踪 |
| Phase 2 | `src/core/manager.rs` | 添加 post-op hook |
| Phase 2 | `src/config.rs` | 添加 auto_push 配置 |
| Phase 3 | `src/tui/app.rs` | 实现 `s` 键 sync |
| Phase 3 | `src/gui/app.rs` | 添加 Sync 按钮 |
| Phase 3 | `src/config.rs` | 添加 auto_pull_on_start、ssh_key_path |
| Phase 4 | `src/sync/git.rs` | 冲突检测/解决 |
| Phase 4 | `src/tui/` | History 视图 |

### 快速启动（第一阶段目标）

第一阶段完成后，用户可以使用：

```bash
# 1. 配置远程仓库
skill-manager init
cat >> ~/.skill-manager/config.yaml << 'EOF'
git_remote_url: git@github.com:yourname/shared-skills.git
auto_push: true
EOF

# 2. 安装技能（自动 push）
skill-manager install securecoder-persona --from antigravity --to zcode
# → 自动 push 到远程

# 3. 在另一台机器拉取最新
skill-manager sync --pull

# 4. 查看同步状态
skill-manager sync --status
```

### 预期效果

- ✅ 安装/修改 skills 后自动同步到 Git 远程仓库
- ✅ 每台机器的 IDE 都能拉取最新 skills
- ✅ Git commit 历史保留版本记录
- ✅ TUI/GUI 显示同步状态和上次时间
- ✅ 冲突时提示用户选择保留策略