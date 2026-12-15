# CLAUDE.md

本文件为 Claude Code 在本仓库工作时提供指引。功能和用法见 [README.md](README.md)，这里只记开发约定和实现细节。

## 项目简介

个人做的**本地英文单词记忆卡片**桌面软件，开源在 https://github.com/kexuejia911/flashcard ，纯本地、不要账号。产物是 Tauri 打出的 **Windows 安装包**（NSIS / MSI），词库等资源作为单独文件装到程序目录。

## 用户的产品决定（不要擅自改）

- 加词**只填单词（和可选备注）**；音标、词性、中英文释义来自离线词库 ECDICT；**词库里没有的词不让加**（提示拼写相近的候选）
- **开源合规优先**：软件和仓库里不带任何有道的内容，不从有道抓释义、例句。**例句只能用户自己写**
- **读音必须有**：真人发音只在某个词**第一次播放时**从有道下载并缓存，不预装、不在加词时下载；没有就用系统语音；设置里可以关掉
- 删单词时，用户写的内容和复习记录一起删，**只保留发音缓存**
- 评分按钮**不显示"多久后再出现"**，卡片上不显示稳定性；文档里不写死间隔天数
- 启动进复习页的开始页；复习开始后不能换单词本
- **正式发布前不做任何兼容**：表结构变了直接改 `db::init_schema`（不写迁移，`SCHEMA_VERSION` 保持 1）；备份格式、CSV 表头、localStorage 键、Tauri 命令名改了也不认旧的。改名就彻底改（界面、标识符、表名、键名一起）。用户本地的库用一次性脚本转换
- 图片暂时不做

## 工作方式

- 始终用**中文**交流；代码注释、commit message 也用中文（标识符英文）
- 优先**简单、能跑**，不过度设计，不加不必要的依赖；小步改动，做完一个可用功能就停下来让用户看
- **只在用户说"提交并推送"时才 commit / push**。commit message 末尾加 `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`。git 身份只在本仓库配置（`kexuejia911` + GitHub noreply 邮箱）
- 用户看得到的变化更新 README；实现细节、约定更新本文件；待做里做完的删掉
- 新功能要在开发版窗口里实际点一遍再交付。测试前用 SQLite backup 给本地库拍快照（`flashcard.db.before-test`），测完关窗口、删 `-wal`/`-shm` 后恢复，临时数据就不会留下
- 改表结构时，用户本地的库（`%APPDATA%\com.kexuejia.flashcard\flashcard.db`）用一次性 Python 脚本转换：先停开发版、先备份，转换后核对单词数 / 复习记录数；备份等用户确认后再删
- "打包试试"只是本地 `pnpm tauri build`，不打 tag、不建 Release、不运行安装程序

## 技术栈

- Tauri 2（Rust + WebView2）；前端 TypeScript + React + Vite，没有 UI 库，样式全在 `src/App.css`（颜色都用 `:root` 里的 CSS 变量，深色模式在 `@media (prefers-color-scheme: dark)` 里改变量，跟随系统；新加颜色也要用变量）；pnpm
- 视觉母题是索引卡（白卡纸、红色标题线 `--rule-red`、蓝色横线 `--rule-blue`、圆珠笔蓝 `--accent`、荧光笔 `--highlight`、蓝黑墨水色文字）。图标用 `lucide-react`（ISC），英文（单词、例句、显示英文时的释义 `.en`）用 `--font-en`，设置里选 Literata（`@fontsource-variable/literata`，默认，`main.tsx` 只引入正体 opsz 轴的 css）或 Andika（`@fontsource/andika`，只有 400 / 700，SIL 给初学读写的人设计的）：都是 OFL，`main.tsx` 启动时 `applyEnFont()` 把选择挂到 `<html data-en-font>`，CSS 用 `:root[data-en-font="andika"]` 换变量。大数字（牌堆、倒计时、统计）固定用 Literata（`--font-display`），不跟设置走。**英文不用斜体**（用户反馈斜体不适合学英文的人：斜体的 a e f k v w z 和课本印刷体不一样），也不用 Segoe UI 显示英文正文（I 和 l 几乎一样），音标用 Segoe UI（`--font-ipa`：Literata、fontsource 的 Charis SIL 都缺 ˈ θ ː ε 等音标字符，ECDICT 的音标里还有西里尔字母 ә є）
- 按颜色区分的东西用一个 CSS 变量传颜色、样式里 `color-mix` 出深浅：评分按钮 `--c`（`--rate-*`，平时是淡色块，悬停变实心）、单词本 `--book`（`bookColor(id)` 按 id 轮流用 `--book-1..6`）。单词状态 `--st-new / learning / young / mastered` 是一个色相由浅到深的色阶（统计页进度条、图例、单词页状态点共用），浅色和深色各自用 dataviz 的校验脚本验过，改了要重验
- 程序图标的源文件是 `src-tauri/icons/icon.svg`（和 `Art.tsx` 的 `Logo` 同一个图形），改了运行 `pnpm tauri icon src-tauri/icons/icon.svg` 重新生成，生成的 `android/`、`ios/`、`64x64.png` 删掉不要
- SQLite（`rusqlite` bundled）。数据目录 `%APPDATA%\com.kexuejia.flashcard\`：`flashcard.db` + `audio\<发音缓存id>.mp3`
- 离线词库 ECDICT（MIT）：`scripts/build_ecdict.py` 生成 `src-tauri/resources/ecdict.db`（约 60 MB，不进仓库；`ECDICT-LICENSE.txt` 进仓库），`bundle.resources` 装到程序目录，启动时 `resolve("resources/ecdict.db", BaseDirectory::Resource)` 找到后 `ATTACH` 成只读的 `ecdict` 库，找不到就报错。`pnpm tauri dev` 会自动复制到 `target/debug/resources/`。词库里另有 `preset_word(preset, word)` 表给预设单词本用：ECDICT 的考试标签（zk gk cet4 cet6 ky ielts toefl gre）加上 `scripts/presets/<预设名>.txt` 的词表（`uscis.txt`：USCIS 入籍考试阅读 + 书写词汇，来源和整理规则写在文件头；词库里没有的词生成时报出来、不加）。启动时查不到这张表就报「词库是旧版本」
- 网络：Rust 侧 `reqwest`，只用于下载发音
- 插件：dialog、opener、notification（通知）、autostart（开机自启动，写注册表 `HKCU\...\Run`，带参数 `--autostart`）、single-instance（再次打开时叫出已有窗口）；托盘用 tauri 的 `tray-icon` 功能，在前端用 JS API 建

## 代码结构

- `src-tauri/src/db.rs`：建表、查词库（`dict_entry` / `suggest` / `require_in_dict`）、单词和单词本的增删改查、发音缓存、复习队列、统计、导入。函数只依赖 `&Connection`；单测用内存库 + 内存词库（`mem()` 里 `ATTACH ':memory:'` 再用 `ECDICT_SCHEMA` 建表）
- `src-tauri/src/ecdict.rs`：整理词库内容的纯函数：`format()` 中文释义（只留词性行、每行最多 4 个义项、`a.`→`adj.`、`ad.`→`adv.`、vt./vi. 合成 v.）、`format_en()` 英文释义（词性写法统一、同词性合一行、最多 3 个义项、续行接上、`>` 开头的例子丢掉）、`phonetic()`（`'`→`ˈ`）、`edit_distance()`（含相邻对调）
- `src-tauri/src/srs.rs`：FSRS 调度纯函数（参数由调用方用 `Params` 传入）；`optimize.rs`：用复习记录优化 FSRS 参数的纯函数；`audio.rs`：下载有道发音；`transfer.rs`：JSON 备份、CSV 读写、GBK 识别的纯函数
- `src-tauri/src/lib.rs`：Tauri 命令（`list_words / add_word / update_word / reset_word_content / delete_word / get_audio / review_queue / review_word / undo_review / set_word_flags / set_word_books / list_books / create_book / rename_book / delete_book / add_word_to_book / reset_progress / review_stats / export_words / import_words / launched_at_login / fsrs_review_count / auto_optimize / list_presets / import_preset`），启动时建表、挂载词库。窗口配置是 `visible: false`，普通启动由 Rust 在 setup 里显示，开机自启动（带 `--autostart`）时交给前端：开了托盘就不显示，没开就最小化
- `scripts/build_ecdict.py`：下载 ECDICT 固定提交的 CSV（缓存在 `.cache/ecdict/`），生成 `ecdict` 表，只用标准库；表结构和 `db::ECDICT_SCHEMA` 一致
- `src/api.ts`：前端调用封装、播放（`get_audio` 拿 mp3 字节转 Blob，失败用系统语音）、localStorage 设置、状态判断、时间格式化、搜索
- `src/tray.ts`：托盘（菜单「打开 / 退出」，退出用 `destroy()` 绕过关窗口拦截；页面刷新后菜单回调失效，所以每次都删了重建，排队做）、关窗口时缩到托盘（`onCloseRequested`）、开机自启动、复习提醒 `onDueCount`。App 每分钟和每次换页重算今天要复习的卡数，交给 `onDueCount`：更新托盘提示；窗口在前台（可见、没最小化、有焦点）记为今天已看到；否则开了提醒、今天还没提醒过（或者卡数从 0 变成大于 0）就发通知
- `src/i18n.ts`：文案直接写 `t("中文", "English")`；模块顶层的标签写成函数在渲染时取；换语言时 App 给 `<main>` 换 `key` 整页重建。Rust 错误是中文，英文界面用 `trError` 按固定文案 / 前缀翻译（改 Rust 错误文案要同步）
- `src/MeaningSwitch.tsx`：分段按钮 `Segmented`、复习页的「中 / EN」切换、`useMeaningLang`
- `src/Art.tsx`：标志 `Logo`、插画 `DoneArt`（复习完）/ `EmptyArt`（空状态）都是内联 SVG（颜色用 `.art-*` 类跟着变量走）；`bookColor`；`KIND_ICONS` 四种卡片类型的图标
- `src/App.tsx`：左侧导航栏（`NAV` + 最下面的设置；「复习」上的徽标是今天要复习的卡数，>99 显示 99+；导航按钮 `onMouseDown` 阻止抢焦点，免得复习页快捷键失灵）和五个标签页；`reviewing`（复习开没开始，只在内存）；`useAutoZoom` 窗口大于 1100×820 时用 `setZoom` 放大（最多 1.6 倍，需要 `core:webview:allow-set-webview-zoom` 权限）
- `src/Review.tsx`：复习页，见下面「复习页」；`onGoWords` 给没有单词时的「去添加单词」用
- `src/WordList.tsx`：单词列表（宽窗口两栏，单数个时 `.odd` 补一个空格子；操作按钮悬停才显示）、增删（词库没有时 `parseSuggest` 从错误文案里拆出候选词做成按钮，改 Rust 那句错误文案要同步）、行内编辑 `EditRow`（恢复词库释义、重置进度；词性 `PosPicker` 点选，存空格分隔的字符串；单词本 `BookPicker` 搜索已有的加入，下拉最多 8 个，回车只选单词本不提交、Ctrl+回车保存；有变化才另调 `set_word_books`）、搜索、筛选、排序。导出 `showBookInWordList` 给单词本页跳过来用
- `src/Books.tsx`：单词本页（新建、改名、删除、加词、点名字跳单词页、点「复习」设好范围直接开始），下面是预设单词本（`presetInfo` 定顺序、名字、说明；导入点两次）。删掉的正好是复习范围时退回全部
- `src/Settings.tsx`（设置页，每组是一个 `Panel`，英文字体选项下面一行用当前字体预览，开关是 `input.switch` 放在整行的 `label.row` 里，复习方式是 `.kind-tile` 卡片，目标记住率是滑块；下面嵌 `Transfer.tsx` 导入导出面板，用 `@tauri-apps/plugin-dialog` 选文件）、`src/Stats.tsx`（统计页，CSS 柱状图，没用图表库）

localStorage 键（没有设置表）：`review.newLimit`（默认 20）、`review.cards`（选的卡片类型，逗号分隔，默认 `0`）、`review.shuffle`（默认开）、`review.autoPlay`、`audio.online`、`review.scope` / `words.book`（JSON：null 全部 / 0 不在任何单词本里 / 单词本 id；单词本删了退回全部，`validScope`）、`words.filter`、`words.sort`、`ui.lang`、`meaning.lang`（都是 zh / en，默认 zh）、`ui.enFont`（英文字体 literata / andika，默认 literata）、`remind.enabled`（默认开）、`tray.enabled`（默认关）、`review.retention`（目标记住率 0.7–0.97，默认 0.9）、`fsrs.params`（自动优化的结果 JSON：`{ weights, reviews, lossBefore, lossAfter, improved, at }`，没有就用默认参数）。开机自启动不存 localStorage，以系统里的为准（`isEnabled()`）。

## 数据模型

- `ecdict.ecdict(word PK NOCASE, phonetic, translation, rank, definition)`：只读词库。`translation` 用 `ecdict::format` 整理成中文释义；`definition` 是英文释义（约 16 万词条有），用 `format_en` 整理，没有时前端退回中文；显示英文时不显示 `exampleZh`。`rank` 是词频（COCA，没有用 BNC，0 是不知道），只给候选词排序
- `words(id, word UNIQUE NOCASE, note, pos, meaning, meaning_en, example, example_zh, created_at, suspended, flagged)`
  - `pos` / `meaning` / `meaning_en` 存**用户改过的**，NULL 表示用词库的（`row_to_word` 补上，`Word.customized`）。保存时和词库一样的存 NULL（`db::save_fields`），所以没改过的始终跟着词库，改拼写后自动换成新词的
  - `suspended` 暂停：不进队列、不算进统计四类和到期预测（单独计数）；`flagged` 星标只用于筛选；顽固词不存库，前端按最大 `lapses >= 4`（`LEECH_LAPSES`）现算
- `books(id, name UNIQUE NOCASE, created_at)` + `word_books(word_id, book_id)`：单词本可以是空的。名字由 `db::normalize_book` 整理（去首尾空格、合并空格、去掉 `,;，；、`、最多 20 字），重名报错。都按 `id`（新建顺序）排，不按名字。删单词本只删单词本和归属；`set_books` 只认已有的 id。界面叫「单词本」，不叫标签 / 词库（词库指 ECDICT）
- `review_state(word_id, card, due_at, phase, step, reps, lapses, stability, difficulty, interval_days, last_review)`，主键 `(word_id, card)`：没有行就是新卡。`card` 0 看英文想中文 / 1 看中文想英文 / 2 看中文拼写 / 3 听发音拼写（`db::CARD_KINDS`）；`phase` 1 学习中 / 2 复习 / 3 重新学习
- `review_log(id, word_id, card, rating 1-4, reviewed_at)`
- `audio_cache(id, word UNIQUE NOCASE, audio_file, updated_at)`：只缓存发音，删单词时不删。没行 = 没下载过；`audio_file` NULL = 有道没有这个词（不再请求）；网络错误不记
- 删单词时一个事务里删 `review_state`、`review_log`、`word_books`。重置进度（`db::reset_progress`）只删 `review_state`，`review_log` 留着，今天复习过又重置的卡今天再学不占新卡名额
- 加词、改拼写、导入都要求词在词库里（`require_in_dict`，忽略大小写），否则 `WordError::NotInDict` 带 `suggest` 的候选（同首字母、长度差 ≤ 2、编辑距离 ≤ 2，按距离再按词频，最多 5 个）

## 外部接口

只用有道网页版发音接口（非官方）`https://dict.youdao.com/dictvoice?type=2&audio=<词>`（美音）：返回 `audio/mpeg` 是成功，返回 JSON 是没有这个词。有道的释义 / 例句接口（`jsonapi_s`）**不用**（合规）；dictionaryapi.dev 的音频已失效，不用。

## 导入导出

- 前端对话框拿路径传给 Rust；`.json` 按备份，其余按表格
- JSON：`{ app: "flashcard", version: 1, exportedAt, words: [{ word, pos, meaning, meaningEn, example, exampleZh, note, createdAt, cards: [{ card, dueAt, reps, lapses, intervalDays, stability, difficulty, lastReview, phase, step }], suspended, flagged, books: [string] }] }`，也接受直接是单词数组，字段都有默认值；不含 `review_log` 和 mp3
- CSV 导出 UTF-8 带 BOM、CRLF、中文表头，「单词本」列用 `; ` 连。导入：认得出"单词"列就按表头认列，否则第 1 列单词、第 2 列中文释义；Tab 自动识别；不是 UTF-8 按 GBK；单词本按 `,;，；、` 拆（`transfer::split_books`）
- 预设单词本：`db::list_presets`（每个预设的词数和已有几个）、`db::import_preset`（按词库词频 `rank` 从常用到少见排，0 放最后，交给 `import_entries`，单词本名由前端按界面语言给）
- `db::import_entries` 一个事务（新插入的单词 id 要在新建单词本之前取，否则 `last_insert_rowid` 会变成单词本的 id）：可传一个单词本名整批加入，没有的单词本新建（`book_by_name_or_create`）；已有单词跳过（只加单词本），文件内重复留第一个，词库没有的跳过（`ImportResult.notFound`）；释义空着用词库的，和词库不同才存成用户修改

## 复习调度

- 自己实现的 FSRS-5（没用 crate），默认 19 个参数，默认目标保持率 90%（这时间隔 ≈ 稳定性 S 天）。评分时前端把 `fsrs.params` 的权重和 `review.retention` 传给 `review_word`，Rust 用 `srs::Params::new` 夹到 `W_BOUNDS`（和 fsrs-rs 对 FSRS-5 的限制一致）和 `RETENTION_RANGE` 里；改目标记住率只影响之后的安排
- 自动优化参数（用户决定不要按钮）：`optimize::should_optimize`——隔天以上的复习（`eligible_reviews`，相邻两次相隔 ≥ 1 天的次数）满 `MIN_REVIEWS`（400）次且从没优化过，或比上次优化时多 20%（至少 100 次）。前端启动时和每 6 小时调一次 `auto_optimize(lastReviews)`，Rust 判断条件、在 `spawn_blocking` 里算，结果前端存 `fsrs.params`（没比默认好就存默认参数和次数，免得每次重算）。数据来自 `db::review_histories`：按 (词, 卡) 分组按时间排，进度里 `reps` 比记录多的卡（导入的）跳过；所有卡片类型一起用
- 优化算法 `optimize::optimize`：按时间重放每张卡（`srs::next_memory`，和调度用的同一套公式），隔天以上的复习算预测 R 和实际（重来 = 忘了）的对数损失；目标 = 平均损失 + 往默认参数拉的惩罚（`PRIOR_STRENGTH`，记录越多越轻）。Adam 300 步，在「参数 / 尺度」上做，梯度用中心差分，每步 `clip_weights`（还保证四个初始稳定性递增），取目标最小的；单测用按已知参数模拟的复习记录检查能学回来。开发版（debug）1000 次左右的复习几秒算完
- `phase` 与 py-fsrs 一致：学习中（步骤 1 分钟、10 分钟）→ 复习（按天）→ 选重来进重新学习（10 分钟）→ 回到复习。困难在第一步取前两步平均；简单直接毕业
- 隔天以上用标准公式（依赖 `last_review` 实际天数），同一天再复习用短期公式，所以调度要传 `now`。只有复习阶段选重来才计 `lapses`；四个按钮间隔严格递增，上限 100 年
- 抖动（fuzz）：`lib.rs` 用 `srs::schedule_fuzzed`，按天的间隔照 py-fsrs 的幅度抖（`fuzz_days`：不到 2.5 天不抖，幅度 1 天 + 2.5–7 天那段 15% + 7–20 天那段 10% + 20 天以上 5%，至少 2 天）。随机数由种子 `(单词 id, 卡片类型, 评分前 reps)` 经 splitmix64 得到，确定性，撤销后重评结果一样；三档答对用同一个随机数，抖完再保证递增。不抖的 `srs::schedule` 和 `srs::previews` 只在单测里用
- 每种卡片类型一份进度。前端传 `cards`（选了的类型），队列、统计、单词状态都只看选了的
- `review_queue(since, until, newLimit, cards, scope)`：`until` 是本地今天结束时刻，今天到期的都进队列。`scope` None 全部 / 0（`SCOPE_NO_BOOK`）不在单词本里 / 单词本 id（`db::in_scope`），只筛队列，新卡上限和统计不分范围
- 一个词一天只出一张卡（兄弟卡）：学习 / 重学中的卡总是出；复习阶段的只出到期最早的一张，且这个词今天没复习过；新卡只给今天没复习过、也没卡在队列里的词，取选了的类型里编号最小的没学的。顺序：到期的按时间，然后新卡按添加顺序；前端开了打乱就洗牌
- 新卡上限：放出的新卡数 = 上限 − 今天第一次复习的卡数（`db::new_learned_since`，按每个 (词, 卡) 最早的复习时间算）
- 统计 `db::stats`：前端传时区偏移 `utcOffset`（秒），按本地日期分天。单词状态（`db::word_status`，前端 `wordStatus` 同规则）：都没学过 → 没学过；有卡不在复习阶段 → 学习中；每种都学过且 `interval_days >= 21`（`MASTERED_DAYS`）→ 已掌握；其余 → 巩固中。到期预测按卡数。连续天数今天没复习时从昨天数起

## 复习页（`src/Review.tsx`）

- 没开始时是开始页：选范围（下拉框里带每个单词本今天的卡数，来自 `list_books`）、今天要复习几张（画成一摞卡 `.deck`，最多叠三张；下面新卡 / 复习各几张）、「开始 / 继续复习」（今天有复习记录叫继续），空格 / 回车开始。开始后不显示下拉框，右上角「结束」回开始页，做完了显示「返回」
- 队列项 `{ word, card }`，四种正面。拼写卡比对忽略大小写、首尾空格，弯引号当直引号；拼错只能选重来，拼对不能选重来。看中文的两种翻面前不自动发音、R 不响。在输入框里打字不触发快捷键
- 评分后新到期时间还在今天的卡放回队尾。学习 / 重学阶段没到 `dueAt` 的不出（`isReady`，新卡和复习阶段今天随时可出）；当前卡记在 `curKey`，别的卡中途到时间也不换；都没到时间显示等待页（每秒走表，到点自动出，「不等了」取最早的一张）
- 卡片顶部位置固定（不上下居中），翻面时答案在下面展开（`reveal` 动画），题目不跳；换卡用 `key={turn}` 重新挂载播 `deal` 动画；`prefers-reduced-motion` 时不播。例句里的词用 `<mark>` 荧光笔标出
- 撤销记在前端（不跨会话）：评分用 `db::undo_review` 恢复那张卡并删它最后一条日志，暂停就取消暂停；撤回来的卡直接选中

## 待做（大致顺序）

1. 图片（用户暂时不要）

## 常用命令

```powershell
pnpm install                     # 安装依赖
python scripts/build_ecdict.py   # 生成离线词库（第一次开发、打包前；词库版本变了时重跑）
pnpm tauri dev                   # 开发运行（改 Rust 自动重编重启，改前端热更新）
pnpm tauri build                 # 打包（exe 在 src-tauri/target/release/，安装包在 bundle/nsis、bundle/msi）
pnpm build                       # 只检查前端能否编译
cargo test --manifest-path src-tauri/Cargo.toml   # Rust 单测
```

## 环境说明

- Windows 11，命令以 PowerShell 为准。Bash 里没有 cargo 和 `gh`：cargo 在 PowerShell 里用，先把 `$env:USERPROFILE\.cargo\bin` 加进 PATH，改完 Rust 先 `cargo fmt` 再测；查 GitHub 用 `curl https://api.github.com/...`
- 已装：Rust（`C:\Users\steve\.rustup`、`.cargo`）、VS C++ Build Tools（`C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools`）、Python 3.13、7-Zip（`C:\Program Files\7-Zip\7z.exe`，可看安装包内容）
- 工具只装在 C 盘默认位置或本项目内；pnpm 缓存通过 `pnpm-workspace.yaml` 的 `storeDir` 放在 `.pnpm-store/`
- Bash 里跑 Python 读写中文用 `python -I`，脚本里 `sys.stdout.reconfigure(encoding="utf-8")`。Bash 工具会把 heredoc 里的 `\\` 变成 `\`（`"\u0000"` 会变成真的 NUL），带反斜杠的替换脚本先写成文件再跑
- computer-use 实测：`request_access` 传 exe 完整路径（开发版 `E:\flashcard\src-tauri\target\debug\flashcard.exe`，打包版在 `target\release\`）。窗口默认 960×760 居中。关开发版要点窗口的 ×，直接杀进程 localStorage 可能来不及写盘
- 开发版的系统通知显示成「Windows PowerShell」发的（通知插件只给安装版设 AppUserModelID）。这台电脑的 Windows 通知总开关是关的（`HKCU\...\PushNotifications\ToastEnabled = 0`），通知测不到。测开机自启动：结束开发版，`pnpm dev` 单独起 vite，再带 `--autostart` 运行 exe；测完取消勾选或删掉 `Run` 里的 `Flashcard`（不然注册的是开发版路径）。`open_application` 会直接再起一个 exe，有单实例后只会叫出已有窗口
- 测自动优化：真实库的复习记录不够，测试库（快照后）里临时插一批模拟的 `review_log`（用不存在的 word_id 就行），测完除了恢复库，还要在 DevTools 的「应用程序 → 本地存储」里删掉 `fsrs.params`（控制台不让粘贴，`type` 会走剪贴板被拦）。设置页「提醒」那几行整行都是 label，点空白处会勾上开机自启动
- 看浅色模式：这台电脑是深色模式，临时把 `App.css` 里的 `prefers-color-scheme: dark` 改成 `light`（热更新就生效），看完改回
- 开发版里 Ctrl+Shift+I 开 DevTools（要另外 `request_access` 授权 `msedgewebview2.exe`）；控制台默认禁止粘贴，查数据就临时加 `console.log` 看。热更新可能留下旧状态，看着不对先整页刷新（在 DevTools 里按 F5）

## 开发约定

- 调度、词库整理、导入导出解析、数据库读写等核心逻辑必须有单元测试
- UI 文案中文（英文用 `t()` 并写）
- 不提交构建产物（`dist/`、`src-tauri/target/`）、`ecdict.db`、本地数据库、`.cache/`、`.pnpm-store/`
