import { open, save } from "@tauri-apps/plugin-dialog";
import { useState } from "react";
import { exportWords, importWords } from "./api";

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
      filters: [{ name: "单词文件（JSON 备份 / CSV / TXT）", extensions: ["json", "csv", "txt"] }],
    });
    if (typeof path !== "string") return;
    setBusy(true);
    try {
      const r = await importWords(path);
      const parts = r.added === 0 ? ["没有导入新单词"] : [`导入了 ${r.added} 个单词`];
      if (r.withProgress) parts.push(`其中 ${r.withProgress} 个带复习进度`);
      if (r.skipped) parts.push(`${r.skipped} 个已存在，跳过了`);
      if (r.notFound.length) {
        const names = r.notFound.slice(0, 5).join("、");
        const more = r.notFound.length > 5 ? " 等" : "";
        parts.push(`${r.notFound.length} 个词库里没有，跳过了（${names}${more}）`);
      }
      onMessage({ text: parts.join("，") });
      onImported();
    } catch (e) {
      onMessage({ text: `导入失败：${e}`, error: true });
    } finally {
      setBusy(false);
    }
  }

  async function doExport(kind: "json" | "csv") {
    const path = await save({
      defaultPath:
        kind === "json" ? `flashcard-备份-${today()}.json` : `flashcard-单词表-${today()}.csv`,
      filters:
        kind === "json"
          ? [{ name: "JSON 完整备份", extensions: ["json"] }]
          : [{ name: "CSV 表格", extensions: ["csv"] }],
    });
    if (!path) return;
    setBusy(true);
    try {
      const n = await exportWords(path);
      onMessage({ text: `已导出 ${n} 个单词到 ${path}` });
    } catch (e) {
      onMessage({ text: `导出失败：${e}`, error: true });
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="transfer-panel">
      <section>
        <h3>导入</h3>
        <p>
          支持本软件导出的 <b>JSON 备份</b>（含复习进度），以及 <b>CSV / TXT 表格</b>：
          每行一个单词，第 2 列可以写中文释义；也可以带表头（单词、词性、中文释义、英文例句、例句翻译、备注）。
        </p>
        <p>已有的单词和词库里没有的单词会跳过；文件里没写释义的，用词库的释义。</p>
        <button disabled={busy} onClick={doImport}>
          选择文件导入…
        </button>
      </section>
      <section>
        <h3>导出</h3>
        <p>
          <b>JSON 备份</b>：包含全部内容和复习进度，换电脑时导入即可恢复（发音会重新下载）。
        </p>
        <p>
          <b>CSV 表格</b>：可以用 Excel 打开查看、编辑，改完也能再导入。不含复习进度。
        </p>
        <div className="transfer-buttons">
          <button disabled={busy} onClick={() => doExport("json")}>
            导出 JSON 备份…
          </button>
          <button className="ghost" disabled={busy} onClick={() => doExport("csv")}>
            导出 CSV 表格…
          </button>
        </div>
      </section>
    </div>
  );
}
