# CLAUDE.md

本文件为 Claude Code 在本仓库工作时提供指引。功能介绍、使用方法、快捷键见 [README.md](README.md)，这里只记开发相关的约定和实现细节。

## 项目简介

个人随手做的**本地英文单词记忆卡片**桌面软件，开源在 https://github.com/kexuejia911/flashcard 。纯本地，不需要账号。

目标产物是 **Windows 安装包**（Tauri 打出的 NSIS / MSI），装好后点 exe 启动。词库等资源作为单独文件随安装包装到程序目录，不要求塞进一个 exe。

## 用户的产品决定（不要擅自改）

- 添加单词时**只填单词（和可选备注）**；词性、释义（中文和英文）、音标来自离线词库 ECDICT；**词库里没有的词不让加**（提示拼写相近的候选）
- **开源合规优先**：软件和仓库里不带任何有道的内容，不从有道抓释义、例句。**例句只能用户自己写**
- **读音必须有**：真人发音只在某个词**第一次播放时**从有道下载到用户本地并缓存，不预装、不在加词时下载；没有就用系统语音。设置里可以关掉真人发音
- 删单词时，用户写的内容（例句、改过的释义、备注）和复习记录一起删掉，**只保留发音缓存**
- 复习评分按钮**不显示"多久后再出现"**，卡片上也不显示稳定性；文档里不要写死间隔天数
- 启动默认进复习页（的开始页）；复习开始后不能换单词本
- **正式发布前不做任何兼容**：表结构变了就直接改 `db::init_schema` 的建表语句（不写迁移，`SCHEMA_VERSION` 保持 1）；备份格式、CSV 表头、localStorage 键、Tauri 命令名改了也不认旧的。改名就彻底改（界面、标识符、表名、键名一起改）。用户本地的库照旧用一次性脚本转换
- 图片暂时不做

## 工作方式

- 始终用**中文**交流（包括工具调用之间的说明）；代码注释、commit message 也用中文（标识符用英文）
- 优先**简单、能跑**，不要过度设计，不要引入不必要的依赖
- 小步改动，每完成一个可用功能就停下来让用户看
- **只在用户说"提交并推送"时才 commit / push**。commit message 中文，末尾加 `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`
- git 提交身份只在本仓库内配置（`kexuejia911` + GitHub noreply 邮箱），不要用个人邮箱
- 用户能看到的功能有变化时同步更新 README.md；实现细节、约定的变化更新本文件。待做列表里做完的项要删掉
- 新功能做完要在开发版窗口里实际点一遍再交付。测试时加的临时单词（如 practice、orange）用完要删掉
- 改了表结构时，用户本地的库（`%APPDATA%\com.kexuejia.flashcard\flashcard.db`）由我写一次性 Python 脚本转换：先停开发版、先备份，转换后核对单词数 / 复习记录数；备份等用户确认后再删
- "打包试试"只是本地 `pnpm tauri build`，不打 tag、不建 GitHub Release、不运行安装程序往系统里装

## 技术栈

- **框架**：Tauri 2（Rust 后端 + WebView2 前端）
- **前端**：TypeScript + React + Vite，没有 UI 库，样式全在 `src/App.css`
- **存储**：SQLite，Rust 侧 `rusqlite`（bundled）。数据目录 `%APPDATA%\com.kexuejia.flashcard\`：`flashcard.db` + `audio\<发音缓存id>.mp3`
- **离线词库**：ECDICT（MIT），`scripts/build_ecdict.py` 生成 `src-tauri/resources/ecdict.db`（约 60 MB，被 `*.db` 忽略，不进仓库；协议原文 `ECDICT-LICENSE.txt` 进仓库）。通过 `tauri.conf.json` 的 `bundle.resources` 装到程序目录；启动时用 `app.path().resolve("resources/ecdict.db", BaseDirectory::Resource)` 找到，`ATTACH` 成 `ecdict` 库只读用，找不到就启动报错。开发时改了 `ecdict.db`，`pnpm tauri dev` 会自动复制到 `target/debug/resources/`
- **网络**：Rust 侧 `reqwest`，只用于第一次播放时下载发音
- **包管理**：pnpm

## 代码结构

- `src-tauri/src/db.rs`：建表（`init_schema`）、查词库（`dict_entry` / `suggest` / `require_in_dict`）、增删改查、发音缓存、复习队列、统计、导入。函数只依赖 `&Connection`，单测用内存库 + 内存词库（`mem()` 里 `ATTACH ':memory:'` 再用 `ECDICT_SCHEMA` 建表）
- `src-tauri/src/ecdict.rs`：整理词库内容的纯函数 + 单测：`format()` 释义（有词性行时只留词性行、每行最多 4 个义项、`a.`→`adj.`、`ad.`→`adv.`、词性汇总里 vt./vi. 合成 v.）、`format_en()` 英文释义（词性写法统一：`n`/`a`/`s`/`r` 等 → `n.`/`adj.`/`adv.`，同词性合成一行、最多 3 个义项，空白开头的续行接上、`>` 开头的例子丢掉）、`phonetic()` 音标（`'`→`ˈ`）、`edit_distance()`（含相邻对调，给拼错的词找候选）
- `src-tauri/src/srs.rs`：FSRS 调度纯函数 + 单测
- `src-tauri/src/audio.rs`：从有道下载真人发音
- `src-tauri/src/transfer.rs`：导入导出的格式转换（JSON 备份、CSV 读写、GBK 识别），纯函数 + 单测
- `src-tauri/src/lib.rs`：Tauri 命令 `list_words / add_word / update_word / reset_word_content / delete_word / get_audio / review_queue / review_word / undo_review / set_word_flags / set_word_books / list_books / create_book / rename_book / delete_book / add_word_to_book / reset_progress / review_stats / export_words / import_words`，启动时建表、挂载词库
- `scripts/build_ecdict.py`：下载 ECDICT 固定提交的 CSV（缓存在 `.cache/ecdict/`），生成 `ecdict(word, phonetic, translation, rank, definition)` 表。只用 Python 标准库；表结构要和 `db::ECDICT_SCHEMA` 一致
- `src/i18n.ts`：界面语言。文案直接写 `t("中文", "English")`，不建词条表；模块顶层的标签写成函数（`label: () => t(...)`）在渲染时取。切换语言后 App 给 `<main>` 换 `key` 整页重建。Rust 返回的错误是中文，英文界面下用 `trError` 按固定文案 / 前缀翻译（改 Rust 错误文案时要同步）
- `src/MeaningSwitch.tsx`：通用分段按钮 `Segmented`、复习页的释义「中 / EN」快速切换、`useMeaningLang`（复习页、单词页、设置页共用；单词页只跟着设置显示，没有切换按钮）
- `src/api.ts`：前端调用封装、播放逻辑（`get_audio` 取回 mp3 字节转成 Blob 播放，失败用系统语音）、本地设置（localStorage）、状态判断、时间格式化、搜索匹配
- `src/App.tsx`：顶栏和「复习 / 单词 / 单词本 / 统计 / 设置」标签切换，界面语言状态也在这里；`useAutoZoom` 在窗口大于 1100×820 时用 webview `setZoom` 整体放大（最多 1.6 倍，需要 `core:webview:allow-set-webview-zoom` 权限）。宽窗口下单词列表、统计页用两列
- `src/WordList.tsx`：单词列表、添加删除、行内编辑（`EditRow`，含「恢复词库释义」「重置进度」（点两次确认）；词性用 `PosPicker` 点选，存的还是空格分隔的字符串，新选的接在后面；单词本用 `BookPicker`：已选的显示成带 × 的小块，输入框搜索已有的单词本（下拉最多 8 个，↑↓ 选、回车加入，回车不会提交编辑框、Ctrl+回车照常保存；新建只在单词本页），保存时有变化才另调 `set_word_books`）、搜索、星标 / 暂停、按状态和单词本筛选、排序
- `src/Review.tsx`：复习界面。没开始时是开始页（选复习范围、今天要复习几张、「开始 / 继续复习」，今天有复习记录就叫继续）；开始后不显示范围下拉框（只显示在复习哪个单词本），右上角「结束」回到开始页，做完了显示「返回」。开没开始由 App 的 `reviewing` 记着（只在内存里），切页再回来还在复习中；单词本页点「复习」直接开始。其余：快捷键（开始页上空格 / 回车开始）、快捷键、例句高亮、星标（M）/ 暂停（S）、撤销（Ctrl+Z）。队列项是 `{ word, card }`，按卡片类型渲染四种正面；拼写卡比对时忽略大小写、首尾空格，弯引号当直引号，拼错只能选重来、拼对不能选重来；在输入框里打字时不触发快捷键。看中文的两种翻面前不自动发音、R 不响（会泄露答案）。撤销靠前端在本次复习里记下每次评分或暂停前的队列项（不跨会话）：评分用 `db::undo_review` 恢复那张卡的状态并删掉那张卡最后一条日志，暂停就是取消暂停
- `src/Settings.tsx`：设置页（界面语言、释义语言、复习方式（至少一种）、打乱顺序、每日新卡上限、自动发音、真人发音开关），下面嵌着导入导出面板
- `src/Transfer.tsx`：导入导出面板（用 `@tauri-apps/plugin-dialog` 选文件，读写文件在 Rust 侧；导入时可以填一个单词本，整批加进去）
- `src/Books.tsx`：单词本页（新建、改名、删除（点两次确认）、往单词本里加词、点「复习」把复习范围设成这个单词本、直接开始复习、点单词本名用 `WordList` 导出的 `showBookInWordList` 设好筛选再跳到单词页）。`list_books` 顺带返回每个单词本今天的复习卡数（按 `review_queue` 同样的参数算）。删掉的正好是复习范围时把范围退回全部
- `src/Stats.tsx`：统计页（数字卡片、进度条、CSS 柱状图，没用图表库）

前端 localStorage 键：`review.newLimit`（每日新卡上限，默认 20）、`review.cards`（选了的卡片类型，逗号分隔，默认 `0`）、`review.shuffle`（打乱顺序，默认开）、`review.autoPlay`、`audio.online`（真人发音开关）、`words.filter`、`words.sort`、`review.scope`（复习范围，JSON：null 全部 / 0 不在任何单词本里的 / 单词本 id；单词本删了就退回全部，`validScope`）、`words.book`（单词页按单词本筛选，格式同上）、`ui.lang`（界面语言 zh / en，默认 zh）、`meaning.lang`（释义显示 zh / en，默认 zh）。没有单独的设置表。

## 数据模型

- `ecdict.ecdict(word PK NOCASE, phonetic, translation, rank, definition)`：挂载的只读词库。`definition` 是英文释义（主要来自 WordNet，约 16 万词条有），显示前用 `ecdict::format_en` 整理成 `Word.meaningEn`（用户可以改，见 `words.meaning_en`）；选了英文但没有英文释义时前端退回中文。显示英文释义时前端不显示例句翻译 `exampleZh`。`translation` 是原始释义（换行已转成真换行），显示前用 `ecdict::format` 整理；`rank` 是词频排名（COCA，没有就用 BNC，0 表示不知道），只用来给候选词排序
- `books(id, name UNIQUE NOCASE, created_at)`：单词本，可以是空的。名字由 `db::normalize_book` 整理（去首尾空格、合并空格、去掉 `,;，；、` 分隔符、最多 20 字），重名（忽略大小写）报错。界面叫「单词本」，不叫标签 / 词库（词库指 ECDICT）
- `word_books(word_id, book_id)`，主键 `(word_id, book_id)`：单词在哪些单词本里，一个词可以在几个单词本里。`Word.books` 是 `{ id, name }`。单词本都按新建顺序（`id`）排，不按名字（按名字排「第一课 第三课 第二课」会乱）。删单词本（`db::delete_book`）只删 `books` 那行和它的 `word_books`，单词留着；`set_books` 只认已有的单词本 id
- `words(id, word UNIQUE NOCASE, note, pos, meaning, meaning_en, example, example_zh, created_at, suspended, flagged)`
  - `pos` / `meaning` / `meaning_en` 是**用户改过的内容**，NULL 表示用词库的（`row_to_word` 里补上，`Word.customized` 表示有没有改过）。保存编辑时和编辑前词库内容一样的存 NULL（`db::save_fields`），所以没动过的字段始终跟着词库；改拼写后自动换成新词的
  - `example` / `example_zh` / `note` 是用户自己写的
  - `suspended` 暂停：不进复习队列、不算进统计的四类和到期预测（统计里单独计数），进度保留；`flagged` 星标，只用于筛选
  - 顽固词不存库，前端按各张卡里最大的 `lapses >= 4`（`LEECH_LAPSES`）现算
- `audio_cache(id, word UNIQUE NOCASE, audio_file, updated_at)`：**只缓存发音**，按单词一条，删单词时不删。没有行 = 还没下载过；`audio_file` 为 NULL = 查过、有道没有这个词（不再请求）；网络错误不记（下次再试）。mp3 按 `id` 命名
- `review_state(word_id, card, due_at, phase, step, reps, lapses, stability, difficulty, interval_days, last_review)`，主键 `(word_id, card)`：每个词每种卡片类型一行，没有行就是这种卡还是新卡。`card` 0 看英文想中文 / 1 看中文想英文 / 2 看中文拼写 / 3 听发音拼写（`db::CARD_KINDS`）；`phase` 1 学习中 / 2 复习 / 3 重新学习。`Word.cards` 是已经开始学的卡
- `review_log(id, word_id, card, rating 1-4, reviewed_at)`
- 删除单词时，同一个事务里一并删除 `review_state`、`review_log` 和 `word_books`（单词本留着）
- 重置复习进度（`db::reset_progress`）删这个词所有的 `review_state`，全部变回新卡；`review_log` 保留，所以统计的历史次数不变。今天复习过又重置的卡，今天再学不占新卡名额（`new_learned_since` 按最早一次复习算）
- 加词、改拼写、导入都要求词在词库里（`db::require_in_dict`，忽略大小写）；没有就报 `WordError::NotInDict`，带上 `db::suggest` 的候选（同首字母、长度差 ≤ 2、编辑距离 ≤ 2，按距离再按词频排，最多 5 个）

## 外部接口

- **只用一个**：有道网页版的发音接口（非官方）`https://dict.youdao.com/dictvoice?type=2&audio=<词>`（type=2 是美音）。返回 `audio/mpeg` 就是成功；返回 JSON 表示没有这个词
- 有道的释义 / 例句接口（`jsonapi_s`）**不再使用**（合规）；dictionaryapi.dev 的音频链接已失效，也不要用
- 联网失败只影响真人发音，退回系统语音

## 导入导出要点

- 文件路径由前端的系统对话框拿到，传给 Rust 命令；格式按扩展名判断（`.json` 备份，其余按表格）
- JSON 备份格式：`{ app: "flashcard", version: 1, exportedAt, words: [{ word, pos, meaning, meaningEn, example, exampleZh, note, createdAt, cards: [{ card, dueAt, reps, lapses, intervalDays, stability, difficulty, lastReview, phase, step }], suspended, flagged, books: [string] }] }`；也接受直接是单词数组。字段都有默认值。不含 `review_log` 和 mp3
- CSV 导出：UTF-8 带 BOM、CRLF、中文表头。导入：有能认出"单词"列的表头就按表头认列，否则第 1 列单词、第 2 列中文释义（表头 definition / 英文释义 认作英文释义）；Tab 分隔自动识别；不是 UTF-8 就按 GBK 解
- CSV 有「单词本」列（导出时几个单词本用 `; ` 连起来，导入时按 `,;，；、` 拆开，`transfer::split_books`）
- `db::import_entries` 整批一个事务，可以传一个单词本名把整批加进去（文件里和传的单词本没有的就新建，`book_by_name_or_create`）：已有单词跳过（不覆盖内容和进度，只加到文件里写的和这个单词本），文件内重复只保留第一个，词库里没有的词跳过（`ImportResult.notFound`）；文件里词性 / 中英文释义空着的用词库的，和词库不一样的才存成用户修改

## 复习调度要点

- 自己实现的 FSRS-5（没用 crate），默认 19 个参数，目标保持率 90%，所以间隔 ≈ 稳定性 S（天）
- 阶段 `phase`（与 py-fsrs 一致）：学习中（学习步骤 1 分钟、10 分钟）→ 复习（按天）→ 选重来进入重新学习（重学步骤 10 分钟）→ 回到复习。困难在第一步取前两步平均；简单直接毕业
- 隔天及以上的复习用标准公式（依赖距上次复习的实际天数 `last_review`），同一天内的再次复习用短期公式；所以 `srs::schedule` 要传 `now`
- 只有复习阶段选重来才计入 `lapses`；`reps` 是累计复习次数；学习 / 重学中 `interval_days` 为 0
- 保证四个按钮的间隔严格递增（困难 < 良好 < 简单），间隔上限 100 年。`srs::previews` 只在单测里用
- 没做间隔随机抖动（fuzz）
- 每种卡片类型单独一份进度（`srs::schedule` 传的是那张卡的状态）。前端传 `cards`（设置里选的类型），队列、统计、单词页状态都只看选了的类型
- 复习范围：`review_queue` 的 `scope`（None 全部 / 0（`SCOPE_NO_BOOK`）不在任何单词本里的 / 单词本 id，`db::in_scope`）只筛队列；每日新卡上限是所有范围共用的，统计也不分范围
- 队列由前端传入 `until`（本地时间今天结束的时刻），今天内到期的卡当天都能复习。同一个词一天只出一张卡（类似 Anki 的兄弟卡）：学习 / 重学中的卡总是出；复习阶段的卡只出到期最早的一张，且这个词今天没复习过任何一张卡；新卡只给今天没复习过、也没有卡在队列里的词，取选了的类型里编号最小的还没学的一种。顺序：已到期的按到期时间在前，然后是新卡（按单词添加顺序）；前端开了打乱顺序就洗牌
- 前端：评分后如果这张卡新的到期时间还在今天（学习 / 重学步骤里），放回本轮队尾。学习 / 重学阶段的卡没到 `dueAt` 不出（`isReady`；新卡和复习阶段的卡今天随时可出），当前卡选定后记在 `curKey`，别的卡中途到时间也不换；都没到时间就显示等待页（每秒走表，到点自动出卡，「不等了」取到期最早的一张）。撤销时直接选中撤回来的卡
- 每日新卡上限随 `review_queue` 传入 `newLimit` 和今天开始时刻 `since`；放出的新卡数 = 上限 − 今天第一次复习的卡数（`db::new_learned_since`，按 `review_log` 里每个 (词, 卡) 最早的复习时间算）
- 统计 `db::stats`：前端传本地时区偏移 `utcOffset`（秒），Rust 侧按本地日期分天。单词状态（`db::word_status`，前端 `wordStatus` 同样规则）只看选了的类型：都没学过 → 没学过；有卡不在复习阶段 → 学习中；每种都学过且 `interval_days >= 21`（`MASTERED_DAYS`）→ 已掌握；其余 → 巩固中。到期预测按卡数。连续天数今天没复习时从昨天往前数

## 待做（大致顺序）

1. 深色模式（跟随系统）
2. 复习提醒：有到期单词时弹系统通知，或常驻托盘
3. 间隔随机抖动（fuzz）：避免一次导入的大批单词总在同一天到期；预览和调度分开算，要用确定性的种子
4. 用自己的复习记录优化 FSRS 参数、可调目标保持率
5. 预装词书（优先级低，用户觉得用的人不多）：用 ECDICT 的考试标签（中考 / 高考 / 四六级 / 考研 / 托福 / 雅思 / GRE）一键批量加词，需要在生成脚本里保留 `tag` 列
6. 图片（用户暂时不要）

## 常用命令

```powershell
pnpm install                     # 安装依赖
python scripts/build_ecdict.py   # 生成离线词库（第一次开发、打包前都需要；词库版本变了时重跑）
pnpm tauri dev                   # 开发模式运行（改 Rust 会自动重新编译并重启，改前端会热更新）
pnpm tauri build                 # 打包（exe 在 src-tauri/target/release/，安装包在 bundle/nsis 和 bundle/msi）
pnpm build                       # 只检查前端能否编译（tsc + vite）
cargo test --manifest-path src-tauri/Cargo.toml   # 运行 Rust 单测
```

## 环境说明

- 开发机为 Windows 11，命令以 PowerShell 为准；Bash 里没有 cargo，需要时用 PowerShell，并先把 `$env:USERPROFILE\.cargo\bin` 加进 PATH；改完 Rust 先 `cargo fmt` 再测
- Bash 里也没有 `gh`，查 GitHub 用 `curl https://api.github.com/...`
- 已安装位置：Rust 在 `C:\Users\steve\.rustup` 和 `.cargo`；VS C++ Build Tools 在 `C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools`；Python 3.13；7-Zip 在 `C:\Program Files\7-Zip\7z.exe`（可以用来查看安装包内容）
- 工具只能装在 C 盘默认位置或本项目文件夹内，不要装到其他地方；pnpm 包缓存通过 `pnpm-workspace.yaml` 的 `storeDir` 放在项目内 `.pnpm-store/`
- 在 Bash 里跑 Python 读写中文时用 `python -I`，并在脚本里 `sys.stdout.reconfigure(encoding="utf-8")`（控制台默认 GBK）；`-I` 会忽略 `PYTHONIOENCODING`
- 用 computer-use 实测窗口时，`request_access` 要传 exe 完整路径：开发版 `E:\flashcard\src-tauri\target\debug\flashcard.exe`，打包版 `E:\flashcard\src-tauri\target\release\flashcard.exe`（不在开始菜单里，按名字找不到）
- 窗口默认 960×760、在屏幕中间；单词页的删除按钮点两次才删（第一次变成「确认删除」）

## 开发约定

- 调度、词库整理、导入导出解析、数据库读写等核心逻辑必须有单元测试
- UI 文案用中文
- 不提交构建产物（`dist/`、`src-tauri/target/`）、`ecdict.db`、本地数据库、`.cache/` 和 `.pnpm-store/`
