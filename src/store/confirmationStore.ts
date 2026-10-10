import { create } from 'zustand';

export interface PendingActionConfirmation {
  token: string;
  tier: 'T0' | 'T1' | 'T2' | 'T3';
  action: string;
  description: string;
  args: Record<string, unknown>;
  requiresDouble: boolean;
  firstConfirmed: boolean;
  onConfirmSuccess?: () => void;
}

interface ConfirmationStore {
  pending: PendingActionConfirmation | null;
  requestConfirmation: (conf: PendingActionConfirmation) => void;
  clearConfirmation: () => void;
  confirmAction: () => Promise<boolean>;
  cancelAction: () => Promise<void>;
}

export const useConfirmationStore = create<ConfirmationStore>((set, get) => ({
  pending: null,

  requestConfirmation: (conf) => set({ pending: conf }),

  clearConfirmation: () => set({ pending: null }),

  confirmAction: async () => {
    const curr = get().pending;
    if (!curr) return false;

    if (typeof window !== 'undefined' && ('__TAURI_INTERNALS__' in window || '__TAURI__' in window)) {
      try {
        const { invoke } = await import('@tauri-apps/api/core');
        const res = await invoke<{ fully_approved: boolean; message: string }>('agent_confirm_action', {
          token: curr.token,
        });

        if (res.fully_approved) {
          curr.onConfirmSuccess?.();
          set({ pending: null });
          return true;
        } else {
          // Double confirmation step 2
          set({
            pending: {
              ...curr,
              firstConfirmed: true,
            },
          });
          return false;
        }
      } catch (err) {
        console.error('Confirmation error:', err);
        set({ pending: null });
        return false;
      }
    } else {
      // In web/mock mode
      curr.onConfirmSuccess?.();
      set({ pending: null });
      return true;
    }
  },

  cancelAction: async () => {
    const curr = get().pending;
    if (curr) {
      if (typeof window !== 'undefined' && ('__TAURI_INTERNALS__' in window || '__TAURI__' in window)) {
        try {
          const { invoke } = await import('@tauri-apps/api/core');
          await invoke('agent_cancel_action', { token: curr.token });
        } catch (e) {
          console.warn('Cancel error:', e);
        }
      }
    }
    set({ pending: null });
  },
}));
