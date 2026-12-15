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
      <Panel icon={Languages} title={t("语言和字体", "Language and font")}>
        <div className="row">
          <span className="row-name">{t("界面语言", "Interface")}</span>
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
          <span className="row-name">{t("释义", "Definitions")}</span>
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
            "复习时也可以点卡片上方的「中 / EN」或按 L 临时切换。显示英文释义时不显示例句的中文翻译；词库里没有英文释义的词仍显示中文，可以在单词页编辑时自己写。",
            "You can also switch with the 中 / EN buttons on the review page, or press L. With English definitions, example translations are hidden. Words without an English definition fall back to Chinese; you can write your own on the Words page.",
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
            "单词、例句和英文释义用的字体。Literata 是印刷体，字母和词典、原版书上印的一样；Andika 是专门给初学读写的人设计的，字大、字距宽，a 和 g 是手写的写法。两种都能分清大写 I、小写 l 和数字 1。",
            "Used for words, examples and English definitions. Literata is a book typeface, with letters as printed in dictionaries; Andika is designed for beginning readers, larger and more open, with a and g written as by hand. Both tell capital I, small l and 1 apart.",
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
            "每种方式是一张单独的卡，各自安排复习。同一个词一天只出一张卡：先学会第一种，之后的日子再出其他方式的新卡。至少要选一种。",
            "Each method is a separate card with its own schedule. A word shows up at most once a day: its first card comes first, and its other methods are introduced on later days. Choose at least one.",
          )}
        </p>
        <label className="row">
          <span className="row-name">{t("打乱顺序，几种方式混在一起出", "Shuffle the order, mixing the methods")}</span>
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

      <Panel icon={GalleryVerticalEnd} title={t("复习", "Review")}>
        <div className="row">
          <label className="row-name" htmlFor="new-limit">
            {t("每天最多学几张新卡", "New cards per day")}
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
            "每种复习方式各算一张卡；到期的旧卡不受限制，总会全部出现。一次导入很多单词时，新卡会按添加顺序每天放出一批。",
            "Each review method counts as one card. Due cards are not limited and always show up. After a big import, new cards are released a batch a day in the order the words were added.",
          )}
        </p>
        <label className="row">
          <span className="row-name">{t("每出现一张卡自动读一遍", "Read each card aloud when it appears")}</span>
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

      <Panel icon={Gauge} title={t("复习安排", "Scheduling")}>
        <div className="row">
          <label className="row-name" htmlFor="retention">
            {t("目标记住率", "Target retention")}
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
            `复习安排在大约还有这么大把握记得的时候，默认 ${DEFAULT_RETENTION * 100}%。调高复习更勤、记得更牢；调低复习次数少，但忘得多。只影响之后的安排，已经排好的日子不变。`,
            `Reviews are scheduled for when you're about this likely to still remember. Default ${DEFAULT_RETENTION * 100}%. Higher means more frequent reviews and better recall; lower means fewer reviews but more forgetting. Only affects future scheduling.`,
          )}
        </p>
        <div className="row">
          <span className="row-name">{t("记忆参数", "Memory model")}</span>
          <span className="row-value">
            {fsrs?.improved
              ? t(
                  `已按你的 ${fsrs.reviews} 次复习优化（${new Date(fsrs.at).toLocaleDateString()}）`,
                  `Tuned to your ${fsrs.reviews} reviews (${new Date(fsrs.at).toLocaleDateString()})`,
                )
              : fsrs
                ? t(`按 ${fsrs.reviews} 次复习试过，默认参数最合适`, `Checked against ${fsrs.reviews} reviews; defaults fit best`)
                : t("默认", "Default")}
          </span>
        </div>
        <p className="row-desc">
          {t(
            `软件会用你自己的复习记录自动调整记忆参数，让安排更贴合你记单词的快慢。隔天以上的复习满 ${FSRS_MIN_REVIEWS} 次时第一次调整，之后每多 20% 再调一次。`,
            `The app tunes its memory model to your own review history, so scheduling fits how fast you learn and forget. It first tunes after ${FSRS_MIN_REVIEWS} reviews made a day or more apart, then again each time that grows by 20%.`,
          )}
          {!fsrs &&
            fsrsCount !== null &&
            t(
              `现在有 ${fsrsCount} 次，还差 ${Math.max(FSRS_MIN_REVIEWS - fsrsCount, 0)} 次。`,
              ` You have ${fsrsCount}; ${Math.max(FSRS_MIN_REVIEWS - fsrsCount, 0)} to go.`,
            )}
        </p>
      </Panel>

      <Panel icon={Volume2} title={t("发音", "Pronunciation")}>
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
            "某个词第一次播放时从有道词典的在线接口下载美音并存在本地，之后离线也能播放；没联网或没有真人发音时用系统语音。关掉后不再联网下载，只播放已经下载过的，其余用系统语音。",
            "The first time a word is played, its US pronunciation is downloaded from Youdao Dictionary's online service and saved locally, so it plays offline afterwards. Without a connection or a recording, the system voice is used. When off, nothing is downloaded; only saved recordings play, and the system voice is used for the rest.",
          )}
        </p>
      </Panel>

      <Panel icon={Bell} title={t("提醒", "Reminders")}>
        <label className="row">
          <span className="row-name">{t("有要复习的单词时弹系统通知", "Show a notification when cards are due")}</span>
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
          <span className="row-name">{t("关闭窗口后留在托盘", "Keep running in the tray when the window is closed")}</span>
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
            "软件开着的时候才能提醒：窗口不在前台时，每天第一次有要复习的卡提醒一次，复习完后又有卡到期再提醒一次。留在托盘时点窗口的 × 只是隐藏，单击托盘图标打开，右键菜单里退出。开机自动启动时，留在托盘就不弹窗口，否则窗口最小化。",
            "Reminders only work while the app is running: when the window is not in front, you get one notification the first time cards are due each day, and another if more cards become due after you finish. With the tray option, × only hides the window; click the tray icon to open it and use its right-click menu to quit. When started with Windows, the app stays in the tray, or starts minimized if the tray option is off.",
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
