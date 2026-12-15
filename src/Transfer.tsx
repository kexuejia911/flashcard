import { open, save } from "@tauri-apps/plugin-dialog";
import { useState } from "react";
import { exportWords, importWords } from "./api";
import { getLang, plural, t, trError } from "./i18n";

type Msg = { text: string; error?: boolean };

const today = () => {
  const d = new Date();
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
};

/** 导入 / 导出面板 */
export default function Transfer({
  onImported,
  onMessage,
}: {
  onImported: () => void;
  onMessage: (m: Msg) => void;
}) {
  const [busy, setBusy] = useState(false);

  async function doImport() {
    const path = await open({
      multiple: false,
      directory: false,
      filters: [{ name: t("单词文件（JSON 备份 / CSV / TXT）", "Word files (JSON backup / CSV / TXT)"), extensions: ["json", "csv", "txt"] }],
    });
    if (typeof path !== "string") return;
    setBusy(true);
    try {
      const r = await importWords(path);
      const parts =
        r.added === 0
          ? [t("没有导入新单词", "No new words imported")]
          : [t(`导入了 ${r.added} 个单词`, `Imported ${plural(r.added, "word")}`)];
      if (r.withProgress) parts.push(t(`其中 ${r.withProgress} 个带复习进度`, `${r.withProgress} with review progress`));
      if (r.skipped) parts.push(t(`${r.skipped} 个已存在，跳过了`, `${r.skipped} already existed and were skipped`));
      if (r.notFound.length) {
        const names = r.notFound.slice(0, 5).join(t("、", ", "));
        const more = r.notFound.length > 5 ? t(" 等", ", …") : "";
        parts.push(
          t(
            `${r.notFound.length} 个词库里没有，跳过了（${names}${more}）`,
            `${r.notFound.length} not in the dictionary and skipped (${names}${more})`,
          ),
        );
      }
      onMessage({ text: parts.join(t("，", "; ")) });
      onImported();
    } catch (e) {
      onMessage({ text: t("导入失败：", "Import failed: ") + trError(e), error: true });
    } finally {
      setBusy(false);
    }
  }

  async function doExport(kind: "json" | "csv") {
    const path = await save({
      defaultPath:
        kind === "json"
          ? t(`flashcard-备份-${today()}.json`, `flashcard-backup-${today()}.json`)
          : t(`flashcard-单词表-${today()}.csv`, `flashcard-words-${today()}.csv`),
      filters:
        kind === "json"
          ? [{ name: t("JSON 完整备份", "JSON full backup"), extensions: ["json"] }]
          : [{ name: t("CSV 表格", "CSV spreadsheet"), extensions: ["csv"] }],
    });
    if (!path) return;
    setBusy(true);
    try {
      const n = await exportWords(path);
      onMessage({ text: t(`已导出 ${n} 个单词到 ${path}`, `Exported ${plural(n, "word")} to ${path}`) });
    } catch (e) {
      onMessage({ text: t("导出失败：", "Export failed: ") + trError(e), error: true });
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="transfer-panel">
      <section>
        <h3>{t("导入", "Import")}</h3>
        {getLang() === "zh" ? (
          <p>
            支持本软件导出的 <b>JSON 备份</b>（含复习进度），以及 <b>CSV / TXT 表格</b>：
            每行一个单词，第 2 列可以写中文释义；也可以带表头（单词、词性、中文释义、英文释义、英文例句、例句翻译、备注）。
          </p>
        ) : (
          <p>
            Supports <b>JSON backups</b> exported by this app (with review progress) and <b>CSV / TXT tables</b>: one
            word per line, optionally a Chinese definition in column 2; a header row (word, pos, meaning, definition,
            example, note — or the Chinese headers) is also recognized.
          </p>
        )}
        <p>
          {t(
            "已有的单词和词库里没有的单词会跳过；文件里没写释义的，用词库的释义。",
            "Existing words and words not in the dictionary are skipped; missing definitions are filled from the dictionary.",
          )}
        </p>
        <button disabled={busy} onClick={doImport}>
          {t("选择文件导入…", "Choose a file to import…")}
        </button>
      </section>
      <section>
        <h3>{t("导出", "Export")}</h3>
        <p>
          <b>{t("JSON 备份", "JSON backup")}</b>
          {t(
            "：包含全部内容和复习进度，换电脑时导入即可恢复（发音会重新下载）。",
            ": everything including review progress; import it on another computer to restore (pronunciations are downloaded again).",
          )}
        </p>
        <p>
          <b>{t("CSV 表格", "CSV spreadsheet")}</b>
          {t(
            "：可以用 Excel 打开查看、编辑，改完也能再导入。不含复习进度。",
            ": open and edit in Excel, then import again. No review progress.",
          )}
        </p>
        <div className="transfer-buttons">
          <button disabled={busy} onClick={() => doExport("json")}>
            {t("导出 JSON 备份…", "Export JSON backup…")}
          </button>
          <button className="ghost" disabled={busy} onClick={() => doExport("csv")}>
            {t("导出 CSV 表格…", "Export CSV…")}
          </button>
        </div>
      </section>
    </div>
  );
}
