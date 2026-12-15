import { useState } from "react";
import { getAutoPlay, getNewLimit, getOnlineAudio, setAutoPlay, setNewLimit, setOnlineAudio } from "./api";
import { Lang, getLang, t } from "./i18n";
import { Segmented, useMeaningLang } from "./MeaningSwitch";
import Transfer from "./Transfer";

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
  const [message, setMessage] = useState<{ text: string; error?: boolean } | null>(null);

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
        <h3>{t("复习", "Review")}</h3>
        <label className="setting">
          {t("每天最多学", "Learn at most")}
          <input type="number" min={0} max={9999} value={limit} onChange={(e) => changeLimit(e.target.value)} />
          {t("个新词", "new words a day")}
        </label>
        <p className="muted small">
          {t(
            "到期的旧词不受限制，总会全部出现。一次导入很多单词时，新词会按添加顺序每天放出一批。",
            "Due words are not limited and always show up. After a big import, new words are released a batch a day in the order they were added.",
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

      <section className="settings-transfer">
        {message && <p className={message.error ? "msg error" : "msg"}>{message.text}</p>}
        <Transfer onImported={onChanged} onMessage={setMessage} />
      </section>
    </div>
  );
}
