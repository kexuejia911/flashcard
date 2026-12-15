// 标志、插画和图标映射。视觉母题是索引卡：白卡纸、顶上一条红线、圆珠笔蓝、荧光笔黄
import { BookOpenText, Headphones, Languages, LucideIcon, PenLine } from "lucide-react";
import { CardKind } from "./api";

/** 软件标志：两张叠着的索引卡，前面那张有红色标题线和荧光笔划过的一行。
 *  和 src-tauri/icons/icon.svg（程序图标）是同一个图形 */
export function Logo({ size = 32 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 32 32" aria-hidden="true">
      <rect x="3.5" y="6" width="21" height="15" rx="2.2" transform="rotate(-11 14 13.5)" fill="#2c4bc4" />
      <g transform="rotate(5 18 18.5)">
        <rect x="7.5" y="11" width="21" height="15" rx="2.2" fill="#fff" stroke="#1b2236" strokeOpacity="0.14" strokeWidth="0.6" />
        <path d="M9.8 14.6h16.4" stroke="#d9434e" strokeWidth="1.3" strokeLinecap="round" />
        <rect x="9.8" y="17.2" width="11" height="3.2" rx="1" fill="#ffd43b" />
        <path d="M9.8 22.9h13.5" stroke="#a9bce6" strokeWidth="1.2" strokeLinecap="round" />
      </g>
    </svg>
  );
}

/** 复习完了：一叠理好的卡片，盖了个勾 */
export function DoneArt() {
  return (
    <svg className="art" viewBox="0 0 160 120" aria-hidden="true">
      <ellipse cx="80" cy="108" rx="56" ry="5" className="art-shadow" />
      <rect x="28" y="50" width="106" height="52" rx="5" className="art-card art-card-back" />
      <rect x="25" y="42" width="108" height="54" rx="5" transform="rotate(-3 79 69)" className="art-card art-card-mid" />
      <g transform="rotate(2 80 58)">
        <rect x="22" y="26" width="112" height="64" rx="5" className="art-card" />
        <path d="M30 38h96" className="art-red" />
        <path d="M30 53h58M30 65h42M30 77h50" className="art-ink" />
      </g>
      <circle cx="120" cy="30" r="17" className="art-stamp" />
      <path d="M112.5 30.5l5.5 5.5 10-11" className="art-check" />
    </svg>
  );
}

/** 还没有单词：一张空白卡片，等着写第一个词 */
export function EmptyArt() {
  return (
    <svg className="art" viewBox="0 0 160 120" aria-hidden="true">
      <ellipse cx="80" cy="106" rx="52" ry="5" className="art-shadow" />
      <rect x="30" y="40" width="100" height="60" rx="5" transform="rotate(-4 80 70)" className="art-card art-card-back" />
      <g transform="rotate(3 80 62)">
        <rect x="30" y="30" width="100" height="64" rx="5" className="art-card" />
        <path d="M38 42h84" className="art-red" />
        <path d="M38 57h84M38 70h84M38 83h84" className="art-rule" />
      </g>
      <g transform="rotate(-28 112 58)">
        <rect x="70" y="54" width="54" height="8" rx="2" className="art-pen" />
        <path d="M124 54l10 4-10 4z" className="art-pen-tip" />
        <rect x="70" y="54" width="8" height="8" rx="2" className="art-pen-cap" />
      </g>
    </svg>
  );
}

/** 单词本的封面颜色：按 id 轮流取 6 种（变量在 App.css 里，深色模式另有一套） */
export const bookColor = (id: number) => `var(--book-${(((id - 1) % 6) + 6) % 6 + 1})`;

/** 每种复习方式的图标 */
export const KIND_ICONS: Record<CardKind, LucideIcon> = {
  0: BookOpenText,
  1: Languages,
  2: PenLine,
  3: Headphones,
};
