// 托盘、关窗口的行为、开机自启动、复习提醒
import { defaultWindowIcon } from "@tauri-apps/api/app";
import { invoke } from "@tauri-apps/api/core";
import { Menu } from "@tauri-apps/api/menu";
import { TrayIcon } from "@tauri-apps/api/tray";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { disable, enable, isEnabled } from "@tauri-apps/plugin-autostart";
import { isPermissionGranted, requestPermission, sendNotification } from "@tauri-apps/plugin-notification";
import { plural, t } from "./i18n";

const TRAY_KEY = "tray.enabled";
const REMIND_KEY = "remind.enabled";

/** 关窗口后留在托盘（默认关） */
export const getTrayOn = () => localStorage.getItem(TRAY_KEY) === "1";
/** 有要复习的卡时弹系统通知（默认开） */
export const getRemindOn = () => localStorage.getItem(REMIND_KEY) !== "0";
export const setRemindOn = (on: boolean) => localStorage.setItem(REMIND_KEY, on ? "1" : "0");

export async function setTrayOn(on: boolean) {
  localStorage.setItem(TRAY_KEY, on ? "1" : "0");
  await applyTray();
}

/** 开机自启动存在系统里（注册表），不存 localStorage */
export const getAutostart = () => isEnabled();
export const setAutostart = (on: boolean) => (on ? enable() : disable());

const TRAY_ID = "main";
let tray: TrayIcon | null = null;
let tooltip = "Flashcard";

export async function showWindow() {
  const w = getCurrentWindow();
  await w.unminimize();
  await w.show();
  await w.setFocus();
}

let trayTask: Promise<void> = Promise.resolve();

/** 按设置建 / 删托盘图标。页面刷新后旧图标的菜单回调就失效了，所以总是删了重建；排队做，免得建出两个 */
export function applyTray(): Promise<void> {
  trayTask = trayTask.catch(() => {}).then(rebuildTray);
  return trayTask;
}

async function rebuildTray() {
  await TrayIcon.removeById(TRAY_ID).catch(() => {});
  tray = null;
  if (!getTrayOn()) return;
  const menu = await Menu.new({
    items: [
      { id: "open", text: t("打开 Flashcard", "Open Flashcard"), action: () => void showWindow() },
      // destroy 不触发 onCloseRequested，窗口关了程序就退出
      { id: "quit", text: t("退出", "Quit"), action: () => void getCurrentWindow().destroy() },
    ],
  });
  tray = await TrayIcon.new({
    id: TRAY_ID,
    icon: (await defaultWindowIcon()) ?? undefined,
    tooltip,
    menu,
    showMenuOnLeftClick: false,
    action: (e) => {
      if (e.type === "Click" && e.button === "Left" && e.buttonState === "Up") void showWindow();
    },
  });
}

let inited: Promise<void> | null = null;

/** 启动时调用（多次调用只做一次）：托盘、关窗口缩到托盘、开机自启动时窗口怎么出现 */
export function initWindow(): Promise<void> {
  inited ??= setupWindow();
  return inited;
}

async function setupWindow() {
  const w = getCurrentWindow();
  await w.onCloseRequested(async (e) => {
    if (getTrayOn()) {
      e.preventDefault();
      await w.hide();
    }
  });
  await applyTray();
  // 窗口一开始是隐藏的；普通启动 Rust 已经显示了。开机自启动：开了托盘就留在托盘，没开就最小化
  if ((await invoke<boolean>("launched_at_login")) && !getTrayOn()) {
    await w.show();
    await w.minimize();
  }
}

// ---------- 复习提醒 ----------

/** 今天已经提醒过 / 用户已经在窗口里看到过的日期 */
let seenDay = "";
let prevCount = 0;

/** 每次算出今天要复习的卡数后调用：更新托盘提示，需要时弹通知。
 *  窗口在前台不弹；每天只提醒一次，复习完（变成 0）之后又有卡到期再提醒一次 */
export async function onDueCount(n: number) {
  tooltip = n > 0 ? t(`Flashcard · 今日待复习 ${n} 张`, `Flashcard · ${plural(n, "card")} due today`) : "Flashcard";
  await tray?.setTooltip(tooltip).catch(() => {});

  const today = new Date().toDateString();
  const before = prevCount;
  prevCount = n;
  if (n === 0) return;
  const w = getCurrentWindow();
  const looking = (await w.isVisible()) && !(await w.isMinimized()) && (await w.isFocused());
  if (looking) {
    seenDay = today;
    return;
  }
  if (!getRemindOn() || (seenDay === today && before > 0)) return;
  seenDay = today;
  let granted = await isPermissionGranted();
  if (!granted) granted = (await requestPermission()) === "granted";
  if (granted) {
    sendNotification({
      title: "Flashcard",
      body: t(`今日有 ${n} 张卡片待复习`, `${plural(n, "card")} due for review today`),
    });
  }
}
