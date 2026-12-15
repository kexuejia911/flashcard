import { useEffect, useState } from "react";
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
  getAutoPlay,
  getCardKinds,
  getNewLimit,
  getOnlineAudio,
  getShuffle,
  setAutoPlay,
  setCardKinds,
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
      <section className="stat-box">
        <h3>{t("语言", "Language")}</h3>
        <div className="setting">
          <span className="setting-name">{t("界面语言", "Interface")}</span>
          <Segmented
            value={getLang()}
            onChange={onLangChange}
            options={[
              { value: "zh", label: "中文" },
              { value: "en", label: "English" },
            ]}
          />
        </div>
        <div className="setting">
          <span className="setting-name">{t("释义", "Definitions")}</span>
          <Segmented
            value={meaningLang}
            onChange={setMeaningLang}
            options={[
              { value: "zh", label: t("中文", "Chinese") },
              { value: "en", label: t("英文", "English") },
            ]}
          />
        </div>
        <p className="muted small">
          {t(
            "复习时也可以点卡片上方的「中 / EN」或按 L 临时切换。显示英文释义时不显示例句的中文翻译；词库里没有英文释义的词仍显示中文，可以在单词页编辑时自己写。",
            "You can also switch with the 中 / EN buttons on the review page, or press L. With English definitions, example translations are hidden. Words without an English definition fall back to Chinese; you can write your own on the Words page.",
          )}
        </p>
      </section>

      <section className="stat-box">
        <h3>{t("复习方式", "Review methods")}</h3>
        <div className="kind-list">
          {CARD_KINDS.map((k) => (
            <label key={k} className="setting">
              <input
                type="checkbox"
                checked={kinds.includes(k)}
                disabled={kinds.length === 1 && kinds.includes(k)}
                onChange={() => toggleKind(k)}
              />
              {cardKindLabel(k)}
            </label>
          ))}
        </div>
        <p className="muted small">
          {t(
            "每种方式是一张单独的卡，各自安排复习。同一个词一天只出一张卡：先学会看英文想中文，之后的日子再出其他方式的新卡。至少要选一种。",
            "Each method is a separate card with its own schedule. A word shows up at most once a day: its first card comes first, and its other methods are introduced on later days. Choose at least one.",
          )}
        </p>
        <label className="setting">
          <input
            type="checkbox"
            checked={shuffle}
            onChange={(e) => {
              setShuffle(e.target.checked);
              setShuffleState(e.target.checked);
            }}
          />
          {t("打乱顺序，几种方式混在一起出", "Shuffle the order, mixing the methods")}
        </label>
      </section>

      <section className="stat-box">
        <h3>{t("复习", "Review")}</h3>
        <label className="setting">
          {t("每天最多学", "Learn at most")}
          <input type="number" min={0} max={9999} value={limit} onChange={(e) => changeLimit(e.target.value)} />
          {t("张新卡", "new cards a day")}
        </label>
        <p className="muted small">
          {t(
            "每种复习方式各算一张卡；到期的旧卡不受限制，总会全部出现。一次导入很多单词时，新卡会按添加顺序每天放出一批。",
            "Each review method counts as one card. Due cards are not limited and always show up. After a big import, new cards are released a batch a day in the order the words were added.",
          )}
        </p>
        <label className="setting">
          <input
            type="checkbox"
            checked={autoPlay}
            onChange={(e) => {
              setAutoPlay(e.target.checked);
              setAutoPlayState(e.target.checked);
            }}
          />
          {t("每出现一张卡自动读一遍", "Read each card aloud when it appears")}
        </label>
      </section>

      <section className="stat-box">
        <h3>{t("复习安排", "Scheduling")}</h3>
        <label className="setting">
          {t("目标记住率", "Target retention")}
          <input
            type="number"
            min={RETENTION_MIN * 100}
            max={RETENTION_MAX * 100}
            value={retention}
            onChange={(e) => changeRetention(e.target.value)}
            onBlur={() => setRetentionText(String(Math.round(getRetention() * 100)))}
          />
          %
        </label>
        <p className="muted small">
          {t(
            `复习安排在大约还有这么大把握记得的时候，默认 ${DEFAULT_RETENTION * 100}%，可填 ${RETENTION_MIN * 100}–${RETENTION_MAX * 100}。调高复习更勤、记得更牢；调低复习次数少，但忘得多。只影响之后的安排，已经排好的日子不变。`,
            `Reviews are scheduled for when you're about this likely to still remember. Default ${DEFAULT_RETENTION * 100}%, range ${RETENTION_MIN * 100}–${RETENTION_MAX * 100}. Higher means more frequent reviews and better recall; lower means fewer reviews but more forgetting. Only affects future scheduling.`,
          )}
        </p>
        <p className="setting">
          {fsrs?.improved
            ? t(
                `记忆参数：已按你的 ${fsrs.reviews} 次复习自动优化（${new Date(fsrs.at).toLocaleDateString()}）`,
                `Memory model: tuned to your ${fsrs.reviews} reviews (${new Date(fsrs.at).toLocaleDateString()})`,
              )
            : fsrs
              ? t(
                  `记忆参数：按你的 ${fsrs.reviews} 次复习试过优化，默认参数已经最合适`,
                  `Memory model: checked against your ${fsrs.reviews} reviews; the defaults fit best`,
                )
              : t("记忆参数：默认", "Memory model: default")}
        </p>
        <p className="muted small">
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
      </section>

      <section className="stat-box">
        <h3>{t("发音", "Pronunciation")}</h3>
        <label className="setting">
          <input
            type="checkbox"
            checked={onlineAudio}
            onChange={(e) => {
              setOnlineAudio(e.target.checked);
              setOnlineAudioState(e.target.checked);
            }}
          />
          {t("使用真人发音", "Use recorded pronunciation")}
        </label>
        <p className="muted small">
          {t(
            "某个词第一次播放时从有道词典的在线接口下载美音并存在本地，之后离线也能播放；没联网或没有真人发音时用系统语音。关掉后不再联网下载，只播放已经下载过的，其余用系统语音。",
            "The first time a word is played, its US pronunciation is downloaded from Youdao Dictionary's online service and saved locally, so it plays offline afterwards. Without a connection or a recording, the system voice is used. When off, nothing is downloaded; only saved recordings play, and the system voice is used for the rest.",
          )}
        </p>
      </section>

      <section className="stat-box">
        <h3>{t("提醒", "Reminders")}</h3>
        <label className="setting">
          <input
            type="checkbox"
            checked={remindOn}
            onChange={(e) => {
              setRemindOn(e.target.checked);
              setRemindOnState(e.target.checked);
            }}
          />
          {t("有要复习的单词时弹系统通知", "Show a notification when cards are due")}
        </label>
        <label className="setting">
          <input
            type="checkbox"
            checked={trayOn}
            onChange={(e) => {
              const on = e.target.checked;
              setTrayOnState(on);
              setTrayOn(on).catch((err) => setMessage({ text: String(err), error: true }));
            }}
          />
          {t("关闭窗口后留在托盘", "Keep running in the tray when the window is closed")}
        </label>
        <label className="setting">
          <input
            type="checkbox"
            checked={autostart ?? false}
            disabled={autostart === null}
            onChange={(e) => {
              const on = e.target.checked;
              setAutostart(on)
                .then(() => setAutostartState(on))
                .catch((err) => setMessage({ text: String(err), error: true }));
            }}
          />
          {t("开机自动启动", "Start with Windows")}
        </label>
        <p className="muted small">
          {t(
            "软件开着的时候才能提醒：窗口不在前台时，每天第一次有要复习的卡提醒一次，复习完后又有卡到期再提醒一次。留在托盘时点窗口的 × 只是隐藏，单击托盘图标打开，右键菜单里退出。开机自动启动时，留在托盘就不弹窗口，否则窗口最小化。",
            "Reminders only work while the app is running: when the window is not in front, you get one notification the first time cards are due each day, and another if more cards become due after you finish. With the tray option, × only hides the window; click the tray icon to open it and use its right-click menu to quit. When started with Windows, the app stays in the tray, or starts minimized if the tray option is off.",
          )}
        </p>
      </section>

      <section className="settings-transfer">
        {message && <p className={message.error ? "msg error" : "msg"}>{message.text}</p>}
        <Transfer onImported={onChanged} onMessage={setMessage} />
      </section>
    </div>
  );
}
