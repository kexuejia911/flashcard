"""生成安装程序「许可与隐私说明」页 src-tauri/installer/license.rtf（NSIS 与 MSI 共用）。

改说明文字或 LICENSE 后重新运行：python scripts/build_installer_license.py
用 RTF 是因为 Tauri 把纯文本转 MSI 许可页时按 cp1252 处理，中文会乱码；
这里把非 ASCII 字符写成 \\uN? 转义，输出文件是纯 ASCII。
"""

import os

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "src-tauri", "installer", "license.rtf")

# 以 "# " 开头的行为加粗标题，空行分段
NOTICE = """\
# 隐私说明 / Privacy

本软件不收集、不上传任何个人数据，单词、复习记录与设置仅保存在本机。

唯一的联网行为：首次播放某个单词的真人发音时，会把该单词发送到有道词典发音接口（dict.youdao.com）下载音频，此请求受有道的隐私政策约束。可在「设置 → 发音设置」关闭「使用真人发音」，关闭后不再联网，改用系统语音。

This program does not collect or upload any personal data; words, review history, and settings stay on your device.

Its only network activity: the first time a word's recorded pronunciation is played, the word is sent to Youdao Dictionary's pronunciation endpoint (dict.youdao.com) to download the audio; this request is subject to Youdao's privacy policy. Turn off "Use recorded pronunciation" under Settings → Pronunciation to stop all such requests and use the system voice instead.

# 第三方资源 / Third-party components

离线词库 ECDICT（MIT），字体 Literata 与 Andika（SIL OFL 1.1），图标 Lucide（ISC）。
Offline dictionary ECDICT (MIT), fonts Literata and Andika (SIL OFL 1.1), icons Lucide (ISC).

# 许可证 / License
"""


def escape(text):
    out = []
    for ch in text:
        if ch in "\\{}":
            out.append("\\" + ch)
        elif ord(ch) < 128:
            out.append(ch)
        else:
            data = ch.encode("utf-16-le")  # 超出 BMP 的字符拆成代理对
            for i in range(0, len(data), 2):
                n = int.from_bytes(data[i : i + 2], "little")
                out.append(f"\\u{n - 65536 if n > 32767 else n}?")
    return "".join(out)


def paragraphs(text):
    """按空行分段；段内单个换行保留为换行。"""
    for block in text.strip().split("\n\n"):
        lines = block.split("\n")
        if lines[0].startswith("# "):
            yield "{\\b " + escape(lines[0][2:]) + "}"
            lines = lines[1:]
        if lines:
            yield "\\line ".join(escape(l) for l in lines)


def main():
    with open(os.path.join(ROOT, "LICENSE"), encoding="utf-8") as f:
        # LICENSE 按 80 列硬换行，段内换行改为空格，由安装程序自动折行
        license_text = "\n\n".join(
            " ".join(p.split("\n")) for p in f.read().strip().split("\n\n")
        )
    body = "\\par\\par\n".join(paragraphs(NOTICE + "\n" + license_text))
    rtf = (
        "{\\rtf1\\ansi\\ansicpg1252\\deff0\\uc1"
        "{\\fonttbl{\\f0\\fnil\\fcharset0 Microsoft YaHei UI;}}\n"
        "\\pard\\f0\\fs18\n" + body + "\\par\n}\n"
    )
    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    with open(OUT, "w", encoding="ascii", newline="\n") as f:
        f.write(rtf)
    print("已生成", OUT)


if __name__ == "__main__":
    main()
