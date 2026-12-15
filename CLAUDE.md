# CLAUDE.md

本文件为 Claude Code 在本仓库工作时提供指引。功能介绍、使用方法、快捷键见 [README.md](README.md)，这里只记开发相关的约定和实现细节。

## 项目简介

个人随手做的**本地英文单词记忆卡片**桌面软件，目标产物是 **Windows 安装包**（Tauri 打出的 NSIS / MSI），装好后点 exe 启动；词库等资源可以作为单独文件随安装包装到程序目录，不要求塞进 exe。纯本地，不需要账号。

- 仓库：https://github.com/kexuejia911/flashcard
- 用户能看到的功能有变化时，同步更新 README.md；实现细节、约定的变化更新本文件

## 沟通约定

- 始终用**中文**交流；代码注释、commit message 也用中文（标识符用英文）
- 优先**简单、能跑**，不要过度设计，不要引入不必要的依赖
- 小步改动，每完成一个可用功能就停下来让用户看
- 用户的产品决定：添加单词时**只填单词（和可选备注）**，词性、释义、音标来自离线词库；**词库里没有的词不让加**；**读音必须有**；图片暂时不做
- **开源合规优先**（用户决定）：软件和仓库里不带任何有道的内容，不从有道抓释义、例句。例句只能用户自己写；只有真人发音在第一次播放时从有道下载到用户本地，不预装

## 技术栈

- **框架**：Tauri 2（Rust 后端 + WebView2 前端）
- **前端**：TypeScript + React + Vite，没有 UI 库，样式全在 `src/App.css`
- **存储**：SQLite，Rust 侧 `rusqlite`（bundled）。数据目录 `%APPDATA%\com.kexuejia.flashcard\`：`flashcard.db` + `audio\<发音缓存id>.mp3`
- **离线词库**：ECDICT（MIT），由 `scripts/build_ecdict.py` 生成 `src-tauri/resources/ecdict.db`（约 43 MB，gitignore 掉，不进仓库），通过 `bundle.resources` 装到程序目录；启动时用 `app.path().resolve("resources/ecdict.db", BaseDirectory::Resource)` 找到，`ATTACH` 成 `ecdict` 库只读用。原始 CSV 缓存在 `.cache/`
- **网络**：Rust 侧 `reqwest`，只用于第一次播放时下载发音
- **包管理**：pnpm

## 代码结构

- `src-tauri/src/db.rs`：建表（`init_schema`）、增删改查、复习队列。函数只依赖 `&Connection`，用内存库做单测
- `src-tauri/src/srs.rs`：FSRS 调度纯函数 + 单测
- `src-tauri/src/audio.rs`：下载真人发音
- `src-tauri/src/ecdict.rs`：整理词库内容的纯函数 + 单测：`format()` 释义（筛词性行、每行最多 4 个义项、a.→adj.）、`phonetic()` 音标、`edit_distance()`（含相邻对调，给拼错的词找候选）
- `scripts/build_ecdict.py`：下载 ECDICT 固定提交的 CSV，生成 `ecdict(word, phonetic, translation, rank)` 表（表结构和 `db::ECDICT_SCHEMA` 一致）
- `src-tauri/src/transfer.rs`：导入导出的格式转换（JSON 备份、CSV 读写、GBK 识别），纯函数 + 单测
- `src-tauri/src/lib.rs`：Tauri 命令 `list_words / add_word / update_word / reset_word_content / delete_word / get_audio / review_queue / review_word / undo_review / set_word_flags / review_stats / export_words / import_words`。`get_audio(word, download)` 本地有就读文件，没有才下载并缓存
- `src/api.ts`：前端调用封装、播放逻辑（mp3 字节经 `get_audio` 取回，转成 Blob 播放；失败就用系统语音；真人发音开关存在 localStorage `audio.online`）、时间格式化、搜索匹配
- `src/App.tsx`：顶栏和「复习 / 单词 / 统计」标签切换（启动默认进复习页）；`useAutoZoom` 在窗口大于 1100×820 时用 webview `setZoom` 整体放大（最多 1.6 倍，需要 `core:webview:allow-set-webview-zoom` 权限）。宽窗口下单词列表、统计页用两列
- `src/WordList.tsx`：单词列表、添加删除、行内编辑（`EditRow`）、搜索、按状态筛选和排序（选择存在 localStorage `words.filter` / `words.sort`）
- `src/Review.tsx`：复习界面、快捷键、例句高亮、撤销评分。撤销靠前端在本次复习里记下每次评分前的单词（不跨会话），`db::undo_review` 用它恢复状态并删掉该词最后一条日志；复习时暂停（S）也进撤销记录，撤销就是取消暂停
- `src/Transfer.tsx`：导入导出面板（用 `@tauri-apps/plugin-dialog` 选文件，读写文件在 Rust 侧）
- `src/Stats.tsx`：统计页（数字卡片、进度条、CSS 柱状图，没用图表库）和设置（每日新词上限、真人发音开关）

## 数据模型

- `ecdict.ecdict(word PK NOCASE, phonetic, translation, rank)`：挂载的只读离线词库。`rank` 是词频排名（COCA，没有就用 BNC，0 表示不知道），给拼错的词排候选用
- `audio_cache(id, word UNIQUE NOCASE, audio_file, updated_at)`：**只缓存发音**。没有行 = 还没下载过；`audio_file` 为 NULL = 查过、有道没有这个词的发音（不再请求）。删单词时不删
- `words(id, word UNIQUE NOCASE, note, pos, meaning, example, example_zh, created_at, suspended, flagged)`：pos / meaning 是**用户改过的内容**，NULL 表示用词库的（`row_to_word` 里用 `ecdict::format` 整理后补上，`Word.customized` 表示有没有改过）；保存编辑时和编辑前词库内容一样的存 NULL（`db::save_fields`）。example / example_zh / note 是用户自己写的
- `suspended` 暂停：不进复习队列、不算进统计的四类和到期预测（统计里单独计数），进度保留；`flagged` 星标，只用于筛选。顽固词不存库，前端按 `lapses >= 4`（`LEECH_LAPSES`）现算
- `review_state(word_id PK, due_at, phase, step, reps, lapses, stability, difficulty, interval_days, last_review)`：没有行就是新词。`phase` 1 学习中 / 2 复习 / 3 重新学习
- `review_log(id, word_id, rating 1-4, reviewed_at)`
- 删除单词时，在同一个事务里一并删除 `review_state` 和 `review_log`，用户写的内容跟着 `words` 行一起没了；`audio_cache` 和 mp3 不删
- 加词、改拼写、导入都要求词在词库里（`db::require_in_dict`，忽略大小写）；没有就报 `WordError::NotInDict`，带上 `db::suggest` 找的候选（同首字母、编辑距离 ≤ 2，按距离再按词频排）
- **第一次发布前不写迁移**（用户决定）：表结构有变化就直接改 `db::init_schema` 里的建表语句，`SCHEMA_VERSION` 保持 1。本地旧库：先导出 JSON 备份，删掉 `flashcard.db`，重启后再导入（复习日志会丢）。发布之后再按 `PRAGMA user_version` 加迁移

## 外部接口

- **只用一个**：有道网页版的发音接口（非官方）`https://dict.youdao.com/dictvoice?type=2&audio=<词>`（type=2 是美音）
  - 返回 `audio/mpeg` 就是成功；返回 JSON 表示没有这个词
  - 只在第一次播放时由 `get_audio` 调用；网络错误不记缓存（下次再试），"没有这个词"记一条 NULL
- 有道的释义 / 例句接口（`jsonapi_s`）**不再使用**（合规），dictionaryapi.dev 的音频链接已失效，也不要用
- 联网失败只影响真人发音，退回系统语音

## 导入导出要点

- 文件路径由前端的系统对话框拿到，传给 Rust 命令；格式按扩展名判断（`.json` 备份，其余按表格）
- JSON 备份格式：`{ app: "flashcard", version: 1, exportedAt, words: [{ word, pos, meaning, example, exampleZh, note, createdAt, review: { dueAt, reps, lapses, intervalDays, stability, difficulty, lastReview, phase, step } | null, suspended, flagged }] }`；也接受直接是单词数组。发布前格式可以直接改，不做旧版兼容。不含 `review_log` 和 mp3
- CSV 导出：UTF-8 带 BOM、CRLF、中文表头。导入：有能认出"单词"列的表头就按表头认列，否则第 1 列单词、第 2 列释义；Tab 分隔自动识别；不是 UTF-8 就按 GBK 解
- `db::import_entries` 整批一个事务，`INSERT OR IGNORE` 跳过已有单词（不覆盖），文件内重复只保留第一个
- 导入时词库里没有的词跳过（`ImportResult.notFound`）；文件里词性 / 释义空着的用词库的，和词库不一样的才存成用户修改

## 复习调度要点

- 自己实现的 FSRS-5（没用 crate，公式就几十行），默认 19 个参数，目标保持率 90%，所以间隔 ≈ 稳定性 S（天）
- 阶段 `phase`（与 py-fsrs 一致）：学习中（学习步骤 1 分钟、10 分钟）→ 复习（按天）→ 选重来进入重新学习（重学步骤 10 分钟）→ 回到复习。困难在第一步取前两步平均；简单直接毕业
- 文档里不要写死天数，间隔都由当前 S 现算。**界面上不显示"多久后再出现"**（用户决定：评分按钮只有文字和快捷键），`srs::previews` 只在单测里用
- 隔天及以上的复习用标准公式（依赖距上次复习的实际天数 `last_review`），同一天内的再次复习用短期公式
- 只有复习阶段选重来才计入 `lapses`；`reps` 是累计复习次数；学习 / 重学中 `interval_days` 为 0
- 前端：评分后如果新的到期时间还在今天（学习 / 重学步骤里），放回本轮队尾
- 保证四个按钮的间隔严格递增（困难 < 良好 < 简单），间隔上限 100 年
- 没做间隔随机抖动（fuzz）：预览和实际调度是分开算的，要做得用确定性的种子
- 调度依赖当前时间（距上次复习多久），所以 `srs::schedule` 要传 `now`
- 队列由前端传入 `until`（本地时间今天结束的时刻），这样今天内到期的词当天都能复习
- 队列顺序：已到期的词按到期时间排在前面，然后是新词（按添加顺序）；"重来"的词放回队尾
- 每日新词上限：前端存在 localStorage `review.newLimit`（默认 20），随 `review_queue` 传入 `newLimit` 和今天开始时刻 `since`；放出的新词数 = 上限 − 今天第一次复习的单词数（`db::new_learned_since`，按 `review_log` 里每个词最早的复习时间算）。没有单独的设置表
- 统计 `db::stats`：前端传本地时区偏移 `utcOffset`（秒），Rust 侧按本地日期分天。单词分 没学过 / 学习中（phase ≠ 2）/ 巩固中 / 已掌握（复习阶段且 `interval_days >= 21`，`MASTERED_DAYS`）；连续天数今天没复习时从昨天往前数

## 待做（大致顺序）

1. 重置某个词的复习进度
2. 反向卡片 / 拼写模式：看中文想英文，或听发音拼写
3. 单词本 / 标签：按词书或来源分组，只复习某一组
4. 深色模式（跟随系统）
5. 复习提醒：有到期单词时弹系统通知，或常驻托盘
6. 间隔随机抖动（fuzz）：避免一次导入的大批单词总在同一天到期；预览和调度分开算，要用确定性的种子
7. 用自己的复习记录优化 FSRS 参数、可调目标保持率
8. 图片（用户暂时不要）

## 常用命令

```powershell
pnpm install            # 安装依赖
python scripts/build_ecdict.py   # 生成离线词库（开发和打包前都需要，只用 Python 标准库）
pnpm tauri dev          # 开发模式运行（改 Rust 会自动重新编译并重启，改前端会热更新）
pnpm tauri build        # 打包 exe 和安装包（输出在 src-tauri/target/release/，安装包在 bundle/）
pnpm build              # 只检查前端能否编译（tsc + vite）
cargo test --manifest-path src-tauri/Cargo.toml   # 运行 Rust 单测
```

## 环境说明

- 开发机为 Windows 11，命令以 PowerShell 为准；Bash 里没有 cargo，需要时用 PowerShell，并先把 `$env:USERPROFILE\.cargo\bin` 加进 PATH
- 已安装位置：Rust 在 `C:\Users\steve\.rustup` 和 `.cargo`；VS C++ Build Tools 在 `C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools`
- 工具只能装在 C 盘默认位置或本项目文件夹内，不要装到其他地方；pnpm 包缓存通过 `pnpm-workspace.yaml` 的 `storeDir` 放在项目内 `.pnpm-store/`
- 用 computer-use 实测开发版窗口时，`request_access` 要传 exe 完整路径 `E:\flashcard\src-tauri\target\debug\flashcard.exe`（开发版不在开始菜单里，按名字找不到）

## 开发约定

- 调度、词典解析、导入导出解析、数据库读写等核心逻辑必须有单元测试
- UI 文案用中文
- 新功能做完后要在开发版窗口里实际点一遍再交付
- 不提交构建产物（`dist/`、`src-tauri/target/`）、本地数据库和 `.pnpm-store/`
- git 提交身份只在本仓库内配置，邮箱用 GitHub noreply 邮箱，不要用个人邮箱
