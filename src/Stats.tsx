import { useEffect, useState } from "react";
import { Stats, getNewLimit, reviewStats } from "./api";
import { t, trError } from "./i18n";

const weekday = (d: Date) =>
  t("周日 周一 周二 周三 周四 周五 周六", "Sun Mon Tue Wed Thu Fri Sat").split(" ")[d.getDay()];

/** 今天往后（正数）或往前（负数）第 n 天的日期 */
function dayFromToday(n: number): Date {
  const d = new Date();
  d.setDate(d.getDate() + n);
  return d;
}

const md = (d: Date) => `${d.getMonth() + 1}/${d.getDate()}`;

export default function StatsPage() {
  const [stats, setStats] = useState<Stats | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    reviewStats().then(setStats, (e) => setError(trError(e)));
  }, []);


  if (!stats) return <p className="empty">{error ?? t("加载中…", "Loading…")}</p>;

  const s = stats;
  const accuracy = s.todayReviews ? Math.round(((s.todayReviews - s.todayAgain) / s.todayReviews) * 100) : null;
  const histMax = Math.max(1, ...s.history);
  const foreMax = Math.max(1, ...s.forecast);
  const pct = (n: number) => (s.total ? `${(n / s.total) * 100}%` : "0");

  return (
    <div className="stats">
      <section className="stat-tiles">
        <Tile label={t("今天复习", "Reviews today")} value={s.todayReviews} unit={t("次", "")} />
        <Tile label={t("今天新学", "New today")} value={s.todayNew} unit={t(`/ ${getNewLimit()} 张`, `/ ${getNewLimit()}`)} />
        <Tile
          label={t("今天记住率", "Recall today")}
          value={accuracy === null ? "—" : accuracy}
          unit={accuracy === null ? "" : "%"}
        />
        <Tile label={t("连续复习", "Streak")} value={s.streak} unit={t("天", s.streak === 1 ? "day" : "days")} />
      </section>

      <section className="stat-box progress-box">
        <h3>{t("单词进度", "Progress")}</h3>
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
            {t("已掌握", "Mastered")} {s.mastered}
          </span>
          <span>
            <i className="young" />
            {t("巩固中", "Young")} {s.young}
          </span>
          <span>
            <i className="learning" />
            {t("学习中", "Learning")} {s.learning}
          </span>
          <span>
            <i className="fresh" />
            {t("没学过", "New")} {s.newWords}
          </span>
          {s.suspended > 0 && (
            <span>
              <i className="suspended" />
              {t("已暂停", "Suspended")} {s.suspended}
            </span>
          )}
          <span className="muted">
            {t(`共 ${s.total} 个 · 累计复习 ${s.totalReviews} 次`, `${s.total} words · ${s.totalReviews} reviews in total`)}
          </span>
        </div>
        <p className="muted small">
          {t(
            "只看设置里选了的复习方式。学习中：有卡刚学或刚忘，当天还要再练几遍；巩固中：已按天安排复习；已掌握：每种方式都学过，复习间隔都达到 21 天。",
            "Counts only the review methods chosen in Settings. Learning: a card was just learned or forgotten and is practiced again today. Young: scheduled in days. Mastered: every method learned, all intervals 21 days or more.",
          )}
        </p>
      </section>

      <section className="stat-box history-box">
        <h3>{t("最近 30 天复习次数", "Reviews in the last 30 days")}</h3>
        <div className="bars">
          {s.history.map((n, i) => {
            const d = dayFromToday(i - 29);
            return (
              <div key={i} className="bar-col" title={t(`${md(d)}：${n} 次`, `${md(d)}: ${n}`)}>
                <div className="bar" style={{ height: `${(n / histMax) * 100}%` }} />
              </div>
            );
          })}
        </div>
        <div className="bar-axis">
          <span>{md(dayFromToday(-29))}</span>
          <span>{md(dayFromToday(-15))}</span>
          <span>{t("今天", "Today")}</span>
        </div>
      </section>

      <section className="stat-box forecast-box">
        <h3>{t("未来 7 天要复习的卡片", "Cards due in the next 7 days")}</h3>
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
            <span key={i}>
              {i === 0 ? t("今天", "Today") : i === 1 ? t("明天", "Tmrw") : weekday(dayFromToday(i))}
            </span>
          ))}
        </div>
        <p className="muted small">
          {t("不含新词。今天的数字包括之前没复习完的。", "New words not included. Today includes overdue words.")}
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
