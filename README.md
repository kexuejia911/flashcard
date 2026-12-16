# Flashcard

[简体中文](#简体中文) | [English](#english)

---

## 简体中文

一款纯本地的 Windows **英文单词记忆卡片**桌面软件。输入单词即可通过内置离线词库自动补全音标、词性与中英文释义，并基于 FSRS 算法智能安排复习。数据完全存储在本地，无需注册账号。

### 下载安装

1. 前往 [Releases](https://github.com/kexuejia911/flashcard/releases/latest) 下载安装包：`Flashcard_x.y.z_x64-setup.exe`（推荐）或 `Flashcard_x.y.z_x64_en-US.msi`。
2. 运行安装程序。安装包未做代码签名，若 Windows SmartScreen 提示「Windows 已保护你的电脑」，点击「更多信息 → 仍要运行」即可。
3. 系统要求：Windows 10 / 11（64 位）。如系统缺少 WebView2 运行库，安装程序会自动联网安装。

离线词库已随安装包附带，查词与复习无需联网；仅首次播放真人发音时需要网络。签名与联网说明见下方[代码签名政策](#代码签名政策)与[隐私政策](#隐私政策)。

### 核心功能

- **离线词库查词**：添加单词只需输入英文（备注可选），无需联网即可获取音标、词性及中英文释义（基于 ECDICT）；未收录单词禁止添加，并给出拼写相近候选词。
- **自定义编辑与例句**：支持修改词性、中英文释义（标记为「已编辑」，可一键「恢复默认释义」），并可自行编写英文例句与翻译（复习翻面时自动高亮目标词）。
- **中英文释义切换**：可在「设置」中切换释义语言，复习时亦可点击「中 / EN」或按 `L` 键临时切换；使用英文释义时隐藏例句翻译，无英文释义时自动回退中文。
- **真人发音与离线缓存**：首次播放时从有道在线接口下载美式真人发音并缓存至本地，后续支持离线播放；无网络或暂无真人发音时自动回退至系统语音，亦可在设置中关闭在线下载。
- **单词本与内置词表**：支持创建、重命名、删除彩色单词本（删除仅移除分类，保留单词与进度），可按单个单词本定向复习；内置中考、高考、四级、六级、考研、雅思、托福、GRE 及美国入籍考试词表，支持按词频一键导入（导入前弹框确认新增词数）。
- **灵活筛选与管理**：支持搜索单词、释义、例句、备注及单词本；按状态（今日待复习 / 未学习 / 学习中 / 巩固中 / 已掌握 / 星标 / 易忘词 / 已暂停）与单词本筛选；支持星标、暂停复习、重置进度与删除（均需二次确认，删除仅保留发音缓存）。
- **生存挑战**：用已学过的单词出四选一（看词选义 / 看义选词 / 听音选词，可勾选、可按单词本出题），共 3 条命，答错扣一条，命用完或全部答完即结束；记录最高分与最长连对，结算时列出答错的单词。挑战不影响复习进度。
- **成就**：单词所有已启用复习方式的间隔都达到 21 天即视为真正记住，复习时弹出提示并收进「掌握墙」，记录掌握日期、用时、复习与答错次数（之后遗忘也保留）；「年度总结」按年展示复习次数与天数、最长连续、新学与掌握数、每月柱状图和年度高光（最拼的一天、最常复习的时段、最难缠的单词）；「成就徽章」分铜银金多档，未解锁的显示进度。
- **学习统计与系统提醒**：提供今日复习、今日新学、今日记忆率、连续复习天数、学习进度分布、近 30 天复习记录及未来 7 天待复习预测；支持系统通知提醒、关闭窗口最小化到托盘、开机自启动及单实例唤起。
- **阅读与界面体验**：索引卡视觉风格，浅色/深色模式跟随系统，支持中英双语界面、窗口放大自动等比缩放，以及 **Literata**（默认印刷体）与 **Andika**（易读无衬线体）两款英文字体（禁用斜体，清晰区分 `I`、`l`、`1`）。

### 复习方式与调度

在「设置」中可自由勾选以下复习方式（至少保留一种）：

- **看词识义**（默认）：看单词、听发音，回忆释义
- **看义想词**：看释义回忆对应英文单词
- **看义拼写**：看释义拼写单词（不区分大小写）
- **听音拼写**：听发音拼写单词（按 `R` 重播）

拼写卡拼写正确时可评为「困难 / 良好 / 简单」，拼写错误自动记为「重来」。

**调度机制（FSRS-5）**：

- 每种复习方式对应一张独立卡片并分别排期；每个单词每日仅出一张卡片，默认开启「随机打乱复习顺序」。
- 采用 [FSRS](https://github.com/open-spaced-repetition/fsrs4anki/wiki/The-Algorithm)（FSRS-5）算法，根据卡片记忆稳定性与难度动态计算间隔，无固定天数；可在「设置」中调整**目标记忆保持率**（70%–97%，默认 90%）。
- **学习中 / 重新学习**：新卡及遗忘卡片需完成当日短间隔步骤（未到时间时显示倒计时，可点「提前复习」）；**巩固中 / 已掌握**：按天间隔复习并带有随机错峰抖动，所有已启用方式间隔均达到 21 天即视为「已掌握」。
- **自动参数优化**：跨天复习满 400 次后，后台自动依据个人复习记录优化记忆参数，此后复习量每增长 20% 重新评估更新。
- **每日新卡上限**：默认每日 20 张（每种复习方式各计一张），到期复习卡片不受上限限制。

### 快捷键

| 页面 | 按键 | 功能 |
| --- | --- | --- |
| 单词页 | `Ctrl+F` / `Esc` | 聚焦搜索框 / 清空搜索、取消编辑 |
| 编辑单词 | `Ctrl+Enter` | 保存修改 |
| 复习页 | `Space` / `Enter` | 开始复习、翻面、检查拼写、拼错后继续 |
| 复习页 | `1` / `2` / `3` / `4` | 评分为 重来 / 困难 / 良好 / 简单 |
| 复习页 | `R` / `E` | 播放发音 / 朗读例句 |
| 复习页 | `M` / `S` | 添加或取消星标 / 暂停复习 |
| 复习页 | `L` | 切换中英文释义 |
| 复习页 | `Ctrl+Z` | 撤销上一步评分或暂停（可连续撤销） |
| 挑战页 | `Space` / `Enter` | 开始挑战、答错后下一题 |
| 挑战页 | `1` / `2` / `3` / `4` | 选择对应选项 |
| 挑战页 | `R` | 播放发音（看义选词作答前不可用） |

### 导入导出与数据存储

在「设置」页底部进行数据迁移与备份：

- **JSON 备份**：包含全部单词内容、复习进度与掌握时间，适合跨设备恢复（发音将在播放时重新下载）。
- **CSV / TXT 表格**：支持 Excel 编辑，不含复习进度。无表头时默认第 1 列为单词、第 2 列为中文释义；有表头时自动识别中英文列名（单词/`word`、词性/`pos`、中文释义/`meaning`、英文释义/`definition`、英文例句/`example`、例句翻译/`exampleZh`、备注/`note`、单词本/`list`），兼容逗号/Tab 分隔及 UTF-8/GBK 编码。
- 导入时自动跳过已存在及词库未收录单词（已存在单词仍会归入指定单词本），未填写释义自动补全词库默认释义。
- **本地数据目录**：`%APPDATA%\com.kexuejia.flashcard\`，包含 `flashcard.db`（SQLite 数据库）与 `audio\`（发音缓存），复制该目录即可完整备份。

### 数据来源与开源组件

- **词库**：[ECDICT](https://github.com/skywind3000/ECDICT)（MIT 协议，许可文件见 `src-tauri/resources/ECDICT-LICENSE.txt`）
- **考试词表**：中考至 GRE 来自 ECDICT 标签；美国入籍考试词汇整理自美国移民局（USCIS）公开词表（公有领域，见 `scripts/presets/uscis.txt`）
- **真人发音**：首次播放时按需请求有道词典网页版发音接口（非官方接口，不可用时自动回退系统语音；软件及仓库不含任何有道数据）
- **图标与字体**：[Lucide](https://lucide.dev)（ISC）、[Literata](https://github.com/googlefonts/literata) 与 [Andika](https://software.sil.org/andika/)（SIL OFL 1.1）

### 本地开发

**技术栈**：Tauri 2（Rust）+ React + TypeScript + Vite + SQLite。  
**环境依赖**：Node.js、pnpm、Rust（MSVC 工具链）、Visual Studio C++ 生成工具、WebView2（Windows 11 自带）、Python 3（仅标准库，用于生成词库）。

```powershell
pnpm install                                    # 安装前端依赖
python scripts/build_ecdict.py                  # 生成离线词库 src-tauri/resources/ecdict.db
pnpm tauri dev                                  # 启动开发模式
pnpm tauri build                                # 本地打包（产物在 src-tauri/target/release/）
cargo test --manifest-path src-tauri/Cargo.toml # 运行 Rust 单元测试
```

### 代码签名政策

Windows 安装包目前未签名。计划申请 SignPath Foundation 的免费代码签名，通过后发布的安装包将带有签名：Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org)

- 安装包只由 GitHub Actions 从本仓库源码自动构建（[`release.yml`](.github/workflows/release.yml)），每次签名均需人工批准
- 提交者与审核者：[kexuejia911](https://github.com/kexuejia911)
- 签名批准者：[kexuejia911](https://github.com/kexuejia911)

### 隐私政策

本软件不收集、不上传任何个人数据，单词、复习记录与设置仅保存在本机。仅在以下情况联网：

- **真人发音**：首次播放某个单词时，向有道词典发音接口（`dict.youdao.com`）发送该单词以下载音频，此请求受有道的隐私政策约束。可在「设置 → 发音设置」关闭「使用真人发音」，关闭后不再联网。
- **WebView2 运行库**：仅当系统缺少该运行库时，安装程序会从微软下载安装。

以上说明也会在安装程序的「许可与隐私说明」页中展示。

### 许可证

本项目代码采用 [MIT License](LICENSE) 开源；内置词库、字体与图标等第三方资源分别遵循其各自许可证（见上方「数据来源与开源组件」）。

---

## English

A local-first Windows desktop **English vocabulary flashcard** app. Enter any English word to auto-fill phonetics, parts of speech, and Chinese/English definitions from the bundled offline dictionary, and review on an adaptive FSRS schedule. All data stays on your device — no account required.

### Download & Install

1. Download an installer from [Releases](https://github.com/kexuejia911/flashcard/releases/latest): `Flashcard_x.y.z_x64-setup.exe` (recommended) or `Flashcard_x.y.z_x64_en-US.msi`.
2. Run the installer. The installer is not code-signed, so if Windows SmartScreen shows "Windows protected your PC", click "More info → Run anyway".
3. Requirements: Windows 10 / 11 (64-bit). If the WebView2 runtime is missing, the installer downloads and installs it automatically.

The offline dictionary is bundled with the installer, so lookups and reviews work without internet; a connection is only needed the first time a recorded pronunciation is played. See the [Code signing policy](#code-signing-policy) and [Privacy policy](#privacy-policy) below.

### Features

- **Offline Dictionary Lookup**: Add words with just the English term (optional note). Phonetics, parts of speech, and Chinese/English definitions are loaded instantly offline from ECDICT; unrecognized words are rejected with spelling suggestions.
- **Custom Editing & Examples**: Customize parts of speech and definitions (marked as "Edited", with one-click restore to dictionary defaults), and write your own example sentences with translations (target words are highlighted during review).
- **Bilingual Definitions**: Switch between Chinese and English definitions in Settings, or toggle on the fly with `中 / EN` or `L` during review. Chinese example translations hide in English mode, and missing English definitions automatically fall back to Chinese.
- **Recorded Pronunciation & Caching**: On first playback, US pronunciation audio is fetched from Youdao's web endpoint and cached locally for offline playback, falling back to the system voice when unavailable. Online downloads can be disabled in Settings.
- **Word Lists & Built-in Exam Packs**: Create, rename, and delete color-coded word lists (deleting a list preserves its words and progress) for focused review sessions. Includes one-click frequency-sorted imports (with a confirmation dialog showing how many words will be added) for Zhongkao, Gaokao, CET-4, CET-6, Kaoyan, IELTS, TOEFL, GRE, and US Citizenship (USCIS) vocabulary.
- **Filtering & Organization**: Search across words, definitions, examples, notes, and lists; filter by status (Due today / New / Learning / Young / Mastered / Starred / Leeches / Suspended) or word list; star, suspend, reset progress, or delete words (audio cache is preserved on deletion).
- **Survival Challenge**: Multiple-choice quizzes built from words you've learned (Word → meaning / Meaning → word / Audio → word, selectable and scoped by word list). You have 3 lives and lose one per mistake; the round ends when you run out or answer every word. Best score and longest streak are recorded, and missed words are listed at the end. Challenges don't affect review progress.
- **Achievements**: A word counts as truly learned once every enabled review method reaches a 21-day interval. You get a toast during review and the word lands on the **Mastery wall** with its date, days taken, reviews and misses (kept even if forgotten later). **Year in review** shows yearly reviews and review days, longest streak, new and mastered words, a monthly chart and highlights (busiest day, favorite time of day, toughest words). **Badges** come in bronze, silver and gold tiers, with progress shown for locked ones.
- **Statistics & Reminders**: Track daily reviews, new cards, recall rate, streak, mastery distribution, 30-day review history, and a 7-day forecast. Supports system notifications, minimize-to-tray on close, launch at Windows startup, and single-instance window activation.
- **Reading-Friendly UI**: Index-card aesthetic, automatic system light/dark mode, Chinese/English UI, automatic scaling on large windows, and a choice between **Literata** (classic book serif, default) and **Andika** (learner-friendly sans-serif) — no italics, with clear distinction between `I`, `l`, and `1`.

### Review Methods & Scheduling

Enable one or more review methods in Settings:

- **English → meaning** (default): See the word, hear audio, and recall the definition
- **Meaning → English**: Recall the English word from its definition
- **Spell from meaning**: Type the English word from its definition (case-insensitive)
- **Spell from audio**: Type the word from pronunciation alone (`R` to replay)

On spelling cards, correct answers are rated **Hard / Good / Easy**, while incorrect answers are recorded as **Again**.

**FSRS-5 Scheduling**:

- Each review method is tracked as an independent card with its own schedule. At most one card per word appears per day, with **Shuffle review order** enabled by default.
- Powered by [FSRS](https://github.com/open-spaced-repetition/fsrs4anki/wiki/The-Algorithm) (FSRS-5), dynamically computing intervals from each card's memory stability and difficulty without fixed schedules. **Target retention** is configurable in Settings (70%–97%, default 90%).
- **Learning / Relearning**: New and forgotten cards go through same-day short steps (with a countdown timer and a "Review now" option); **Young / Mastered**: scheduled in fuzzed daily intervals, with words marked **Mastered** once every enabled method reaches an interval of 21 days or more.
- **Automatic Model Tuning**: Once you accumulate 400 reviews spaced a day or more apart, the app automatically optimizes FSRS parameters in the background to fit your memory curve, re-evaluating every 20% growth in reviews.
- **Daily New Card Limit**: Defaults to 20 cards per day (counted per review method); due review cards are never capped.

### Keyboard Shortcuts

| Page | Key | Action |
| --- | --- | --- |
| Words | `Ctrl+F` / `Esc` | Focus search / clear search or cancel editing |
| Edit word | `Ctrl+Enter` | Save changes |
| Review | `Space` / `Enter` | Start review, show answer, check spelling, continue after error |
| Review | `1` / `2` / `3` / `4` | Rate as Again / Hard / Good / Easy |
| Review | `R` / `E` | Play word audio / read example aloud |
| Review | `M` / `S` | Toggle star / suspend word |
| Review | `L` | Toggle Chinese / English definitions |
| Review | `Ctrl+Z` | Undo last rating or suspension (multi-step) |
| Challenge | `Space` / `Enter` | Start a round / next question after a mistake |
| Challenge | `1` / `2` / `3` / `4` | Choose an option |
| Challenge | `R` | Play audio (not before answering Meaning → word) |

### Import, Export & Data Storage

Available at the bottom of the Settings page:

- **JSON Backup**: Exports all word data, review progress and mastery dates for migrating or restoring across devices (audio is re-downloaded on playback).
- **CSV / TXT Tables**: Excel-compatible export without review progress. Headerless files map column 1 to word and column 2 to Chinese definition; header rows auto-detect English or Chinese column names (`word`, `pos`, `meaning`, `definition`, `example`, `exampleZh`, `note`, `list`), supporting comma/tab delimiters and UTF-8/GBK encodings.
- Existing words and words missing from the dictionary are skipped during import (existing words are still added to the specified word list); empty definitions fall back to the dictionary.
- **Local Data Folder**: `%APPDATA%\com.kexuejia.flashcard\` containing `flashcard.db` (SQLite) and `audio\` (cached MP3s). Back up this folder to preserve all data.

### Data Sources & Credits

- **Dictionary**: [ECDICT](https://github.com/skywind3000/ECDICT) (MIT License; see `src-tauri/resources/ECDICT-LICENSE.txt`)
- **Exam Word Lists**: Zhongkao through GRE sourced from ECDICT tags; US Citizenship vocabulary compiled from official USCIS reading/writing lists (public domain; see `scripts/presets/uscis.txt`)
- **Pronunciation**: Fetched on demand on first playback from Youdao Dictionary's web endpoint (unofficial; falls back to system TTS when unavailable; no Youdao content is bundled)
- **Icons & Fonts**: [Lucide](https://lucide.dev) (ISC), [Literata](https://github.com/googlefonts/literata) & [Andika](https://software.sil.org/andika/) (SIL OFL 1.1)

### Development

**Stack**: Tauri 2 (Rust) + React + TypeScript + Vite + SQLite.  
**Prerequisites**: Node.js, pnpm, Rust (MSVC toolchain), Visual Studio C++ Build Tools, WebView2 (built into Windows 11), and Python 3 (standard library only, for building the dictionary).

```powershell
pnpm install                                    # Install frontend dependencies
python scripts/build_ecdict.py                  # Build offline dictionary src-tauri/resources/ecdict.db
pnpm tauri dev                                  # Run in development mode
pnpm tauri build                                # Build local release binaries & installers
cargo test --manifest-path src-tauri/Cargo.toml # Run Rust unit tests
```

### Code Signing Policy

Windows installers are currently unsigned. We plan to apply for free code signing from SignPath Foundation; once approved, installers will be signed: Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org)

- Installers are built only by GitHub Actions from this repository's source ([`release.yml`](.github/workflows/release.yml)), and every signing request is manually approved
- Committers and reviewers: [kexuejia911](https://github.com/kexuejia911)
- Approvers: [kexuejia911](https://github.com/kexuejia911)

### Privacy Policy

This program does not collect or upload any personal data; words, review history, and settings stay on your device. It connects to the network only in these cases:

- **Recorded pronunciation**: The first time a word is played, the word is sent to Youdao Dictionary's pronunciation endpoint (`dict.youdao.com`) to download the audio; this request is subject to Youdao's privacy policy. Turn off "Use recorded pronunciation" under Settings → Pronunciation to stop all such requests.
- **WebView2 runtime**: The installer downloads it from Microsoft only if it is missing from the system.

This notice is also shown on the installer's License & Privacy page.

### License

This project is licensed under the [MIT License](LICENSE). Third-party data, fonts, and icons remain subject to their respective licenses (see "Data Sources & Credits" above).
