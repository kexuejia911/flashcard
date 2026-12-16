# CLAUDE.md

本文件面向开发与协作代理，记录产品约束、架构实现与调试约定。功能与使用说明见 [README.md](README.md)（含中英文）。

## 项目简介

本地**英文单词记忆卡片** Windows 桌面软件（开源仓库 `https://github.com/kexuejia911/flashcard`），纯本地存储、无账号。产物为 Tauri 打包的 Windows 安装包（NSIS / MSI），离线词库随资源文件安装至程序目录。

## 产品决定（勿擅自更改）

- **加词规则**：仅填单词（和可选备注）；音标、词性、中英文释义来自离线词库 ECDICT；词库未收录的词禁止添加（提示拼写相近候选）
- **开源合规**：软件与仓库不含任何有道内容，不抓取有道释义或例句；**例句仅用户自写**
- **发音策略**：真人发音仅在**首次播放**时从有道下载并缓存，不预装、加词时不下载；不可用时回退系统语音，设置中可关闭
- **删除与重置**：删单词时同步删除用户内容与复习记录，**仅保留发音缓存**；重置进度只删 `review_state` 并清空 `mastered_at`，保留 `review_log`
- **复习展示**：评分按钮**不显示「多久后再出现」**，卡片不显示稳定性；文档不写死 FSRS 复习间隔天数
- **复习入口**：启动默认进复习开始页；开始复习后不可切换单词本
- **成就**：单词首次达到「已掌握」时记 `words.mastered_at` 并进掌握墙，之后遗忘也保留（撤销那次评分或重置进度才清除）；年度总结与徽章都由 `review_log` 现算，不另存表；挑战类徽章读前端 `challenge.best`
- **挑战**：生存模式（3 条命、四选一，看词选义 / 看义选词 / 听音选词），只用学过的词出题，不写复习记录、不影响 FSRS
- **表结构迁移**（v0.1.0 已发布，`user_version` 1）：改表结构时建表语句写最新结构，并在 `db::MIGRATIONS` 末尾追加升级 SQL、`SCHEMA_VERSION` 加一（v0.1.1 为 2：加 `words.mastered_at`），老用户启动时逐版迁移；备份 JSON 新增字段须可缺省（`Option`）以读入旧备份
- **暂不做图片功能**

## 工作方式与开发约定

- 始终用**中文**交流；代码注释、commit message 用中文（标识符英文），UI 文案中英双写（`t("中文", "English")`）
- 优先**简单、可靠**，小步改动、不加不必要依赖；核心逻辑（调度、词库整理、导入导出、数据库读写）必须有单元测试
- **仅在用户明确说「提交并推送」时** commit / push；commit message 末尾加 `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`；git 身份仅在本仓库配置（`kexuejia911` + GitHub noreply 邮箱）
- 用户可见变更同步更新 `README.md`（中英文两节）；实现细节与约定更新本文件
- 不提交构建产物（`dist/`、`src-tauri/target/`）、`ecdict.db`、本地数据库、`.cache/`、`.pnpm-store/`
- **实测与本地库**：新功能需在开发版窗口实测；测试前用 SQLite backup 拍快照（`flashcard.db.before-test`），测完关窗口、删 `-wal`/`-shm` 后恢复。改表结构前先停开发版并备份 `%APPDATA%\com.kexuejia.flashcard\flashcard.db`，由开发版启动时自动迁移后核对词数/复习记录数，用户确认后再删备份；含新列但版本号未升的快照不能直接恢复（迁移会报重复列）。发版前须确认上一版的库能升级（单测 `upgrades_v1_database_from_v0_1_0` 一类）。「打包试试」仅本地跑 `pnpm tauri build`（不打 tag、不建 Release、不运行安装程序）
- **发布与签名**：推送 `v*` 标签触发 `.github/workflows/release.yml`（GitHub 托管 Windows 机器生成词库、跑测试、打包，产出 Release 草稿，标签须与 `tauri.conf.json` 版本一致）；设置仓库变量 `SIGNPATH_ORGANIZATION_ID` / `SIGNPATH_PROJECT_SLUG` / `SIGNPATH_SIGNING_POLICY_SLUG` 与密钥 `SIGNPATH_API_TOKEN` 后自动提交 SignPath Foundation 签名并等待人工批准，产物配置副本在 `.github/signpath/`。SignPath 要求 README 保留「代码签名政策」与「隐私政策」两节，并在安装时展示隐私说明：安装程序许可页 `src-tauri/installer/license.rtf`（`bundle.licenseFile`，NSIS 与 MSI 共用）由 `scripts/build_installer_license.py` 生成（RTF 用 `\uN?` 转义中文，纯文本会在 MSI 中乱码），新增联网行为须同步 README 隐私政策与该脚本后重新生成

## 技术栈与样式

- **框架**：Tauri 2（Rust + WebView2）+ React + TypeScript + Vite + pnpm，无 UI 库；样式集中在 `src/App.css`（全用 `:root` CSS 变量，深色模式通过 `@media (prefers-color-scheme: dark)` 跟随系统）
- **视觉与字体**：索引卡视觉母题（白卡纸、`--rule-red`、`--rule-blue`、`--accent`、`--highlight`），图标用 `lucide-react`（ISC）。英文正文用 `--font-en`（OFL：`Literata` 默认 / `Andika`，`main.tsx` 启动时通过 `applyEnFont()` 写入 `<html data-en-font>` 切换），大数字固定 `--font-display`（Literata），音标用 `--font-ipa`（Segoe UI）。**英文禁用斜体**，也不用 Segoe UI 显示英文正文
- **色板变量**：评分按钮 `--rate-*`（`color-mix` 衍生深浅）、单词本 `--book-1..6`（`bookColor(id)` 轮流）、状态色阶 `--st-new/learning/young/mastered`（浅/深色均校验过对比度，改动需重验）
- **应用图标**：源文件 `src-tauri/icons/icon.svg`（同 `Art.tsx` `Logo`），修改后运行 `pnpm tauri icon src-tauri/icons/icon.svg` 并删掉 `android/`、`ios/`、`64x64.png`
- **存储与词库**：SQLite（`rusqlite` bundled），数据目录 `%APPDATA%\com.kexuejia.flashcard\`（`flashcard.db` + `audio\<id>.mp3`）。`scripts/build_ecdict.py` 生成离线词库 `src-tauri/resources/ecdict.db`（约 60 MB，不入库；`ECDICT-LICENSE.txt` 入库），启动时 `resolve("resources/ecdict.db", BaseDirectory::Resource)` 后 `ATTACH` 为只读 `ecdict` 库；词库含 `preset_word(preset, word)` 表（ECDICT 标签 `zk gk cet4 cet6 ky ielts toefl gre` + `scripts/presets/uscis.txt`），缺表报「词库是旧版本」
- **网络与插件**：Rust `reqwest` 仅用于下载发音；插件含 `dialog`、`opener`、`notification`、`autostart`（写注册表 `HKCU\...\Run`，带 `--autostart`）、`single-instance`；托盘用 `tray-icon` 在前端 JS API 创建

## 代码结构

### 后端（`src-tauri/src/`）

| 文件 | 职责 |
| --- | --- |
| `db.rs` | 建表、词库查询（`dict_entry` / `suggest` / `require_in_dict`）、单词与单词本 CRUD、发音缓存、复习队列、统计、导入；函数只依赖 `&Connection`，单测用内存库 + `ECDICT_SCHEMA` |
| `ecdict.rs` | 词库格式化纯函数：`format`（中文释义）、`format_en`（英文释义）、`phonetic`（`'`→`ˈ`）、`edit_distance`（含相邻对调） |
| `srs.rs` | FSRS-5 调度纯函数（`Params` 传参，含 `schedule_fuzzed`）；`schedule` / `previews` 仅单测使用 |
| `achieve.rs` | 成就查询：`mastery_list`（掌握前的复习/重来次数）、`summary_years` / `year_summary`（按 `utc_offset` 分本地日期）、`achievements`（各系列分档门槛常量 `*_TIERS`，解锁时间取首次达到门槛的那条记录） |
| `optimize.rs` | 基于复习历史优化 FSRS 参数的纯函数（`eligible_reviews`、`should_optimize`、`optimize`） |
| `audio.rs` | 请求有道网页发音接口 `https://dict.youdao.com/dictvoice?type=2&audio=<词>`（返回 `audio/mpeg` 成功，JSON 表示无发音；禁用有道释义/例句接口） |
| `transfer.rs` | JSON 备份、CSV/TXT 读写、GBK 自动识别与单词本拆分（`split_books`）纯函数 |
| `lib.rs` | 注册全部 Tauri 命令、初始化数据库与词库；窗口配置 `visible: false`，普通启动由 Rust 显示，开机自启（`--autostart`）交前端处理 |

### 前端（`src/`）

| 文件 | 职责 |
| --- | --- |
| `api.ts` | Tauri 命令封装、发音播放（mp3 Blob / 系统语音回退）、localStorage 设置读写、状态判定、时间格式化、搜索 |
| `tray.ts` | 托盘菜单（打开 / `destroy()` 退出，刷新时排队重建）、关窗缩托盘、开机自启、`onDueCount` 提醒与托盘提示更新 |
| `i18n.ts` | `t("中文", "English")`、`plural`、`trError`（按固定文案/前缀翻译 Rust 中文错误，改 Rust 错误文案须同步） |
| `MeaningSwitch.tsx` | 分段选择 `Segmented`、复习页「中 / EN」切换、`useMeaningLang` |
| `Art.tsx` | `Logo`、`DoneArt`、`EmptyArt` 内联 SVG、`bookColor`、`KIND_ICONS` |
| `App.tsx` | 左侧导航栏（`NAV`：复习、挑战、单词、单词本、统计、成就 + 底部设置，复习徽标 >99 显示 `99+`，`onMouseDown` 阻止抢焦点）、`reviewing` 内存态、`useAutoZoom`（>1100×820 最高放大 1.6 倍） |
| `Review.tsx` | 复习开始页（范围下拉、卡堆、开始/继续）、复习交互、拼写校验、学习等待倒计时、会话内撤销、刚掌握时右下角 `MasteredToast`（`review_word` 传 `cards`，后端 `db::mark_mastered` 判定） |
| `WordList.tsx` | 双栏单词列表、增删（`parseSuggest` 解析候选词，改 Rust `NotInDict` 文案须同步）、行内编辑 `EditRow`（`PosPicker`、`BookPicker`）、筛选排序；导出 `showBookInWordList` |
| `Books.tsx` | 单词本管理与内置考试词表（`presetInfo`，导入/删除单词本均用 `ConfirmDialog` 弹框确认）；删除当前复习范围时退回全部 |
| `Dialog.tsx` | `ConfirmDialog`：原生 `<dialog>` 模态确认框（挂载即 `showModal`，Esc/点遮罩/取消走 `onCancel`；`danger` 时默认聚焦「取消」） |
| `Challenge.tsx` / `survival.ts` | 生存挑战页 / 纯前端出题计分逻辑（`makeQuestion` 优先同词性干扰项、`answer`、`nextQuestion`、`finish`）；不写 `review_log`、不影响 FSRS。进行中的一局存在模块变量 `savedGame`，切页不丢。`survival.ts` 不能叫 `challenge.ts`（与 `Challenge.tsx` 仅大小写不同，tsc 报错） |
| `Stats.tsx` | 统计卡片（导出 `Tile`）、状态分布条、近 30 天与未来 7 天纯 CSS 柱状图 |
| `Achievements.tsx` | 成就页三视图：掌握墙（排序、遗忘的标「巩固中」）、年度总结、成就徽章（`FAMILIES` 文案；多档系列一卡一组，单档的合为「特别成就」；铜/银/金/紫/蓝用 `--medal-1..5`） |
| `Settings.tsx` / `Transfer.tsx` | 设置分组面板与文件导入导出（`@tauri-apps/plugin-dialog`） |

### `localStorage` 键（无设置表）

`review.newLimit`（默认 20）、`review.cards`（逗号分隔，默认 `0`）、`review.shuffle`（默认开）、`review.autoPlay`、`review.retention`（0.7–0.97，默认 0.9）、`review.scope` / `words.book`（JSON：`null` 全部 / `0` 未加入单词本 / 单词本 id，`validScope` 校验）、`words.filter`、`words.sort`、`ui.lang`、`meaning.lang`（`zh`/`en`，默认 `zh`）、`ui.enFont`（`literata`/`andika`）、`audio.online`、`remind.enabled`（默认开）、`tray.enabled`（默认关）、`fsrs.params`（JSON：`{ weights, reviews, lossBefore, lossAfter, improved, at }`）、`challenge.kinds`（逗号分隔 `word`/`meaning`/`audio`，默认全选）、`challenge.scope`（同 `review.scope`）、`challenge.best`（JSON：`{ score, streak }`）。开机自启直接读系统注册表（`isEnabled()`）。

## 数据模型与核心逻辑

### SQLite 表结构

- `ecdict.ecdict(word PK NOCASE, phonetic, translation, rank, definition)`：只读词库；`rank`（COCA 优先，次选 BNC，0 为未知）用于候选词与预设导入排序
- `words(id, word UNIQUE NOCASE, note, pos, meaning, meaning_en, example, example_zh, created_at, suspended, flagged, mastered_at)`：`pos`/`meaning`/`meaning_en` 仅存用户自定义值，与词库一致存 `NULL`（`db::save_fields`）以自动跟随词库；`suspended` 排除出队列/统计四类/预测；易忘词按最大 `lapses >= 4`（`LEECH_LAPSES`）前端现算；`mastered_at` 为首次掌握时间（随 JSON 备份导入导出）
- `books(id, name UNIQUE NOCASE, created_at)` + `word_books(word_id, book_id)`：按 `id` 排序，名字经 `db::normalize_book` 清洗（去 `,;，；、`、最长 20 字 `BOOK_MAX_CHARS`）。界面统一称「单词本」（词库专指 ECDICT）
- `review_state(word_id, card, due_at, phase, step, reps, lapses, stability, difficulty, interval_days, last_review)`：主键 `(word_id, card)`，无行即未学习；`card` 0 看词识义 / 1 看义想词 / 2 看义拼写 / 3 听音拼写；`phase` 1 学习中 / 2 复习 / 3 重新学习
- `review_log(id, word_id, card, rating 1-4, reviewed_at)`
- `audio_cache(id, word UNIQUE NOCASE, audio_file, updated_at)`：无行未下载，`audio_file` 为 `NULL` 表示有道无此词（不再请求）；网络错误不入库

### 导入导出

- `.json` 按备份解析（含 `app`/`version`/`exportedAt`/`words`，也接受纯单词数组，不含 `review_log` 与 mp3）；其余按 CSV/TXT 解析（UTF-8/GBK 自动识别、逗号/Tab 识别、带表头按列名匹配，否则第 1 列单词第 2 列中文释义）
- `db::import_entries` 单事务执行（**新插单词的 `last_insert_rowid` 须在新建单词本之前获取**）；已有单词跳过仅归入单词本，词库未收录跳过并记入 `ImportResult.notFound`；预设导入按 `rank` 升序（0 置后）

### FSRS-5 调度与复习规则

- **参数与优化**：19 参数（`W_BOUNDS` 裁剪）+ 目标记忆保持率（`RETENTION_RANGE` 0.7–0.97，默认 0.9）；前端启动及每 6 小时调 `auto_optimize(lastReviews)`，跨天复习满 `MIN_REVIEWS`（400）次首次优化、之后每增 20%（至少 100 次）在 `spawn_blocking` 中以 Adam 300 步重算（含向默认参数拉回的正则 `PRIOR_STRENGTH`，跳过导入的进度与日志不匹配卡片）
- **阶段与抖动**：学习步骤（1m, 10m）→ 复习（按天）→ 重来进重学（10m）；同天用短期公式、跨天用标准公式；仅复习阶段选重来计 `lapses`；四档间隔严格递增（上限 100 年）；按天间隔使用基于 `(word_id, card, prev_reps)` 的 splitmix64 确定性 fuzz（撤销重评结果一致）
- **队列与状态**：`review_queue` 取今日结束前（`until`）到期卡；**兄弟卡规则**：每词每日最多出一张卡（学习/重学优先，复习取最早到期且当日未复习，新卡按编号最小方式放出）；新卡上限 = `newLimit - 今日首次复习卡数`；单词状态（前后端一致）：均未学→未学习，有非复习阶段→学习中，已启用方式全学过且间隔 `>= 21` 天（`MASTERED_DAYS`）→已掌握，其余→巩固中；统计按 `utcOffset` 分本地天
- **复习页交互**：拼写忽略大小写、首尾空格、弯引号转直引号（拼对禁选重来，拼错仅能重来）；看义类卡片翻面前禁自动发音与 `R` 键；学习/重学未到 `dueAt` 显示倒计时与「提前复习」，`curKey` 锁定当前卡不中途切换；卡片顶部固定防跳动，例句目标词 `<mark>` 高亮

## 常用命令

```powershell
pnpm install                                    # 安装依赖
python scripts/build_ecdict.py                  # 生成离线词库（首次开发、打包或词库版本升级时）
pnpm tauri dev                                  # 开发运行（Rust 自动重编重启，前端热更新）
pnpm tauri build                                # 本地打包（exe 与 NSIS/MSI 安装包）
pnpm build                                      # 仅检查前端编译
cargo fmt --manifest-path src-tauri/Cargo.toml  # 格式化 Rust 代码
cargo test --manifest-path src-tauri/Cargo.toml # 运行 Rust 单元测试
```

## 环境与调试说明

- **系统与工具**：Windows 11，命令以 PowerShell 为准；Rust 在 `C:\Users\steve\.cargo\bin`（Bash 中缺 `cargo`/`gh`，PowerShell 先加 PATH；改完 Rust 先 `cargo fmt` 再测）；已装 VS 2022 Build Tools、Python 3.13、7-Zip、GitHub CLI（`C:\Program Files\GitHub CLI\gh.exe`，已登录）；pnpm 缓存通过 `pnpm-workspace.yaml` 存于 `.pnpm-store/`
- **脚本编码**：Bash 下跑 Python 处理中文用 `python -I` 并在脚本设 `sys.stdout.reconfigure(encoding="utf-8")`，含反斜杠的脚本写文件后再执行
- **实测注意事项**：
  - 开发版 exe：`E:\flashcard\src-tauri\target\debug\flashcard.exe`（窗口默认 960×760 居中）；关闭开发版请点窗口 `×`，强杀进程可能导致 `localStorage` 未落盘
  - 系统通知：开发版显示为 PowerShell 发送，且本机通知总开关关闭（`ToastEnabled = 0`）故无法实测弹窗
  - 开机自启测试：停开发版，单起 `pnpm dev`，再以 `--autostart` 运行 exe；测完务必取消勾选或清理注册表 `Run` 中的 `Flashcard`
  - 自动优化测试：在测试库快照中插入模拟 `review_log`（可用虚拟 `word_id`），测完恢复库并在 DevTools（`Ctrl+Shift+I`）的「应用程序 → 本地存储」删掉 `fsrs.params`；控制台禁止粘贴，查数据用 `console.log`；热更新异常时按 `F5` 整页刷新
  - 浅色模式预览：本机为深色模式，可临时将 `App.css` 的 `prefers-color-scheme: dark` 改为 `light` 查看后还原
