/** 界面语言（中文 / English）。文案直接写成 t("中文", "English")，不另建词条表。 */

export type Lang = "zh" | "en";

const UI_LANG_KEY = "ui.lang";

let lang: Lang = localStorage.getItem(UI_LANG_KEY) === "en" ? "en" : "zh";
document.documentElement.lang = lang === "en" ? "en" : "zh-CN";

export const getLang = () => lang;

/** 切换界面语言；调用方负责重新渲染（App 用 key 让整个界面重建） */
export function setLang(l: Lang) {
  lang = l;
  localStorage.setItem(UI_LANG_KEY, l);
  document.documentElement.lang = l === "en" ? "en" : "zh-CN";
}

/** 按当前界面语言二选一 */
export const t = (zh: string, en: string) => (lang === "en" ? en : zh);

/** 英文复数：n 个 word / words */
export const plural = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

/** Rust 侧返回的错误是中文的，英文界面下把常见的翻译一下；认不出的原样显示 */
export function trError(e: unknown): string {
  const msg = String(e);
  if (lang === "zh") return msg;
  const notInDict = msg.match(/^词库中未找到「(.+?)」(?:，你可能想输入：(.+))?$/);
  if (notInDict) {
    const [, word, sugg] = notInDict;
    return `"${word}" is not in the dictionary` + (sugg ? `. Did you mean: ${sugg.split("、").join(", ")}?` : "");
  }
  const dupBook = msg.match(/^单词本「(.+?)」已存在$/);
  if (dupBook) return `A word list named "${dupBook[1]}" already exists`;
  const exact: Record<string, string> = {
    单词不能为空: "Word cannot be empty",
    该单词已存在: "This word already exists",
    该单词不存在: "Word not found",
    单词本名称不能为空: "Word list name cannot be empty",
    单词本不存在: "Word list not found",
    没有可撤销的评分记录: "Nothing to undo",
    文件中未找到有效单词: "No valid words found in the file",
    数据库已锁定: "Database is locked",
    "JSON 中缺少 words 字段，不是有效的本软件备份文件": "Missing words field; not a valid backup file from this app",
  };
  if (exact[msg]) return exact[msg];
  const prefixes: [string, string][] = [
    ["读取文件失败：", "Failed to read file: "],
    ["写入文件失败：", "Failed to write file: "],
    ["JSON 格式无效：", "Invalid JSON format: "],
    ["JSON 数据结构无效：", "Invalid JSON structure: "],
    ["CSV 格式无效：", "Invalid CSV format: "],
    ["数据库错误：", "Database error: "],
  ];
  for (const [zh, en] of prefixes) if (msg.startsWith(zh)) return en + msg.slice(zh.length);
  return msg;
}
