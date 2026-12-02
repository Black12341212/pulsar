import { useEffect, useState } from "react";
import { Menu, Minus, Square, X } from "lucide-react";
import { isTauri } from "../lib/api";
import { useStore } from "../lib/store";
import { Logo } from "./Logo";

async function windowApi() {
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  return getCurrentWindow();
}

export function TitleBar() {
  const [maximized, setMaximized] = useState(false);
  const setMobileSidebar = useStore((s) => s.setMobileSidebar);
  const mobileSidebar = useStore((s) => s.mobileSidebar);

  useEffect(() => {
    if (!isTauri) return;
    let un: (() => void) | undefined;
    (async () => {
      const win = await windowApi();
      setMaximized(await win.isMaximized());
      un = await win.onResized(async () => setMaximized(await win.isMaximized()));
    })();
    return () => un?.();
  }, []);

  return (
    <div className="titlebar" data-tauri-drag-region>
      <div className="titlebar-left" data-tauri-drag-region>
        <button
          className="icon-btn mobile-menu"
          aria-label="Меню"
          onClick={() => setMobileSidebar(!mobileSidebar)}
        >
          <Menu size={16} />
        </button>
        <Logo size={17} />
        <span className="titlebar-name">Pulsar</span>
        <span className="titlebar-tag">локальный исследователь</span>
      </div>
      <div className="titlebar-drag" data-tauri-drag-region />
      <div className="window-controls">
        {isTauri && (
          <>
            <button
              className="window-btn"
              aria-label="Свернуть"
              onClick={async () => (await windowApi()).minimize()}
            >
              <Minus size={14} />
            </button>
            <button
              className="window-btn"
              aria-label={maximized ? "Восстановить" : "Развернуть"}
              onClick={async () => (await windowApi()).toggleMaximize()}
            >
              <Square size={11} />
            </button>
            <button
              className="window-btn window-close"
              aria-label="Закрыть"
              onClick={async () => (await windowApi()).close()}
            >
              <X size={15} />
            </button>
          </>
        )}
      </div>
    </div>
  );
}
