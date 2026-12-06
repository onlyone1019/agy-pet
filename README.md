<div align="center">
  <img src="assets/logo.svg" alt="Agy Pet Logo" width="96" height="96" />
  <h1>Agy Pet</h1>
  <p><strong>基于 Tauri v2 + Antigravity Sidecar 的跨平台桌面悬浮宠物插件</strong></p>
  <p>实时同步 Agent 任务状态 · 兼容 Codex 桌宠格式 · 内置 AI 一键孵化专属桌宠</p>

  <p>
    <a href="https://github.com/onlyone1019/agy-pet/releases">
      <img src="https://img.shields.io/github/v/release/onlyone1019/agy-pet?style=flat-square&color=6366f1" alt="Release" />
    </a>
    <img src="https://img.shields.io/badge/platform-macOS%20%7C%20Windows-0ea5e9?style=flat-square" alt="Platform" />
    <img src="https://img.shields.io/badge/Tauri-v2-24c8db?style=flat-square" alt="Tauri v2" />
    <img src="https://img.shields.io/badge/Rust-1.89%2B-f97316?style=flat-square" alt="Rust 1.89+" />
    <a href="LICENSE">
      <img src="https://img.shields.io/badge/license-MIT-10b981?style=flat-square" alt="MIT License" />
    </a>
  </p>
</div>

---

## 核心特性

- **开箱即用默认吉祥物**：内置原创像素四芒星精灵 **「星灵 · Lumina」（`agy-spark`）**，首次安装自动部署至 `~/.antigravity/pets/`，启动即上线。
- **内置 `hatch-pet` AI 孵化 Skill**：在 Antigravity 中直接描述角色或附上参考图，自动按 Codex v2（`1536×2288`、`8×11`）标准生成精灵表、去底校验并热切换上线。
- **零修改兼容 Codex 社区桌宠**：独立资产目录 `~/.antigravity/pets/` 与独立配置 `~/.antigravity/pet-config.json`，直接兼容标准 `pet.json` + `spritesheet.webp` / `.png`（v1 & v2）。
- **轻量悬浮伴侣 HUD**：
  - **三键磨砂胶囊**：快捷文本开新会话、原生语音识别（macOS `SFSpeechRecognizer` / Windows `System.Speech`，识别后二次确认）开新会话、任务卡片展开/收起（原位锚定不跳动）。
  - **多会话实时任务卡片**：最多同时展示 4 个活跃主会话的真实执行进度，自动过滤子代理噪音，任务结束后自动收起。
  - **细腻交互体验**：支持 16 方向眼神跟随鼠标、可选桌面巡逻（默认安静待机）、OS 级单实例文件锁，以及随 Antigravity 一起启停的心跳看门狗。
- **Antigravity Sidecar 可视化面板**：挂载在右侧辅助面板（`+` → **Agy Pet**），提供一键启停、宠物画廊预览/导入、缩放与透明度实时调节。

---

## 快速安装

### 让 AI 一键帮你安装（最简单）

直接复制下面这句话发给 **Antigravity**，让 AI 根据你的系统自动下载并完成安装：

```text
请帮我安装 Agy Pet 插件（仓库地址：https://github.com/onlyone1019/agy-pet）。请根据我当前的操作系统（macOS 使用 install.sh，Windows 使用 install.ps1）从 GitHub Releases 自动下载并安装最新版，环境变量设置 AGY_PET_REPO="onlyone1019/agy-pet"，安装完成后确认插件已就绪并帮我启动桌面宠物。
```

### 手动一键安装（免编译）

通过 GitHub Releases 自动下载对应平台的预编译二进制与插件包，无需安装 Rust 工具链：

**macOS (Apple Silicon / Intel)**
```bash
AGY_PET_REPO="onlyone1019/agy-pet" curl -fsSL https://raw.githubusercontent.com/onlyone1019/agy-pet/main/install.sh | sh
```

**Windows (PowerShell)**
```powershell
$env:AGY_PET_REPO="onlyone1019/agy-pet"
irm https://raw.githubusercontent.com/onlyone1019/agy-pet/main/install.ps1 | iex
```

### 本地源码安装（开发模式）

需本机已安装 **Rust >= 1.89** 与 **Node.js**：

```bash
# macOS / Linux
git clone https://github.com/onlyone1019/agy-pet.git
cd agy-pet
./install.sh
```

```powershell
# Windows (PowerShell)
git clone https://github.com/onlyone1019/agy-pet.git
cd agy-pet
.\install.ps1
```

---

## 使用指南

1. **打开控制面板**：启动 Antigravity，在右侧辅助面板点击 **`+` → Agy Pet**。
2. **启动或导入桌宠**：首次安装已自带 **「星灵 · Lumina」**，点击 **「启动桌宠」** 即可上线；也可点击 **「导入宠物」** 导入任意 Codex 规范宠物目录。
3. **语音 / 快捷提问**：点击桌宠下方胶囊的「铅笔」或「声波」图标，可直接输入或口述指令开启新的 Antigravity 会话。
4. **AI 孵化专属桌宠**：在 Antigravity 对话中直接说：
   > “用 `hatch-pet` 帮我孵化一只赛博柴犬桌宠”
   
   支持纯文本描述或附带参考图，自动生成、校验并切换上线。

### 桌宠资产格式

每个宠物目录放在 `~/.antigravity/pets/<pet-id>/` 下，包含 `pet.json` 与 `spritesheet.webp`（或 `.png`）：

| 版本 | 网格尺寸 | 推荐分辨率 | 行动作定义 |
| :--- | :--- | :--- | :--- |
| **v2**（推荐） | `8 × 11` | `1536 × 2288` | Idle / RunRight / RunLeft / Wave / Jump / Failed / Waiting / Running / Review + 16 方向眼神（2 行） |
| **v1** | `8 × 9` | `1536 × 1872` | 9 行基础动作（不含眼神跟随行） |

可使用内置校验脚本检查自定义宠物包是否合规：
```bash
node bin/validate-pet.mjs ~/.antigravity/pets/<pet-id>
```

---

## 项目结构

```text
agy-pet/
├── plugin.json                  # Antigravity 插件清单
├── hooks.json                   # SessionStart / PreInvocation / PostToolUse / Stop 钩子
├── bin/                         # Node.js 钩子、控制与资产校验脚本
├── sidecars/pet-panel/          # Antigravity 右侧可视化配置面板
├── skills/                      # 内置 agy-pet 控制与 hatch-pet 孵化 Skill
├── default-pets/agy-spark/      # 默认内置桌宠「星灵 · Lumina」
├── tauri-pet/                   # Tauri v2 桌面端（Rust + 前端 HUD）
│   ├── Cargo.toml
│   ├── tauri.conf.json
│   ├── ui/index.html            # 桌宠渲染与三键胶囊 HUD
│   ├── voice-helper.swift       # macOS 原生语音识别辅助程序
│   └── src/
│       ├── main.rs              # 轻量二进制入口
│       ├── lib.rs               # Tauri Builder 装配、单实例锁与看门狗
│       ├── paths.rs             # ~/.antigravity/ 私有路径与权限工具
│       ├── config.rs            # 配置读写（原子替换）
│       ├── pets.rs              # 宠物扫描与路径安全校验
│       ├── ipc.rs               # 状态轮询、活跃任务合并与命令队列
│       ├── window.rs            # 窗口缩放锚定、指针与多屏边界
│       ├── voice.rs             # macOS / Windows 原生语音命令
│       └── bridge.rs            # 本机回环 HTTP 桥接与唤起 Antigravity
├── install.sh / install.ps1     # 跨平台安装脚本
└── uninstall.sh / uninstall.ps1 # 跨平台卸载脚本
```

---

## 本地开发与贡献

欢迎提交 Issue 与 Pull Request！在提交 Rust 相关改动前，请确保以下三项检查全部通过（完整工程约定见 [AGENTS.md](AGENTS.md)）：

```bash
# 1. 代码格式检查
cargo fmt --manifest-path tauri-pet/Cargo.toml -- --check

# 2. 静态检查（零警告）
cargo clippy --manifest-path tauri-pet/Cargo.toml --all-targets -- -D warnings

# 3. 单元测试
cargo test --manifest-path tauri-pet/Cargo.toml
```

如需本地构建发布版二进制：
```bash
cargo build --manifest-path tauri-pet/Cargo.toml --release
```

---

## 卸载

```bash
# macOS / Linux
./uninstall.sh

# Windows (PowerShell)
.\uninstall.ps1
```

> 卸载仅移除插件本身，**不会删除** `~/.antigravity/pets/` 中你保存或孵化的宠物资产。

---

## 许可证

本项目基于 [MIT License](LICENSE) 开源。
