import { useStore } from "./store";
import type { ChatMessage } from "./types";

const EMPTY_MESSAGES: ChatMessage[] = [];

export function useActiveMessages(): ChatMessage[] {
  return useStore((s) =>
    s.activeId ? s.messages[s.activeId] ?? EMPTY_MESSAGES : EMPTY_MESSAGES,
  );
}
