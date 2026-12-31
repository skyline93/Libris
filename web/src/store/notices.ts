/** Short-lived notices shown over the window. */

import { create } from "zustand";

interface NoticeState {
  message: string | null;
  id: number;
  push: (message: string) => void;
  dismiss: () => void;
}

let nextId = 1;
let timer: ReturnType<typeof setTimeout> | null = null;

export const useNotices = create<NoticeState>((set) => ({
  message: null,
  id: 0,
  push: (message) => {
    const id = nextId;
    nextId += 1;
    set({ message, id });
    if (timer !== null) {
      clearTimeout(timer);
    }
    timer = setTimeout(() => {
      timer = null;
      set({ message: null });
    }, 4000);
  },
  dismiss: () => {
    if (timer !== null) {
      clearTimeout(timer);
      timer = null;
    }
    set({ message: null });
  },
}));

/** Show a brief notice; safe to call outside React. */
export function pushNotice(message: string) {
  useNotices.getState().push(message);
}
