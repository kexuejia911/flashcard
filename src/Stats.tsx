import { useEffect, useState } from "react";
import { Stats, getNewLimit, getOnlineAudio, reviewStats, setNewLimit, setOnlineAudio } from "./api";

const WEEKDAYS = ["周日", "周一", "周二", "周三", "周四", "周五", "周六"];

/** 今天往后（正数）或往前（负数）第 n 天的日期 */
function dayFromToday(n: number): Date {
  const d = new Date();
  d.setDate(d.getDate() + n);
  return d;
}

const md = (d: Date) => `${d.getMonth() + 1}/${d.getDate()}`;

export default function StatsPage({ onChanged }: { onChanged: () => void }) {
  const [stats, setStats] = useState<Stats | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [limit, setLimit] = useState(() => String(getNewLimit()));
  const [onlineAudio, setOnlineAudioState] = useState(getOnlineAudio);

  useEffect(() => {
    reviewStats().then(setStats, (e) => setError(String(e)));
  }, []);

  function changeLimit(v: string) {
    setLimit(v);
    const n = Number(v);
    if (v.trim() !== "" && Number.isInteger(n) && n >= 0 && n <= 9999) {
      setNewLimit(n);
      onChanged();
    }
  }

  if (!stats) return <p className="empty">{error ?? "加载中…"}</p>;

  const s = stats;
  const accuracy = s.todayReviews ? Math.round(((s.todayReviews - s.todayAgain) / s.todayReviews) * 100) : null;
  const histMax = Math.max(1, ...s.history);
  const foreMax = Math.max(1, ...s.forecast);
  const pct = (n: number) => (s.total ? `${(n / s.total) * 100}%` : "0");

  return (
    <div className="stats">
      <section className="stat-tiles">
        <Tile label="今天复习" value={s.todayReviews} unit="次" />
        <Tile label="今天新学" value={s.todayNew} unit={`/ ${getNewLimit()} 个`} />
        <Tile label="今天记住率" value={accuracy === null ? "—" : accuracy} unit={accuracy === null ? "" : "%"} />
        <Tile label="连续复习" value={s.streak} unit="天" />
      </section>

      <section className="stat-box progress-box">
        <h3>单词进度</h3>
        <div className="stack">
          <div className="seg mastered" style={{ width: pct(s.mastered) }} />
          <div className="seg young" style={{ width: pct(s.young) }} />
          <div className="seg learning" style={{ width: pct(s.learning) }} />
          <div className="seg fresh" style={{ width: pct(s.newWords) }} />
          <div className="seg suspended" style={{ width: pct(s.suspended) }} />
        </div>
        <div className="legend">
          <span>
            <i className="mastered" />
            已掌握 {s.mastered}
          </span>
          <span>
            <i className="young" />
            巩固中 {s.young}
          </span>
          <span>
            <i className="learning" />
            学习中 {s.learning}
          </span>
          <span>
            <i className="fresh" />
            没学过 {s.newWords}
          </span>
          {s.suspended > 0 && (
            <span>
              <i className="suspended" />
              已暂停 {s.suspended}
            </span>
          )}
          <span className="muted">
            共 {s.total} 个 · 累计复习 {s.totalReviews} 次
          </span>
        </div>
        <p className="muted small">
          学习中：刚学或刚忘，当天还要再练几遍；巩固中：已按天安排复习；已掌握：复习间隔达到 21 天。
        </p>
      </section>

      <section className="stat-box history-box">
        <h3>最近 30 天复习次数</h3>
        <div className="bars">
          {s.history.map((n, i) => {
            const d = dayFromToday(i - 29);
            return (
              <div key={i} className="bar-col" title={`${md(d)}：${n} 次`}>
                <div className="bar" style={{ height: `${(n / histMax) * 100}%` }} />
              </div>
            );
          })}
        </div>
        <div className="bar-axis">
          <span>{md(dayFromToday(-29))}</span>
          <span>{md(dayFromToday(-15))}</span>
          <span>今天</span>
        </div>
      </section>

      <section className="stat-box forecast-box">
        <h3>未来 7 天要复习</h3>
        <div className="bars short">
          {s.forecast.map((n, i) => (
            <div key={i} className="bar-col">
              <span className="bar-num">{n || ""}</span>
              <div className="bar future" style={{ height: `${(n / foreMax) * 100}%` }} />
            </div>
          ))}
        </div>
        <div className="bar-axis even">
          {s.forecast.map((_, i) => (
            <span key={i}>{i === 0 ? "今天" : i === 1 ? "明天" : WEEKDAYS[dayFromToday(i).getDay()]}</span>
          ))}
        </div>
        <p className="muted small">不含新词。今天的数字包括之前没复习完的。</p>
      </section>

      <section className="stat-box settings-box">
        <h3>设置</h3>
        <label className="setting">
          每天最多学
          <input
            type="number"
            min={0}
            max={9999}
            value={limit}
            onChange={(e) => changeLimit(e.target.value)}
          />
          个新词
        </label>
        <p className="muted small">
          到期的旧词不受限制，总会全部出现。一次导入很多单词时，新词会按添加顺序每天放出一批。
        </p>
        <label className="setting">
          <input
            type="checkbox"
            checked={onlineAudio}
            onChange={(e) => {
              setOnlineAudio(e.target.checked);
              setOnlineAudioState(e.target.checked);
            }}
          />
          使用真人发音
        </label>
        <p className="muted small">
          某个词第一次播放时从有道词典的在线接口下载美音并存在本地，之后离线也能播放；没联网或没有真人发音时用系统语音。
          关掉后不再联网下载，只播放已经下载过的，其余用系统语音。
        </p>
      </section>
    </div>
  );
}

function Tile({ label, value, unit }: { label: string; value: number | string; unit: string }) {
  return (
    <div className="tile">
      <div className="tile-label">{label}</div>
      <div className="tile-value">
        {value}
        <span className="tile-unit">{unit}</span>
      </div>
    </div>
  );
}
