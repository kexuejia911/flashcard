import { ReactNode, useEffect, useRef } from "react";
import { t } from "./i18n";

/**
 * 确认弹框：用原生 <dialog>（模态，自带遮罩、焦点锁定、Esc 关闭）。
 * 显示时挂上组件即可（`{open && <ConfirmDialog …/>}`）；取消、Esc、点遮罩都走 onCancel
 */
export default function ConfirmDialog({
  title,
  children,
  confirmText,
  danger,
  onConfirm,
  onCancel,
}: {
  title: string;
  children?: ReactNode;
  confirmText: string;
  /** 确认按钮用红色（删除等） */
  danger?: boolean;
  onConfirm: () => void;
  onCancel: () => void;
}) {
  const ref = useRef<HTMLDialogElement>(null);

  useEffect(() => {
    const d = ref.current;
    if (d && !d.open) d.showModal();
    return () => d?.close();
  }, []);

  return (
    <dialog
      ref={ref}
      className="confirm-dialog"
      onCancel={(e) => {
        e.preventDefault();
        onCancel();
      }}
      // 点到遮罩（dialog 本身，而不是里面的内容）就关
      onClick={(e) => e.target === e.currentTarget && onCancel()}
    >
      <div className="dialog-body">
        <h3>{title}</h3>
        {children}
      </div>
      <div className="dialog-actions">
        {/* 危险操作默认聚焦「取消」，误按回车不会删掉 */}
        <button type="button" className="ghost" onClick={onCancel} autoFocus={danger}>
          {t("取消", "Cancel")}
        </button>
        <button type="button" className={danger ? "danger confirm" : undefined} onClick={onConfirm} autoFocus={!danger}>
          {confirmText}
        </button>
      </div>
    </dialog>
  );
}
