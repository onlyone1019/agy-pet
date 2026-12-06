# Agy Pet

基于 **Tauri v2 + Antigravity Sidecar** 的跨平台（macOS & Windows）桌面悬浮宠物插件。

- **独立宠物与配置目录**：宠物存放在 `~/.antigravity/pets/`，配置存放在 `~/.antigravity/pet-config.json`，与插件源码及 Codex 目录完全解耦。
- **零修改兼容 Codex 社区桌宠格式**：支持任意标准 `pet.json` + `spritesheet.webp`/`.png`（同时兼容 v1 `8×9` 与 v2 `8×11` 精灵图）。
- **Antigravity Sidecar 独立可视化设置面板**：像 `agy-powertools` 一样挂载在 Antigravity 右侧辅助面板（`+` → **Agy Pet**），一键启停、导入宠物文件夹、切换角色、调节尺寸与透明度、测试动画。
- **默认原地安静待机**：默认关闭随机巡逻（可在面板里按需开启），仅在待机呼吸及 Antigravity 思考 / 查阅 / 写代码 / 跑命令 / 完成 / 报错时实时切换动画与气泡。

---

## 一键安装（发版后免编译）

将本仓库推送到 GitHub 并打上版本标签（如 `git tag v1.0.0 && git push --tags`），GitHub Actions 会自动编译 **macOS arm64 / macOS x64 / Windows x64** 三个平台的预编译包并发布到 GitHub Releases。

### macOS / Linux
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
# macOS / Linux
./install.sh

# Windows (PowerShell)
.\install.ps1
```

---

## 使用方式

1. 打开 Antigravity，在右侧辅助面板点击 **`+` → Agy Pet** 打开独立设置面板。
2. 点击 **「导入宠物文件夹」** 选择包含 `pet.json` 和 `spritesheet.webp`/`.png` 的宠物目录（或直接放到 `~/.antigravity/pets/` 后点刷新）。
3. 点击 **「启动桌宠」** 即可在桌面上看到透明置顶的悬浮宠物。

## 卸载

```bash
# macOS / Linux
./uninstall.sh

# Windows (PowerShell)
.\uninstall.ps1
```

> 卸载插件不会删除 `~/.antigravity/pets/` 中你保存的宠物资产。
