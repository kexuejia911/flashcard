import { useEffect, useState } from "react";
import { CalendarCheck, Flame, LucideIcon, Repeat, Sparkles, Target } from "lucide-react";
import { Stats, getNewLimit, reviewStats } from "./api";
import { plural, t, trError } from "./i18n";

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
  // 进度条从「已掌握」到「没学过」由深到浅，最后是已暂停（斜纹）
  const parts = [
    { key: "mastered", label: t("已掌握", "Mastered"), n: s.mastered },
    { key: "young", label: t("巩固中", "Young"), n: s.young },
    { key: "learning", label: t("学习中", "Learning"), n: s.learning },
    { key: "fresh", label: t("未学习", "New"), n: s.newWords },
    { key: "suspended", label: t("已暂停", "Suspended"), n: s.suspended },
  ].filter((x) => x.key !== "suspended" || x.n > 0);

  return (
    <div className="stats">
      <section className="stat-tiles">
        <Tile icon={Repeat} label={t("今日复习", "Reviews today")} value={s.todayReviews} unit={t("次", "")} />
        <Tile
          icon={Sparkles}
          label={t("今日新学", "New today")}
          value={s.todayNew}
          unit={t(`/ ${getNewLimit()} 张`, `/ ${getNewLimit()}`)}
        />
        <Tile
          icon={Target}
          label={t("今日记忆率", "Recall today")}
          value={accuracy === null ? "—" : accuracy}
          unit={accuracy === null ? "" : "%"}
        />
        <Tile
          icon={Flame}
          label={t("连续复习", "Streak")}
          value={s.streak}
          unit={t("天", s.streak === 1 ? "day" : "days")}
        />
      </section>

      <section className="stat-box progress-box">
        <div className="box-head">
          <h3>{t("学习进度", "Progress")}</h3>
          <span className="muted">
            {t(`共 ${s.total} 个单词 · 累计复习 ${s.totalReviews} 次`, `${plural(s.total, "word")} · ${plural(s.totalReviews, "review")} total`)}
          </span>
        </div>
        <div className="stack">
          {parts.map(
            (x) =>
              x.n > 0 && (
                <div key={x.key} className={`seg ${x.key}`} style={{ width: pct(x.n) }} title={`${x.label} ${x.n}`} />
              ),
          )}
        </div>
        <ul className="legend">
          {parts.map((x) => (
            <li key={x.key}>
              <i className={x.key} />
              <span>{x.label}</span>
              <b>{x.n}</b>
            </li>
          ))}
        </ul>
        <p className="muted small">
          {t(
            "仅统计设置中已启用的复习方式。学习中：处于当日短期学习或重学阶段；巩固中：已进入按天间隔复习阶段；已掌握：所有已启用方式均已学习，且复习间隔均达到 21 天及以上。",
            "Counts only review methods enabled in Settings. Learning: in same-day learning or relearning steps. Young: scheduled in daily intervals. Mastered: all enabled methods learned with intervals of 21 days or more.",
          )}
        </p>
      </section>

      <section className="stat-box history-box">
        <div className="box-head">
          <h3>{t("近 30 天复习次数", "Reviews in the last 30 days")}</h3>
        </div>
        <div className="chart">
          <span className="chart-max">{histMax}</span>
          <div className="bars">
            {s.history.map((n, i) => {
              const d = dayFromToday(i - 29);
              return (
                <div
                  key={i}
                  className={i === 29 ? "bar-col today" : "bar-col"}
                  data-tip={t(`${md(d)}：${n} 次`, `${md(d)}: ${n}`)}
                >
                  <div className="bar" style={{ height: `${(n / histMax) * 100}%` }} />
                </div>
              );
            })}
          </div>
        </div>
        <div className="bar-axis">
          <span>{md(dayFromToday(-29))}</span>
          <span>{md(dayFromToday(-15))}</span>
          <span>{t("今天", "Today")}</span>
        </div>
      </section>

      <section className="stat-box forecast-box">
        <div className="box-head">
          <h3>{t("未来 7 天待复习卡片", "Cards due in the next 7 days")}</h3>
        </div>
        <div className="bars short">
          {s.forecast.map((n, i) => (
            <div key={i} className="bar-col" data-tip={t(`${n} 张`, plural(n, "card"))}>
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
          <CalendarCheck size={13} />
          {t("不含新词；今日数量包含已逾期未复习的卡片。", "Excludes new words. Today includes overdue cards.")}
        </p>
      </section>
    </div>
  );
}

export function Tile({ icon: Icon, label, value, unit }: { icon: LucideIcon; label: string; value: number | string; unit: string }) {
  return (
    <div className="tile">
      <div className="tile-label">
        <Icon size={15} />
        {label}
      </div>
      <div className="tile-value">
        {value}
        <span className="tile-unit">{unit}</span>
      </div>
    </div>
  );
}
