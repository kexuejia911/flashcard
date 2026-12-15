# CLAUDE.md

本文件为 Claude Code 在本仓库工作时提供指引。

## 项目简介

一个随手做的**本地 flashcard（记忆卡片）桌面软件**，目标产物是 **Windows 下可直接运行的 `.exe`**。

- 纯本地、离线使用，不需要账号、不连服务器
- 数据保存在本机（用户目录下），可导入 / 导出备份
- 仓库：https://github.com/kexuejia911/flashcard

## 沟通约定

- 始终用**中文**交流；代码注释、commit message 也优先用中文（标识符用英文）
- 这是个人随手项目：优先**简单、能跑**，不要过度设计，不要引入不必要的依赖
- 改动尽量小步，每完成一个可用功能就停下来让我看

## 技术栈（已确定）

> 若后续调整方案，请同步更新本节。

- **框架**：Tauri 2（Rust 后端 + Web 前端），打包出体积小的单个 Windows exe / 安装包
- **前端**：TypeScript + React + Vite
- **存储**：SQLite（通过 `tauri-plugin-sql` 或 Rust 侧 `rusqlite`），数据库文件放在 `%APPDATA%/flashcard/`
- **包管理**：pnpm

## 核心功能（MVP）

1. **卡组（Deck）管理**：新建、重命名、删除卡组
2. **卡片（Card）管理**：正面 / 背面文本，增删改查，支持简单 Markdown
3. **复习**：显示正面 → 翻面 → 按"重来 / 困难 / 良好 / 简单"评分
4. **间隔重复调度**：先用 SM-2，之后可换 FSRS；调度逻辑写成纯函数，方便单测
5. **导入导出**：CSV / JSON 导入导出，用于备份和批量建卡

后续可选：图片、标签、搜索、统计图表、快捷键复习、深色模式。

## 数据模型（初稿）

- `decks(id, name, created_at)`
- `cards(id, deck_id, front, back, created_at, updated_at)`
- `review_state(card_id, due_at, interval, ease, reps, lapses)`
- `review_log(id, card_id, rating, reviewed_at)`

改表结构时需写迁移，不要直接破坏已有用户数据。

## 常用命令

```powershell
pnpm install            # 安装依赖
pnpm tauri dev          # 开发模式运行
pnpm tauri build        # 打包 exe（输出在 src-tauri/target/release/）
pnpm test               # 运行前端单测
cargo test --manifest-path src-tauri/Cargo.toml   # 运行 Rust 单测
```

## 环境说明

- 开发机为 Windows 11，命令以 PowerShell 为准
- 打包需要：Node.js、pnpm、Rust 工具链（MSVC）、WebView2（Win11 自带）
- 已装位置：Rust 在 `C:\Users\steve\.rustup` / `.cargo`，VS C++ Build Tools 在 `C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools`
- 工具只装在 C 盘默认位置或本项目文件夹内，不要装到其他地方；pnpm 包缓存通过 `pnpm-workspace.yaml` 的 `storeDir` 放在项目内 `.pnpm-store/`

## 开发约定

- 调度算法、导入导出解析等核心逻辑必须有单元测试
- UI 文案默认中文
- 不提交构建产物（`dist/`、`src-tauri/target/`）和本地数据库文件
