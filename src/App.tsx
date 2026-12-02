import { useEffect } from "react";
import { useStore } from "./lib/store";
import { Sidebar } from "./components/Sidebar";
import { TitleBar } from "./components/TitleBar";
import { ChatView } from "./components/ChatView";
import { LibraryView } from "./components/LibraryView";
import { SourcesPanel } from "./components/SourcesPanel";
import { SettingsDialog } from "./components/SettingsDialog";
import { Toast } from "./components/Toast";
import { Logo } from "./components/Logo";

export default function App() {
  const booted = useStore((s) => s.booted);
  const view = useStore((s) => s.view);
  const sourcesOpen = useStore((s) => s.sourcesOpen);
  const settingsOpen = useStore((s) => s.settingsOpen);
  const boot = useStore((s) => s.boot);
  const newSession = useStore((s) => s.newSession);
  const setSettingsOpen = useStore((s) => s.setSettingsOpen);
  const setSourcesOpen = useStore((s) => s.setSourcesOpen);
  const setMobileSidebar = useStore((s) => s.setMobileSidebar);

  useEffect(() => {
    boot();
  }, [boot]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const mod = e.ctrlKey || e.metaKey;
      if (mod && e.key.toLowerCase() === "n") {
        e.preventDefault();
        newSession();
      } else if (mod && e.key === ",") {
        e.preventDefault();
        setSettingsOpen(true);
      } else if (mod && e.key.toLowerCase() === "k") {
        e.preventDefault();
        window.dispatchEvent(new Event("pulsar:focus-composer"));
      } else if (e.key === "Escape") {
        if (settingsOpen) setSettingsOpen(false);
        else if (sourcesOpen) setSourcesOpen(false);
        else setMobileSidebar(false);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [newSession, setSettingsOpen, setSourcesOpen, setMobileSidebar, settingsOpen, sourcesOpen]);

  if (!booted) {
    return (
      <div className="app">
        <TitleBar />
        <div className="splash">
          <div className="splash-mark">
            <Logo size={34} />
          </div>
          <h1>Pulsar</h1>
          <p>Запускаю локальный движок и открываю рабочее пространство…</p>
          <span className="splash-line" />
        </div>
      </div>
    );
  }

  const withSources = sourcesOpen && view === "chat";

  return (
    <div className="app">
      <TitleBar />
      <div className={`workspace${withSources ? " with-sources" : ""}`}>
        <Sidebar />
        <main className="main">
          {view === "library" ? <LibraryView /> : <ChatView />}
        </main>
        {withSources && <SourcesPanel />}
        {withSources && (
          <div className="sources-scrim" onClick={() => setSourcesOpen(false)} aria-hidden="true" />
        )}
      </div>
      <SettingsDialog />
      <Toast />
    </div>
  );
}
