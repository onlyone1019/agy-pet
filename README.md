# Agy Pet

基于 **Tauri v2 + Antigravity Sidecar** 的跨平台（macOS & Windows）桌面悬浮宠物插件。

- **开箱即用默认吉祥物**：内置原创高精像素四芒星精灵 **「星灵 · Lumina」（`agy-spark`）**，首次安装自动配置到 `~/.antigravity/pets/`，打开就能直接用。
- **内置 `hatch-pet` 自制宠物 Skill**：在 Antigravity 里直接说「帮我孵化一只 xxx 桌宠」，自动按 Codex v2（`1536×2288`、`8×11`）标准生成、抠图去绿边、校验并热切换上线。
- **零修改兼容 Codex 社区桌宠**：独立宠物目录 `~/.antigravity/pets/`、独立配置 `~/.antigravity/pet-config.json`，支持任意标准 `pet.json` + `spritesheet.webp`/`.png`（v1/v2）。
- **悬浮伴侣 HUD**：
  - 桌宠脚下磨砂三键胶囊：**快捷输入开新会话** / **原生语音识别（二次确认）开新会话** / **展开收起任务卡片**（原位锚定不跳动）。
  - 双行实时任务卡片：支持多主会话并发堆叠、自动保留真实工具步骤、过滤子代理会话，任务完成后自动收起。
  - 支持 16 方向眼神跟随鼠标、默认原地安静待机（巡逻可按需开启）、OS 级单实例锁，以及随 Antigravity 一起启停（含心跳看门狗）。
- **Antigravity Sidecar 独立可视化设置面板**：挂载在 Antigravity 右侧辅助面板（`+` → **Agy Pet**），一键启停、宠物画廊预览与导入、尺寸与透明度实时调节。

---

## 一键安装（免编译）

### macOS
```bash
AGY_PET_REPO="onlyone1019/agy-pet" curl -fsSL https://raw.githubusercontent.com/onlyone1019/agy-pet/main/install.sh | sh
```

### Windows (PowerShell)
```powershell
$env:AGY_PET_REPO="onlyone1019/agy-pet"
irm https://raw.githubusercontent.com/onlyone1019/agy-pet/main/install.ps1 | iex
```

---

## 本地源码安装（开发模式）

```bash
# macOS / Linux (需 Rust >= 1.89)
./install.sh

# Windows (PowerShell, 需 Rust >= 1.89)
.\install.ps1
```

---

## 使用与自制桌宠

1. 打开 Antigravity，在右侧辅助面板点击 **`+` → Agy Pet** 打开设置面板。
2. 首次安装已自带 **「星灵 · Lumina」**，点 **「启动桌宠」** 即可上线；也可点击 **「导入宠物」** 导入任意 Codex 格式宠物文件夹。
3. 想做自己的专属桌宠，直接在 Antigravity 对话中说：**“用 hatch-pet 帮我孵化一只赛博柴犬桌宠”**，或附上参考图即可自动生成并切换。

## 卸载

```bash
# macOS / Linux
./uninstall.sh

# Windows (PowerShell)
.\uninstall.ps1
```

> 卸载插件不会删除 `~/.antigravity/pets/` 中你保存的宠物资产。
