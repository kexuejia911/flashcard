import { CSSProperties, ReactNode, useEffect, useMemo, useState } from "react";
import {
  Award,
  CalendarDays,
  CalendarRange,
  Clock,
  Flame,
  Gem,
  GraduationCap,
  Lock,
  LucideIcon,
  Moon,
  Repeat,
  RotateCcw,
  Sprout,
  Sunrise,
  Swords,
  Target,
  TriangleAlert,
  Trophy,
  Volume2,
  Zap,
  LibraryBig,
} from "lucide-react";
import {
  Achievement,
  Mastery,
  Word,
  YearSummary,
  achievements as loadAchievements,
  listWords,
  masteryList,
  playWord,
  summaryYears,
  wordStatus,
  yearSummary,
} from "./api";
import { EmptyArt } from "./Art";
import { getLang, plural, t, trError } from "./i18n";
import { Segmented } from "./MeaningSwitch";
import { Tile } from "./Stats";
import { getBest } from "./survival";

type View = "wall" | "year" | "badges";

const DAY = 86_400;

/** 日期：2026年3月5日 / Mar 5, 2026 */
function fmtDate(secs: number): string {
  const d = new Date(secs * 1000);
  return getLang() === "en"
    ? d.toLocaleDateString("en-US", { year: "numeric", month: "short", day: "numeric" })
    : `${d.getFullYear()}年${d.getMonth() + 1}月${d.getDate()}日`;
}

/** 短日期：3月5日 / Mar 5 */
function fmtMonthDay(secs: number): string {
  const d = new Date(secs * 1000);
  return getLang() === "en"
    ? d.toLocaleDateString("en-US", { month: "short", day: "numeric" })
    : `${d.getMonth() + 1}月${d.getDate()}日`;
}

/** 徽章下的短日期：2026.3.5 */
function fmtShort(secs: number): string {
  const d = new Date(secs * 1000);
  return `${d.getFullYear()}.${d.getMonth() + 1}.${d.getDate()}`;
}

const MONTHS_EN = "Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec".split(" ");

/** 从第一次复习到掌握用了几天（不足一天算 1 天）；没有复习记录为 null */
const daysTaken = (m: Mastery) =>
  m.firstReview === null ? null : Math.max(1, Math.ceil((m.masteredAt - m.firstReview) / DAY));

/** 成就页：掌握墙、年度总结、成就徽章 */
export default function AchievementsPage() {
  const [view, setView] = useState<View>("wall");
  const [words, setWords] = useState<Map<number, Word> | null>(null);
  const [mastery, setMastery] = useState<Mastery[]>([]);
  const [badges, setBadges] = useState<Achievement[]>([]);
  const [years, setYears] = useState<number[]>([]);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    Promise.all([listWords(), masteryList(), loadAchievements(), summaryYears()])
      .then(([ws, ms, as, ys]) => {
        setWords(new Map(ws.map((w) => [w.id, w])));
        setMastery(ms);
        setBadges(as);
        setYears(ys);
      })
      .catch((e) => setError(trError(e)));
  }, []);

  if (!words) return <p className="empty">{error ?? t("加载中…", "Loading…")}</p>;

  return (
    <div className="achieve">
      <div className="achieve-bar">
        <Segmented<View>
          value={view}
          onChange={setView}
          options={[
            { value: "wall", label: t("掌握墙", "Mastery wall") },
            { value: "year", label: t("年度总结", "Year in review") },
            { value: "badges", label: t("成就徽章", "Badges") },
          ]}
        />
      </div>
      {view === "wall" && <Wall mastery={mastery} words={words} />}
      {view === "year" && <Year years={years} words={words} />}
      {view === "badges" && <Badges list={badges} />}
    </div>
  );
}

// ---------- 掌握墙 ----------

type WallSort = "recent" | "oldest" | "longest" | "hardest";

function Wall({ mastery, words }: { mastery: Mastery[]; words: Map<number, Word> }) {
  const [sort, setSort] = useState<WallSort>("recent");
  // 第几个掌握的（按掌握时间从早到晚编号）
  const rank = useMemo(() => {
    const m = new Map<number, number>();
    [...mastery].reverse().forEach((x, i) => m.set(x.wordId, i + 1));
    return m;
  }, [mastery]);
  const items = useMemo(() => {
    const list = mastery.filter((m) => words.has(m.wordId));
    const by = {
      recent: () => 0,
      oldest: (a: Mastery, b: Mastery) => a.masteredAt - b.masteredAt,
      longest: (a: Mastery, b: Mastery) => (daysTaken(b) ?? 0) - (daysTaken(a) ?? 0),
      hardest: (a: Mastery, b: Mastery) => b.again - a.again || b.reviews - a.reviews,
    }[sort];
    return sort === "recent" ? list : [...list].sort(by);
  }, [mastery, words, sort]);

  if (mastery.length === 0) {
    return (
      <div className="empty-state">
        <EmptyArt />
        <p>
          {t(
            "还没有掌握的单词。当一个单词所有已启用的复习方式间隔都达到 21 天，就算真正记住了，会自动收进这面墙，并记下用了多久、复习了几次。",
            "No mastered words yet. Once every enabled review method of a word reaches an interval of 21 days, it's truly learned — it lands on this wall with how long it took and how many reviews it needed.",
          )}
        </p>
      </div>
    );
  }

  const timed = mastery.map(daysTaken).filter((d): d is number => d !== null);
  const avgDays = timed.length ? Math.round(timed.reduce((a, b) => a + b, 0) / timed.length) : null;
  const avgReviews = Math.round((mastery.reduce((a, m) => a + m.reviews, 0) / mastery.length) * 10) / 10;

  return (
    <>
      <section className="stat-tiles wall-tiles">
        <Tile icon={Trophy} label={t("已掌握", "Mastered")} value={mastery.length} unit={t("个单词", mastery.length === 1 ? "word" : "words")} />
        <Tile icon={CalendarRange} label={t("平均用时", "Avg. time")} value={avgDays ?? "—"} unit={avgDays === null ? "" : t("天", "days")} />
        <Tile icon={Repeat} label={t("平均复习", "Avg. reviews")} value={avgReviews} unit={t("次", "")} />
      </section>

      <div className="wall-bar">
        <span className="muted">
          {t("单词掌握后永久留在墙上，之后即使遗忘也不会移除。", "Words stay on the wall once mastered, even if forgotten later.")}
        </span>
        <Segmented<WallSort>
          value={sort}
          onChange={setSort}
          options={[
            { value: "recent", label: t("最近", "Recent") },
            { value: "oldest", label: t("最早", "Oldest") },
            { value: "longest", label: t("用时最长", "Longest") },
            { value: "hardest", label: t("最难", "Hardest") },
          ]}
        />
      </div>

      <ul className="wall">
        {items.map((m) => {
          const w = words.get(m.wordId)!;
          const days = daysTaken(m);
          const lapsed = wordStatus(w) !== "mastered";
          return (
            <li key={m.wordId} className="trophy-card">
              <div className="trophy-top">
                <span className="trophy-no">No.{rank.get(m.wordId)}</span>
                <span className="trophy-date" title={t("掌握日期", "Mastered on")}>
                  {fmtDate(m.masteredAt)}
                </span>
              </div>
              <div className="trophy-head">
                <span className="trophy-word" lang="en">
                  {w.word}
                </span>
                <button className="icon-btn mini" title={t("播放发音", "Play audio")} onClick={() => playWord(w)}>
                  <Volume2 size={15} />
                </button>
              </div>
              {w.phonetic && <div className="phonetic">/{w.phonetic}/</div>}
              <div className="trophy-meaning">{w.meaning.split("\n")[0]}</div>
              <div className="trophy-foot">
                {days !== null && (
                  <span>
                    <CalendarRange size={13} />
                    {t(`用时 ${days} 天`, `${plural(days, "day")}`)}
                  </span>
                )}
                <span>
                  <Repeat size={13} />
                  {t(`复习 ${m.reviews} 次`, plural(m.reviews, "review"))}
                </span>
                {m.again > 0 && (
                  <span className="again">
                    <RotateCcw size={13} />
                    {t(`答错 ${m.again} 次`, `${m.again} missed`)}
                  </span>
                )}
              </div>
              {lapsed && (
                <span
                  className="tag"
                  title={t(
                    "掌握后又遗忘或新增了复习方式，目前不在「已掌握」状态",
                    "Forgotten or new review methods added since; not currently mastered",
                  )}
                >
                  {t("巩固中", "Refreshing")}
                </span>
              )}
            </li>
          );
        })}
      </ul>
    </>
  );
}

// ---------- 年度总结 ----------

/** 一天里的时段 */
function periodOf(hour: number): string {
  if (hour < 5) return t("凌晨", "late at night");
  if (hour < 8) return t("清晨", "early in the morning");
  if (hour < 11) return t("上午", "in the morning");
  if (hour < 13) return t("中午", "around noon");
  if (hour < 17) return t("下午", "in the afternoon");
  if (hour < 19) return t("傍晚", "in the early evening");
  if (hour < 23) return t("晚上", "in the evening");
  return t("深夜", "late at night");
}

function Year({ years, words }: { years: number[]; words: Map<number, Word> }) {
  const [year, setYear] = useState<number | null>(years[0] ?? null);
  const [s, setS] = useState<YearSummary | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (year === null) return;
    setS(null);
    yearSummary(year).then(setS, (e) => setError(trError(e)));
  }, [year]);

  if (year === null) {
    return (
      <div className="empty-state">
        <EmptyArt />
        <p>{t("还没有复习记录。开始复习后，这里会生成你的年度总结。", "No reviews yet. Your year in review will appear here once you start reviewing.")}</p>
      </div>
    );
  }
  if (!s) return <p className="empty">{error ?? t("加载中…", "Loading…")}</p>;

  const recall = s.reviews ? Math.round(((s.reviews - s.again) / s.reviews) * 100) : null;
  const monthMax = Math.max(1, ...s.monthlyReviews);
  const peakHour = s.reviews ? s.hours.indexOf(Math.max(...s.hours)) : null;
  const hardest = s.hardest.filter((h) => words.has(h.wordId));

  return (
    <div className="year">
      <section className="year-hero">
        {years.length > 1 ? (
          <select className="year-select" value={year} onChange={(e) => setYear(Number(e.target.value))}>
            {years.map((y) => (
              <option key={y} value={y}>
                {y}
              </option>
            ))}
          </select>
        ) : (
          <span className="year-select static">{year}</span>
        )}
        <p>
          {s.reviews > 0
            ? t(
                `这一年，你在 ${s.days} 天里复习了 ${s.reviews} 次，新学 ${s.newWords} 个单词，真正记住了 ${s.mastered} 个。`,
                `This year you reviewed ${plural(s.reviews, "time")} over ${plural(s.days, "day")}, started ${plural(s.newWords, "new word")} and truly learned ${s.mastered}.`,
              )
            : t("这一年还没有复习记录。", "No reviews this year.")}
        </p>
      </section>

      <section className="stat-tiles year-tiles">
        <Tile icon={Repeat} label={t("复习次数", "Reviews")} value={s.reviews} unit={t("次", "")} />
        <Tile icon={CalendarDays} label={t("复习天数", "Days")} value={s.days} unit={t("天", "")} />
        <Tile icon={Flame} label={t("最长连续", "Longest streak")} value={s.longestStreak} unit={t("天", "days")} />
        <Tile icon={Sprout} label={t("新学单词", "New words")} value={s.newWords} unit={t("个", "")} />
        <Tile icon={Trophy} label={t("掌握单词", "Mastered")} value={s.mastered} unit={t("个", "")} />
        <Tile icon={Target} label={t("记忆率", "Recall")} value={recall ?? "—"} unit={recall === null ? "" : "%"} />
      </section>

      <section className="stat-box">
        <div className="box-head">
          <h3>{t("每月复习次数", "Reviews by month")}</h3>
          <span className="muted">{t("柱上数字为当月掌握的单词数", "Numbers above bars: words mastered that month")}</span>
        </div>
        <div className="bars short year-bars">
          {s.monthlyReviews.map((n, i) => (
            <div
              key={i}
              className="bar-col"
              data-tip={t(
                `${i + 1}月：复习 ${n} 次，掌握 ${s.monthlyMastered[i]} 个`,
                `${MONTHS_EN[i]}: ${plural(n, "review")}, ${s.monthlyMastered[i]} mastered`,
              )}
            >
              <span className="bar-num">{s.monthlyMastered[i] || ""}</span>
              <div className="bar" style={{ height: `${(n / monthMax) * 100}%` }} />
            </div>
          ))}
        </div>
        <div className="bar-axis even">
          {s.monthlyReviews.map((_, i) => (
            <span key={i}>{getLang() === "en" ? MONTHS_EN[i].slice(0, 1) : i + 1}</span>
          ))}
        </div>
      </section>

      {s.reviews > 0 && (
        <section className="stat-box">
          <div className="box-head">
            <h3>{t("年度高光", "Highlights")}</h3>
          </div>
          <ul className="highlights">
            {s.bestDay && (
              <Highlight icon={Zap}>
                {t(
                  `最拼的一天是 ${fmtMonthDay(s.bestDay.dayStart)}，复习了 ${s.bestDay.count} 次`,
                  `Your busiest day was ${fmtMonthDay(s.bestDay.dayStart)} with ${plural(s.bestDay.count, "review")}`,
                )}
              </Highlight>
            )}
            {peakHour !== null && (
              <Highlight icon={Clock}>
                {t(
                  `你最常在${periodOf(peakHour)}复习（${peakHour} 点前后）`,
                  `You review most often ${periodOf(peakHour)} (around ${peakHour}:00)`,
                )}
              </Highlight>
            )}
            {s.longestStreak > 1 && (
              <Highlight icon={Flame}>
                {t(`最长连续复习 ${s.longestStreak} 天`, `Longest streak: ${s.longestStreak} days in a row`)}
              </Highlight>
            )}
            {hardest.length > 0 && (
              <Highlight icon={TriangleAlert}>
                {t("最难缠的单词：", "Toughest words: ")}
                {hardest.map((h, i) => (
                  <span key={h.wordId}>
                    {i > 0 && t("、", ", ")}
                    <b lang="en" className="en">
                      {words.get(h.wordId)!.word}
                    </b>
                    {t(`（答错 ${h.count} 次）`, ` (${h.count}× missed)`)}
                  </span>
                ))}
              </Highlight>
            )}
            {s.firstReview !== null && (
              <Highlight icon={Sprout}>
                {t(`你和 Flashcard 相识于 ${fmtDate(s.firstReview)}`, `Your first review was on ${fmtDate(s.firstReview)}`)}
              </Highlight>
            )}
          </ul>
        </section>
      )}
    </div>
  );
}

function Highlight({ icon: Icon, children }: { icon: LucideIcon; children: ReactNode }) {
  return (
    <li>
      <span className="hl-icon">
        <Icon size={16} />
      </span>
      <span>{children}</span>
    </li>
  );
}

// ---------- 成就徽章 ----------

/** 生存挑战得分达到多少 */
const CHALLENGE_TIERS = [10, 30, 100];

type Family = { icon: LucideIcon; name: () => string; desc: (n: number) => string };

/** 成就系列（显示顺序）。数字门槛在 Rust 的 achieve.rs 里 */
const FAMILIES: Record<string, Family> = {
  mastered: {
    icon: GraduationCap,
    name: () => t("学有所成", "Mastery"),
    desc: (n) => t(`掌握 ${n} 个单词`, `Master ${plural(n, "word")}`),
  },
  reviews: {
    icon: Repeat,
    name: () => t("勤学苦练", "Dedication"),
    desc: (n) => t(`累计复习 ${n} 次`, `Review ${plural(n, "time")} in total`),
  },
  learned: {
    icon: Sprout,
    name: () => t("开卷有益", "Explorer"),
    desc: (n) => t(`开始学习 ${n} 个单词`, `Start learning ${plural(n, "word")}`),
  },
  streak: {
    icon: Flame,
    name: () => t("持之以恒", "Streak"),
    desc: (n) => t(`连续复习 ${n} 天`, `Review ${n} days in a row`),
  },
  daily: {
    icon: Zap,
    name: () => t("一日千里", "Marathon"),
    desc: (n) => t(`一天内复习 ${n} 次`, `Review ${plural(n, "time")} in one day`),
  },
  flawless: {
    icon: Gem,
    name: () => t("过目不忘", "Flawless"),
    desc: (n) => t(`一次没答错就掌握 ${n} 个单词`, `Master ${plural(n, "word")} without a single miss`),
  },
  comeback: {
    icon: RotateCcw,
    name: () => t("知耻后勇", "Comeback"),
    desc: () => t("答错 5 次以上后，仍然掌握了这个单词", "Master a word after missing it 5+ times"),
  },
  book: {
    icon: LibraryBig,
    name: () => t("整本拿下", "Completionist"),
    desc: (n) =>
      t(
        `掌握 ${n} 个单词本里的全部单词（每本至少 10 词）`,
        `Master every word in ${plural(n, "word list")} (10+ words each)`,
      ),
  },
  challenge: {
    icon: Swords,
    name: () => t("挑战达人", "Challenger"),
    desc: (n) => t(`生存挑战得分达到 ${n}`, `Score ${n} in a survival challenge`),
  },
  night: {
    icon: Moon,
    name: () => t("夜猫子", "Night owl"),
    desc: () => t("在凌晨 0–5 点复习", "Review between midnight and 5 a.m."),
  },
  early: {
    icon: Sunrise,
    name: () => t("早起鸟", "Early bird"),
    desc: () => t("在早上 5–7 点复习", "Review between 5 and 7 a.m."),
  },
};

const isUnlocked = (a: Achievement) => a.unlockedAt !== null || (a.id === "challenge" && a.progress >= a.target);

function Badges({ list }: { list: Achievement[] }) {
  const best = getBest().score;
  const all: Achievement[] = [
    ...list,
    ...CHALLENGE_TIERS.map((target) => ({ id: "challenge", target, progress: Math.min(best, target), unlockedAt: null })),
  ];
  const unlocked = all.filter(isUnlocked).length;

  return (
    <>
      <section className="badge-summary">
        <Award size={22} />
        <span>
          {t("已解锁", "Unlocked")} <b>{unlocked}</b> / {all.length}
        </span>
        <div className="progress-track" aria-hidden="true">
          <div style={{ width: `${(unlocked / all.length) * 100}%` }} />
        </div>
      </section>
      <div className="badge-families">
        {Object.entries(FAMILIES).map(([id, f]) => {
          const tiers = all.filter((a) => a.id === id);
          if (tiers.length < 2) return null;
          const next = tiers.find((a) => !isUnlocked(a));
          return (
            <section key={id} className="badge-family">
              <div className="family-head">
                <h3>{f.name()}</h3>
                <span className="muted">{next ? f.desc(next.target) : t("已全部解锁", "All unlocked")}</span>
              </div>
              <ul className="medals">
                {tiers.map((a, i) => (
                  <Medal key={a.target} a={a} f={f} tier={Math.min(i + 1, 5)} label={<b className="medal-target">{a.target}</b>} />
                ))}
              </ul>
            </section>
          );
        })}
        {/* 只有一档的成就合成一组「特别成就」，名字写在徽章下面 */}
        <section className="badge-family">
          <div className="family-head">
            <h3>{t("特别成就", "Special")}</h3>
          </div>
          <ul className="medals">
            {Object.entries(FAMILIES).map(([id, f]) => {
              const tiers = all.filter((a) => a.id === id);
              if (tiers.length !== 1) return null;
              return <Medal key={id} a={tiers[0]} f={f} tier={3} label={<b className="medal-name">{f.name()}</b>} />;
            })}
          </ul>
        </section>
      </div>
    </>
  );
}

/** 一枚徽章：解锁了显示图标和日期，没解锁显示锁、进度和进度条；鼠标移上去看说明 */
function Medal({ a, f, tier, label }: { a: Achievement; f: Family; tier: number; label: ReactNode }) {
  const on = isUnlocked(a);
  const Icon = f.icon;
  return (
    <li
      className={on ? `medal on tier-${tier}` : "medal"}
      title={f.desc(a.target) + (a.unlockedAt !== null ? ` · ${fmtDate(a.unlockedAt)}` : "")}
      style={{ "--p": `${(a.progress / a.target) * 100}%` } as CSSProperties}
    >
      <span className="medal-disc">{on ? <Icon size={22} /> : <Lock size={18} />}</span>
      {label}
      <small>
        {on ? (a.unlockedAt !== null ? fmtShort(a.unlockedAt) : t("已解锁", "Unlocked")) : `${a.progress} / ${a.target}`}
      </small>
      {!on && <span className="medal-progress" />}
    </li>
  );
}
