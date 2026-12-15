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
- **存储**：SQLite，Rust 侧 `rusqlite`（bundled）。数据目录 `%APPDATA%\com.kexuejia.flashcard\`：`flashcard.db` + `audio\<单词id>.mp3`
- **网络**：Rust 侧 `reqwest`，只用于下载发音
- **包管理**：pnpm

## 产品定位

**英文单词**记忆卡片。每张卡 = 一个英文单词 + 词性 + 备注（释义、例句等都写在备注里）。

## 功能

已完成：
- 单词添加 / 删除（单词大小写不敏感去重；删除时同时删掉对应 mp3）
- 编辑：列表里点「编辑」行内修改单词 / 词性 / 备注，回车保存、Esc 取消；拼写变了（忽略大小写）会删掉旧 mp3 并重新下载发音，复习进度保留
- 搜索：前端过滤，匹配单词 / 词性 / 备注（不区分大小写），Ctrl+F 聚焦、Esc 清空
- **读音（必须有）**：
  - 添加单词时若联网，从有道发音接口 `dict.youdao.com/dictvoice?type=2&audio=<词>`（美音）下载 mp3 存到本地，之后离线也能播放
  - 没有真人发音时，前端用 `speechSynthesis` 调 Windows 自带英文语音（David / Zira / Mark）朗读
  - 列表里可点「获取真人发音」重试
  - 注：dictionaryapi.dev 的音频链接已失效（403/404），不要再用
- **复习**：显示单词（可自动发音）→ 翻面看词性/备注 → "重来 / 困难 / 良好 / 简单"评分
  - 快捷键：空格/回车 翻面，1–4 评分，R 重听
  - 队列 = 到期时间 ≤ 本地今天结束 的词（最早到期在前）+ 所有新词；"重来"的词放回队尾当次再练
  - 调度：简化版 SM-2（`srs.rs`），以天为单位；新词 困难1天/良好2天/简单4天；重来 10 分钟后再出现
  - 单词页显示"新词 / 今天复习 / N天后复习"，复习标签上有待复习数徽标

待做（按大致顺序）：
1. 导入导出：CSV / JSON，用于备份和批量建卡
2. 每日新词上限、复习统计
3. 调度可考虑换 FSRS
4. 图片（用户暂时不要，以后再说）

## 代码结构

- `src-tauri/src/db.rs`：表结构迁移（`PRAGMA user_version`）与增删查、复习队列，纯函数 + 内存库单测
- `src-tauri/src/srs.rs`：间隔重复调度纯函数 + 单测
- `src-tauri/src/audio.rs`：下载真人发音
- `src-tauri/src/lib.rs`：Tauri 命令 `list_words / add_word / update_word / delete_word / fetch_audio / get_audio / review_queue / review_word`
- `src/api.ts`：前端调用封装、播放逻辑（mp3 字节经 `get_audio` 取回转 Blob 播放）、时间格式化
- `src/App.tsx`：顶部「单词 / 复习」标签切换
- `src/WordList.tsx`：单词列表、添加删除、行内编辑、搜索
- `src/Review.tsx`：复习界面

## 数据模型（schema 版本 2）

- `words(id, word UNIQUE NOCASE, pos, note, audio_file, created_at)`
- `review_state(word_id PK, due_at, reps, lapses, ease, interval_days)` —— 没有行 = 新词
- `review_log(id, word_id, rating 1-4, reviewed_at)`
- 删除单词时在事务里一并删 review_state / review_log

改表结构时在 `db::migrate` 里加新版本迁移，不要直接破坏已有用户数据。

## 常用命令

```powershell
pnpm install            # 安装依赖
pnpm tauri dev          # 开发模式运行
pnpm tauri build        # 打包 exe（输出在 src-tauri/target/release/）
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
