import { ReactNode, useState } from "react";
import { MeaningLang, getMeaningLang, setMeaningLang } from "./api";
import { t } from "./i18n";

/** 释义语言（中 / 英）：记在 localStorage，复习页和设置页共用 */
export function useMeaningLang(): [MeaningLang, (l: MeaningLang) => void] {
  const [lang, setLang] = useState<MeaningLang>(getMeaningLang);
  return [
    lang,
    (l) => {
      setMeaningLang(l);
      setLang(l);
    },
  ];
}

/** 一组互斥的小按钮（分段选择） */
export function Segmented<T extends string>({
  value,
  options,
  onChange,
  title,
}: {
  value: T;
  options: { value: T; label: ReactNode }[];
  onChange: (v: T) => void;
  title?: string;
}) {
  return (
    <span className="seg-switch" title={title}>
      {options.map((o) => (
        <button
          key={o.value}
          type="button"
          className={value === o.value ? "active" : ""}
          onClick={() => onChange(o.value)}
        >
          {o.label}
        </button>
      ))}
    </span>
  );
}

/** 复习页上的释义「中 / EN」快速切换 */
export default function MeaningSwitch({
  lang,
  onChange,
  hint,
}: {
  lang: MeaningLang;
  onChange: (l: MeaningLang) => void;
  hint?: string;
}) {
  return (
    <Segmented
      value={lang}
      onChange={onChange}
      title={t("释义显示中文还是英文", "Show definitions in Chinese or English") + (hint ?? "")}
      options={[
        { value: "zh", label: "中" },
        { value: "en", label: "EN" },
      ]}
    />
  );
}
