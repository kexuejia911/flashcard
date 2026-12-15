"""生成离线词库 src-tauri/resources/ecdict.db（打包时随安装包一起装到程序目录）。

数据来自 ECDICT（https://github.com/skywind3000/ECDICT，MIT 协议），固定在下面的提交上，
保证每次生成的结果一样。只保留单词、音标、中文释义、词频排名、英文释义五列；释义的整理（筛义项等）在 Rust 侧做。

用法：python scripts/build_ecdict.py      （只用标准库；下载的 CSV 缓存在 .cache/ecdict/）
"""

import csv
import os
import sqlite3
import sys
import urllib.request

COMMIT = "39cfb9672c0906b63569e0453c2e6abfb9ab182a"
CSV_URL = f"https://raw.githubusercontent.com/skywind3000/ECDICT/{COMMIT}/ecdict.csv"

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CACHE = os.path.join(ROOT, ".cache", "ecdict")
CSV_PATH = os.path.join(CACHE, f"ecdict-{COMMIT[:7]}.csv")
OUT = os.path.join(ROOT, "src-tauri", "resources", "ecdict.db")

# CSV 里的换行存成了字面的两个字符：反斜杠加 n
LITERAL_NEWLINE = chr(92) + "n"
LITERAL_CR = chr(92) + "r"

# 和 Rust 侧 db::ECDICT_SCHEMA 保持一致
SCHEMA = """CREATE TABLE ecdict (
    word         TEXT NOT NULL PRIMARY KEY COLLATE NOCASE,
    phonetic     TEXT NOT NULL DEFAULT '',
    translation  TEXT NOT NULL,
    rank         INTEGER NOT NULL DEFAULT 0,  -- 词频排名（COCA，没有就用 BNC），越小越常用；0 表示不知道
    definition   TEXT NOT NULL DEFAULT ''      -- 英文释义（主要来自 WordNet），可能为空
) WITHOUT ROWID"""


def download():
    if os.path.exists(CSV_PATH):
        return
    os.makedirs(CACHE, exist_ok=True)
    print("下载", CSV_URL)
    tmp = CSV_PATH + ".part"
    urllib.request.urlretrieve(CSV_URL, tmp)
    os.replace(tmp, CSV_PATH)


def build():
    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    tmp = OUT + ".part"
    if os.path.exists(tmp):
        os.remove(tmp)
    db = sqlite3.connect(tmp)
    db.execute(SCHEMA)
    rows = 0
    with open(CSV_PATH, encoding="utf-8", newline="") as f:
        for r in csv.DictReader(f):
            word = r["word"].strip()
            # 字面的换行换成真的换行
            translation = r["translation"].replace(LITERAL_NEWLINE, "\n").strip()
            if not word or not translation:
                continue
            definition = (
                r["definition"].replace(LITERAL_CR, "").replace(LITERAL_NEWLINE, "\n").strip()
            )
            rank = int(r["frq"] or 0) or int(r["bnc"] or 0)
            db.execute(
                "INSERT OR IGNORE INTO ecdict VALUES (?, ?, ?, ?, ?)",
                (word, r["phonetic"].strip(), translation, rank, definition),
            )
            rows += 1
    db.commit()
    db.execute("VACUUM")
    db.close()
    os.replace(tmp, OUT)
    print(f"已生成 {OUT}：{rows} 个词条，{os.path.getsize(OUT) / 1e6:.1f} MB")


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    download()
    build()
