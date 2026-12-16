import { useCallback, useEffect, useState } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { Award, BookA, ChartColumn, GalleryVerticalEnd, LibraryBig, LucideIcon, Settings, Swords } from "lucide-react";
import AchievementsPage from "./Achievements";
import { maybeOptimize, reviewQueue, setReviewScope } from "./api";
import { Logo } from "./Art";
import BooksPage from "./Books";
import Challenge from "./Challenge";
import { Lang, getLang, setLang, t } from "./i18n";
import Review from "./Review";
import SettingsPage from "./Settings";
import StatsPage from "./Stats";
import { initWindow, onDueCount } from "./tray";
import WordList, { showBookInWordList } from "./WordList";
import "./App.css";

type Tab = "words" | "books" | "review" | "challenge" | "stats" | "achieve" | "settings";

type NavItem = { tab: Tab; icon: LucideIcon; label: () => string };

/** 左侧导航：六个页面在上，设置单独放在最下面 */
const NAV: NavItem[] = [
  { tab: "review", icon: GalleryVerticalEnd, label: () => t("复习", "Review") },
  { tab: "challenge", icon: Swords, label: () => t("挑战", "Challenge") },
  { tab: "words", icon: BookA, label: () => t("单词", "Words") },
  { tab: "books", icon: LibraryBig, label: () => t("单词本", "Lists") },
  { tab: "stats", icon: ChartColumn, label: () => t("统计", "Stats") },
  { tab: "achieve", icon: Award, label: () => t("成就", "Awards") },
];
const SETTINGS_NAV: NavItem = { tab: "settings", icon: Settings, label: () => t("设置", "Settings") };

/** 界面按 1100×820 设计；窗口更大（比如最大化）时整体等比放大，最多 1.6 倍 */
function useAutoZoom() {
  useEffect(() => {
    let zoom = 1;
    const fit = () => {
      // innerWidth 是缩放后的尺寸，乘回去得到窗口实际大小
      const w = window.innerWidth * zoom;
      const h = window.innerHeight * zoom;
      const raw = Math.min(Math.max(Math.min(w / 1100, h / 820), 1), 1.6);
      const next = Math.round(raw * 20) / 20;
      if (next !== zoom) {
        zoom = next;
        getCurrentWebview().setZoom(next).catch(() => {});
      }
    };
    fit();
    window.addEventListener("resize", fit);
    return () => window.removeEventListener("resize", fit);
  }, []);
}

function App() {
  // 打开软件先进复习页：每天来就是为了复习
  const [tab, setTab] = useState<Tab>("review");
  const [dueCount, setDueCount] = useState<number | null>(null);
  const [lang, setLangState] = useState<Lang>(getLang);
  // 复习开始了没有：开始后切到别的页再回来还在复习中，不用重新点开始
  const [reviewing, setReviewing] = useState(false);

  function changeLang(next: Lang) {
    setLang(next);
    setLangState(next);
  }
  useAutoZoom();

  const refreshCount = useCallback(() => {
    reviewQueue()
      .then((q) => {
        setDueCount(q.length);
        return onDueCount(q.length);
      })
      .catch(() => setDueCount(null));
  }, []);

  useEffect(refreshCount, [refreshCount, tab]);

  // 托盘、关窗口的行为；每分钟重算一次要复习的卡数（到期的卡变多了、过了零点），需要时弹提醒
  useEffect(() => {
    initWindow().catch((e) => console.error("初始化窗口失败", e));
    const timer = setInterval(refreshCount, 60_000);
    return () => clearInterval(timer);
  }, [refreshCount]);

  // 启动时和之后每 6 小时看一次要不要用复习记录优化 FSRS 参数（条件在 Rust 里判断，在后台算）
  useEffect(() => {
    const run = () => void maybeOptimize().catch((e) => console.error("优化 FSRS 参数失败", e));
    run();
    const timer = setInterval(run, 6 * 3600_000);
    return () => clearInterval(timer);
  }, []);

  const navButton = (item: NavItem) => {
    const Icon = item.icon;
    const count = item.tab === "review" ? (dueCount ?? 0) : 0;
    return (
      <button
        key={item.tab}
        className={tab === item.tab ? "nav active" : "nav"}
        aria-current={tab === item.tab ? "page" : undefined}
        // 点导航不抢焦点，复习页的快捷键（空格等）照常用
        onMouseDown={(e) => e.preventDefault()}
        onClick={() => setTab(item.tab)}
      >
        <span className="nav-icon">
          <Icon size={21} strokeWidth={1.8} />
          {count > 0 && <span className="badge">{count > 99 ? "99+" : count}</span>}
        </span>
        <span className="nav-label">{item.label()}</span>
      </button>
    );
  };

  return (
    <div className="shell">
      <nav className="rail">
        <div className="brand" title="Flashcard">
          <Logo size={34} />
        </div>
        {NAV.map(navButton)}
        <span className="rail-spacer" />
        {navButton(SETTINGS_NAV)}
      </nav>

      {/* 页面在这一层里滚动，左侧导航不动 */}
      <div className="content">
        {/* 换语言时用 key 让页面整个重建，模块里按语言算好的文案也跟着变 */}
        <main key={lang} className={`page page-${tab}`}>
          {tab === "words" && <WordList onChanged={refreshCount} />}
          {tab === "review" && (
            <Review
              onChanged={refreshCount}
              started={reviewing}
              onStart={() => setReviewing(true)}
              onEnd={() => setReviewing(false)}
              onGoWords={() => setTab("words")}
            />
          )}
          {tab === "books" && (
            <BooksPage
              onChanged={refreshCount}
              onOpen={(book) => {
                showBookInWordList(book);
                setTab("words");
              }}
              onReview={(book) => {
                // 从单词本开始复习：把复习范围设成这个单词本，直接开始
                setReviewScope(book);
                setReviewing(true);
                setTab("review");
              }}
            />
          )}
          {tab === "challenge" && <Challenge onGoReview={() => setTab("review")} />}
          {tab === "stats" && <StatsPage />}
          {tab === "achieve" && <AchievementsPage />}
          {tab === "settings" && <SettingsPage onChanged={refreshCount} onLangChange={changeLang} />}
        </main>
      </div>
    </div>
  );
}

export default App;
