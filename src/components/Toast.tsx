import { AlertCircle, Check, Info, X } from "lucide-react";
import { useStore } from "../lib/store";

export function Toast() {
  const toast = useStore((s) => s.toast);
  const clear = useStore((s) => s.clearToast);
  if (!toast) return null;
  const Icon = toast.kind === "error" ? AlertCircle : toast.kind === "success" ? Check : Info;
  return (
    <div className={`toast toast-${toast.kind}`} role="status">
      <Icon size={15} />
      <span>{toast.message}</span>
      <button className="icon-btn" onClick={clear} aria-label="Закрыть">
        <X size={13} />
      </button>
    </div>
  );
}
