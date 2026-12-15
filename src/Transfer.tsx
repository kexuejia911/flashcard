import { open, save } from "@tauri-apps/plugin-dialog";
import { useState } from "react";
import { FileDown, FileUp } from "lucide-react";
import { BOOK_MAX_CHARS, exportWords, importWords } from "./api";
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
  // 这一批导入的单词统一加到的单词本（可空）
  const [book, setBook] = useState("");

  async function doImport() {
    const path = await open({
      multiple: false,
      directory: false,
      filters: [{ name: t("单词文件（JSON 备份 / CSV / TXT）", "Word files (JSON backup / CSV / TXT)"), extensions: ["json", "csv", "txt"] }],
    });
    if (typeof path !== "string") return;
    setBusy(true);
    try {
      const r = await importWords(path, book);
      const parts =
        r.added === 0
          ? [t("未导入新单词", "No new words imported")]
          : [t(`成功导入 ${r.added} 个单词`, `Imported ${plural(r.added, "word")}`)];
      if (r.withProgress) parts.push(t(`其中 ${r.withProgress} 个包含复习进度`, `${r.withProgress} with review progress`));
      if (r.skipped)
        parts.push(
          book.trim()
            ? t(
                `${r.skipped} 个已存在（保留原内容，仅加入单词本）`,
                `${r.skipped} already existed (kept existing content, added to word list)`,
              )
            : t(`${r.skipped} 个已存在并跳过`, `${r.skipped} already existed and skipped`),
        );
      if (r.notFound.length) {
        const names = r.notFound.slice(0, 5).join(t("、", ", "));
        const more = r.notFound.length > 5 ? t(" 等", ", …") : "";
        parts.push(
          t(
            `${r.notFound.length} 个词库未收录并跳过（${names}${more}）`,
            `${r.notFound.length} not in dictionary and skipped (${names}${more})`,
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
      onMessage({ text: t(`已导出 ${n} 个单词至 ${path}`, `Exported ${plural(n, "word")} to ${path}`) });
    } catch (e) {
      onMessage({ text: t("导出失败：", "Export failed: ") + trError(e), error: true });
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="transfer-panel">
      <section className="panel">
        <h3>
          <FileUp size={18} />
          {t("导入数据", "Import data")}
        </h3>
        {getLang() === "zh" ? (
          <p>
            支持导入本软件导出的 <b>JSON 备份</b>（含复习进度）及 <b>CSV / TXT 表格</b>：
            每行一个单词，第 2 列可填中文释义；也支持包含表头（单词、词性、中文释义、英文释义、英文例句、例句翻译、备注、单词本）。
            多个单词本之间使用逗号或分号分隔。
          </p>
        ) : (
          <p>
            Supports <b>JSON backups</b> exported by this app (with review progress) and <b>CSV / TXT tables</b>: one
            word per line, with an optional Chinese definition in column 2; header rows (word, pos, meaning, definition,
            example, note, lists — or Chinese headers) are also recognized. Separate multiple word lists in one cell
            with commas or semicolons.
          </p>
        )}
        <p>
          {t(
            "已存在或词库未收录的单词将自动跳过（已存在单词仍会加入指定单词本）；未填写释义的单词将自动使用词库默认释义。",
            "Existing words and words not in the dictionary are skipped (existing words are still added to the specified word list); missing definitions are filled from the dictionary.",
          )}
        </p>
        <div className="transfer-buttons">
          <input
            className="import-book"
            value={book}
            maxLength={BOOK_MAX_CHARS}
            onChange={(e) => setBook(e.target.value)}
            placeholder={t("加入单词本（可选）", "Add to word list (optional)")}
            title={t(
              "例如「四级」「第三课」，若不存在将自动创建。已存在的单词也会归入该单词本，原有内容与进度不受影响",
              'E.g. "CET-4" or "Lesson 3"; created automatically if it does not exist. Existing words are also added without changing their content or progress',
            )}
          />
          <button disabled={busy} onClick={doImport}>
            <FileUp size={16} />
            {t("选择文件导入…", "Choose file to import…")}
          </button>
        </div>
      </section>
      <section className="panel">
        <h3>
          <FileDown size={18} />
          {t("导出数据", "Export data")}
        </h3>
        <p>
          <b>{t("JSON 备份", "JSON backup")}</b>
          {t(
            "：包含全部单词内容与复习进度，可用于跨设备迁移与恢复（发音将在播放时重新下载）。",
            ": includes all word data and review progress; import on another computer to restore (audio is re-downloaded on playback).",
          )}
        </p>
        <p>
          <b>{t("CSV 表格", "CSV spreadsheet")}</b>
          {t(
            "：支持使用 Excel 查看与编辑，修改后可重新导入，不包含复习进度。",
            ": view and edit in Excel, then re-import as needed. Excludes review progress.",
          )}
        </p>
        <div className="transfer-buttons">
          <button disabled={busy} onClick={() => doExport("json")}>
            <FileDown size={16} />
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
