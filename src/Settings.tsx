import { ReactNode, useEffect, useState } from "react";
import { Bell, Check, GalleryVerticalEnd, Gauge, Languages, Layers, LucideIcon, Volume2 } from "lucide-react";
import { KIND_ICONS } from "./Art";
import {
  CARD_KINDS,
  DEFAULT_RETENTION,
  FSRS_MIN_REVIEWS,
  RETENTION_MAX,
  RETENTION_MIN,
  fsrsReviewCount,
  getFsrsParams,
  getRetention,
  setRetention,
  CardKind,
  cardKindLabel,
  EnFont,
  getAutoPlay,
  getCardKinds,
  getEnFont,
  getNewLimit,
  getOnlineAudio,
  getShuffle,
  setAutoPlay,
  setCardKinds,
  setEnFont,
  setNewLimit,
  setOnlineAudio,
  setShuffle,
} from "./api";
import { Lang, getLang, t } from "./i18n";
import { Segmented, useMeaningLang } from "./MeaningSwitch";
import Transfer from "./Transfer";
import { getAutostart, getRemindOn, getTrayOn, setAutostart, setRemindOn, setTrayOn } from "./tray";

/** 设置页：语言、复习、发音、导入导出 */
export default function SettingsPage({
  onChanged,
  onLangChange,
}: {
  onChanged: () => void;
  onLangChange: (l: Lang) => void;
}) {
  const [meaningLang, setMeaningLang] = useMeaningLang();
  const [enFont, setEnFontState] = useState(getEnFont);
  const [limit, setLimit] = useState(() => String(getNewLimit()));
  const [autoPlay, setAutoPlayState] = useState(getAutoPlay);
  const [onlineAudio, setOnlineAudioState] = useState(getOnlineAudio);
  const [kinds, setKinds] = useState<CardKind[]>(getCardKinds);
  const [shuffle, setShuffleState] = useState(getShuffle);
  const [retention, setRetentionText] = useState(() => String(Math.round(getRetention() * 100)));
  const fsrs = getFsrsParams();
  // 隔天以上的复习次数：还没优化过时显示还差多少
  const [fsrsCount, setFsrsCount] = useState<number | null>(null);
  useEffect(() => {
    fsrsReviewCount()
      .then(setFsrsCount)
      .catch(() => setFsrsCount(null));
  }, []);
  const [trayOn, setTrayOnState] = useState(getTrayOn);
  const [remindOn, setRemindOnState] = useState(getRemindOn);
  // 开机自启动存在系统里，异步读；读出来之前不显示勾选状态
  const [autostart, setAutostartState] = useState<boolean | null>(null);
  useEffect(() => {
    getAutostart()
      .then(setAutostartState)
      .catch(() => setAutostartState(false));
  }, []);

  /** 勾选 / 取消一种复习方式（至少留一种） */
  function toggleKind(k: CardKind) {
    const next = kinds.includes(k) ? kinds.filter((x) => x !== k) : [...kinds, k].sort((a, b) => a - b);
    if (next.length === 0) return;
    setCardKinds(next);
    setKinds(next);
    onChanged();
  }
  const [message, setMessage] = useState<{ text: string; error?: boolean } | null>(null);

  function changeRetention(v: string) {
    setRetentionText(v);
    const n = Number(v) / 100;
    if (v.trim() !== "" && n >= RETENTION_MIN && n <= RETENTION_MAX) setRetention(n);
  }

  function changeLimit(v: string) {
    setLimit(v);
    const n = Number(v);
    if (v.trim() !== "" && Number.isInteger(n) && n >= 0 && n <= 9999) {
      setNewLimit(n);
      onChanged();
    }
  }

  return (
    <div className="settings">
      <Panel icon={Languages} title={t("语言与字体", "Language & font")}>
        <div className="row">
          <span className="row-name">{t("界面语言", "Interface language")}</span>
          <Segmented
            value={getLang()}
            onChange={onLangChange}
            options={[
              { value: "zh", label: "中文" },
              { value: "en", label: "English" },
            ]}
          />
        </div>
        <div className="row">
          <span className="row-name">{t("释义语言", "Definition language")}</span>
          <Segmented
            value={meaningLang}
            onChange={setMeaningLang}
            options={[
              { value: "zh", label: t("中文", "Chinese") },
              { value: "en", label: t("英文", "English") },
            ]}
          />
        </div>
        <p className="row-desc">
          {t(
            "复习时也可点击卡片顶部的「中 / EN」按钮或按 L 键临时切换。使用英文释义时将隐藏例句中文翻译；若词库暂无英文释义，则自动回退显示中文，可在「单词」页编辑补充。",
            "You can also switch on the review page using the 中 / EN toggle or by pressing L. When using English definitions, Chinese example translations are hidden. Words without an English definition fall back to Chinese and can be edited on the Words page.",
          )}
        </p>
        <div className="row">
          <span className="row-name">{t("英文字体", "English font")}</span>
          <Segmented
            value={enFont}
            onChange={(f: EnFont) => {
              setEnFont(f);
              setEnFontState(f);
            }}
            options={[
              { value: "literata", label: <span className="font-literata">Literata</span> },
              { value: "andika", label: <span className="font-andika">Andika</span> },
            ]}
          />
        </div>
        <p className="font-preview" lang="en">
          The garden blazed with colour.
          <span className="letters">I l 1 · a g</span>
        </p>
        <p className="row-desc">
          {t(
            "应用于单词、例句及英文释义。Literata 为传统印刷衬线体，字形接近词典与原版书籍；Andika 专为读写学习者设计，字形清晰、字距舒展，采用单层手写体 a 与 g。两种字体均可清晰区分大写 I、小写 l 与数字 1。",
            "Applied to words, examples, and English definitions. Literata is a book serif typeface similar to dictionaries and printed books; Andika is designed for learners, larger and more open, with single-story handwritten forms for a and g. Both clearly distinguish capital I, lowercase l, and 1.",
          )}
        </p>
      </Panel>

      <Panel icon={Layers} title={t("复习方式", "Review methods")}>
        <div className="kind-list">
          {CARD_KINDS.map((k) => {
            const Icon = KIND_ICONS[k];
            const on = kinds.includes(k);
            return (
              <label key={k} className={on ? "kind-tile on" : "kind-tile"}>
                <input
                  type="checkbox"
                  checked={on}
                  disabled={kinds.length === 1 && on}
                  onChange={() => toggleKind(k)}
                />
                <Icon size={18} />
                <span>{cardKindLabel(k)}</span>
                <Check size={15} strokeWidth={2.6} className="tick" />
              </label>
            );
          })}
        </div>
        <p className="row-desc">
          {t(
            "每种复习方式对应一张独立卡片并分别排期。每个单词每日最多出现一张卡片：优先学习第一种方式，后续日期再依次引入其他方式。至少需保留一种。",
            "Each review method is tracked as a separate card with its own schedule. Each word appears at most once per day: its first method is introduced first, followed by other methods on subsequent days. At least one must remain enabled.",
          )}
        </p>
        <label className="row">
          <span className="row-name">{t("随机打乱复习顺序", "Shuffle review order")}</span>
          <input
            type="checkbox"
            className="switch"
            checked={shuffle}
            onChange={(e) => {
              setShuffle(e.target.checked);
              setShuffleState(e.target.checked);
            }}
          />
        </label>
      </Panel>

      <Panel icon={GalleryVerticalEnd} title={t("复习设置", "Review settings")}>
        <div className="row">
          <label className="row-name" htmlFor="new-limit">
            {t("每日新卡上限", "New cards per day")}
          </label>
          <span className="row-control">
            <input
              id="new-limit"
              type="number"
              min={0}
              max={9999}
              value={limit}
              onChange={(e) => changeLimit(e.target.value)}
            />
            {t("张", "")}
          </span>
        </div>
        <p className="row-desc">
          {t(
            "每种复习方式单独计为一张卡片；已到期的复习卡片不受此上限限制。批量导入单词时，新卡将按添加顺序逐日分批释放。",
            "Each review method counts as one card. Due review cards are unlimited and always appear. After a bulk import, new cards are released in daily batches in the order added.",
          )}
        </p>
        <label className="row">
          <span className="row-name">{t("显示卡片时自动发音", "Auto-play pronunciation")}</span>
          <input
            type="checkbox"
            className="switch"
            checked={autoPlay}
            onChange={(e) => {
              setAutoPlay(e.target.checked);
              setAutoPlayState(e.target.checked);
            }}
          />
        </label>
      </Panel>

      <Panel icon={Gauge} title={t("复习调度", "Scheduling")}>
        <div className="row">
          <label className="row-name" htmlFor="retention">
            {t("目标记忆保持率", "Target retention")}
          </label>
          <span className="row-control range">
            <input
              id="retention"
              type="range"
              min={RETENTION_MIN * 100}
              max={RETENTION_MAX * 100}
              step={1}
              value={retention}
              onChange={(e) => changeRetention(e.target.value)}
            />
            <output htmlFor="retention">{retention}%</output>
          </span>
        </div>
        <p className="row-desc">
          {t(
            `系统会在记忆保持率接近该值时安排下次复习（默认 ${DEFAULT_RETENTION * 100}%）。数值越高，复习越频繁、记忆越牢固；数值越低，复习负担越轻，但遗忘率会相应升高。调整后仅对后续排期生效，不影响已排定日期。`,
            `Reviews are scheduled when your estimated probability of recall approaches this target (default ${DEFAULT_RETENTION * 100}%). Higher values mean more frequent reviews and stronger retention; lower values reduce workload at the cost of more forgetting. Only affects future scheduling.`,
          )}
        </p>
        <div className="row">
          <span className="row-name">{t("记忆参数", "Memory model")}</span>
          <span className="row-value">
            {fsrs?.improved
              ? t(
                  `已根据 ${fsrs.reviews} 次复习记录优化（${new Date(fsrs.at).toLocaleDateString()}）`,
                  `Optimized from ${fsrs.reviews} reviews (${new Date(fsrs.at).toLocaleDateString()})`,
                )
              : fsrs
                ? t(`已基于 ${fsrs.reviews} 次复习评估，当前默认参数最优`, `Evaluated on ${fsrs.reviews} reviews; default parameters fit best`)
                : t("默认参数", "Default")}
          </span>
        </div>
        <p className="row-desc">
          {t(
            `系统将根据你的历史复习数据自动优化记忆参数，使复习间隔更贴合个人记忆规律。跨天复习满 ${FSRS_MIN_REVIEWS} 次时首次触发优化，此后复习量每增长 20% 自动更新一次。`,
            `The app automatically tunes its memory model using your review history so intervals match how you learn and forget. Optimization first runs after ${FSRS_MIN_REVIEWS} reviews spaced a day or more apart, and updates every 20% increase thereafter.`,
          )}
          {!fsrs &&
            fsrsCount !== null &&
            t(
              `当前已累计 ${fsrsCount} 次，还需 ${Math.max(FSRS_MIN_REVIEWS - fsrsCount, 0)} 次。`,
              ` Currently ${fsrsCount} recorded; ${Math.max(FSRS_MIN_REVIEWS - fsrsCount, 0)} remaining.`,
            )}
        </p>
      </Panel>

      <Panel icon={Volume2} title={t("发音设置", "Pronunciation")}>
        <label className="row">
          <span className="row-name">{t("使用真人发音", "Use recorded pronunciation")}</span>
          <input
            type="checkbox"
            className="switch"
            checked={onlineAudio}
            onChange={(e) => {
              setOnlineAudio(e.target.checked);
              setOnlineAudioState(e.target.checked);
            }}
          />
        </label>
        <p className="row-desc">
          {t(
            "首次播放单词时从有道词典在线下载美式真人发音并缓存至本地，后续支持离线播放；无网络或暂无真人发音时自动回退至系统语音。关闭后不再联网下载，仅播放已缓存的发音，其余使用系统语音。",
            "Downloads US recorded pronunciation from Youdao Dictionary on first playback and caches it locally for offline use. Falls back to the system voice when offline or unavailable. When disabled, no new audio is downloaded; cached recordings still play, and other words use the system voice.",
          )}
        </p>
      </Panel>

      <Panel icon={Bell} title={t("提醒与系统", "Reminders & system")}>
        <label className="row">
          <span className="row-name">{t("待复习提醒通知", "Notify when cards are due")}</span>
          <input
            type="checkbox"
            className="switch"
            checked={remindOn}
            onChange={(e) => {
              setRemindOn(e.target.checked);
              setRemindOnState(e.target.checked);
            }}
          />
        </label>
        <label className="row">
          <span className="row-name">{t("关闭窗口时最小化到系统托盘", "Minimize to tray when closed")}</span>
          <input
            type="checkbox"
            className="switch"
            checked={trayOn}
            onChange={(e) => {
              const on = e.target.checked;
              setTrayOnState(on);
              setTrayOn(on).catch((err) => setMessage({ text: String(err), error: true }));
            }}
          />
        </label>
        <label className="row">
          <span className="row-name">{t("开机自动启动", "Start with Windows")}</span>
          <input
            type="checkbox"
            className="switch"
            checked={autostart ?? false}
            disabled={autostart === null}
            onChange={(e) => {
              const on = e.target.checked;
              setAutostart(on)
                .then(() => setAutostartState(on))
                .catch((err) => setMessage({ text: String(err), error: true }));
            }}
          />
        </label>
        <p className="row-desc">
          {t(
            "仅在程序运行时触发通知：窗口不在前台时，每日首次出现待复习卡片将提醒一次；完成复习后若再次有卡片到期，会再次提醒。开启托盘驻留后，关闭窗口仅隐藏至托盘，左键单击托盘图标可重新打开，右键菜单可彻底退出。开机自启动时，若开启托盘驻留则静默启动至托盘，否则以最小化状态启动。",
            "Notifications require the app to be running: when the window is not in focus, you receive one notification the first time cards are due each day, and another if more cards become due after you finish. With tray mode enabled, closing the window hides it to the tray — click the tray icon to reopen or right-click to quit. On Windows startup, the app starts silently in the tray if enabled, or minimized otherwise.",
          )}
        </p>
      </Panel>

      <section className="settings-transfer">
        {message && <p className={message.error ? "msg error" : "msg"}>{message.text}</p>}
        <Transfer onImported={onChanged} onMessage={setMessage} />
      </section>
    </div>
  );
}

/** 设置页的一组：图标 + 标题，下面是一行行设置 */
function Panel({ icon: Icon, title, children }: { icon: LucideIcon; title: string; children: ReactNode }) {
  return (
    <section className="panel">
      <h3>
        <Icon size={18} />
        {title}
      </h3>
      {children}
    </section>
  );
}
