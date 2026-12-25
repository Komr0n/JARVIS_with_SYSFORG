import { create } from 'zustand';
import { useAgentStore } from './agentStore';

export interface ActionExecutionOutcome {
  status: 'success' | 'confirmation_required' | 'denied';
  message?: string;
  data?: unknown;
  reason?: string;
  code?: string;
  confirmation?: {
    token: string;
    tier: 'T0' | 'T1' | 'T2' | 'T3';
    action: string;
    description: string;
    args: Record<string, unknown>;
    requires_double: boolean;
    first_confirmed: boolean;
    expires_at_unix_secs?: number;
  };
}

export interface PendingActionConfirmation {
  token: string;
  tier: 'T0' | 'T1' | 'T2' | 'T3';
  action: string;
  description: string;
  args: Record<string, unknown>;
  requiresDouble: boolean;
  firstConfirmed: boolean;
  expiresAtUnixSecs?: number;
  onOutcome?: (outcome: ActionExecutionOutcome) => void;
  onConfirmSuccess?: () => void;
}

interface ConfirmationStore {
  pending: PendingActionConfirmation | null;
  lastError: string | null;
  requestConfirmation: (conf: PendingActionConfirmation) => void;
  clearConfirmation: () => void;
  confirmAction: () => Promise<boolean>;
  cancelAction: () => Promise<void>;
}

export const useConfirmationStore = create<ConfirmationStore>((set, get) => ({
  pending: null,
  lastError: null,

  requestConfirmation: (conf) => {
    set({ pending: conf, lastError: null });
    useAgentStore.getState().emitEvent(
      'agent.approval.required',
      `Требуется подтверждение ${conf.tier}: ${conf.action}`,
      { meta: { tier: conf.tier, action: conf.action, requiresDouble: conf.requiresDouble } },
    );
  },

  clearConfirmation: () => set({ pending: null, lastError: null }),

  confirmAction: async () => {
    const curr = get().pending;
    if (!curr) return false;

    if (typeof window !== 'undefined' && ('__TAURI_INTERNALS__' in window || '__TAURI__' in window)) {
      try {
        const { invoke } = await import('@tauri-apps/api/core');
        // Atomic confirm-and-execute on backend: consumes token once and executes stored action+args.
        const res = await invoke<{
          fully_approved: boolean;
          message: string;
          confirmation?: PendingActionConfirmation & { first_confirmed?: boolean };
          outcome?: ActionExecutionOutcome;
        }>('agent_confirm_action', {
          token: curr.token,
        });

        if (res.fully_approved) {
          useAgentStore.getState().emitEvent(
            'agent.approval.resolved',
            res.outcome?.status === 'success'
              ? `Подтверждено и выполнено: ${curr.action}`
              : `Подтверждено, но отклонено: ${res.outcome?.reason || res.message}`,
            { meta: { action: curr.action, status: res.outcome?.status || 'denied' } },
          );
          if (res.outcome) {
            curr.onOutcome?.(res.outcome);
          }
          if (res.outcome?.status === 'success') {
            curr.onConfirmSuccess?.();
          }
          set({
            pending: null,
            lastError: res.outcome?.status === 'denied' ? (res.outcome.reason || res.message) : null,
          });
          return res.outcome?.status === 'success';
        } else {
          // Double confirmation step 2 keeps the SAME backend token.
          set({
            pending: {
              ...curr,
              firstConfirmed: true,
            },
            lastError: null,
          });
          useAgentStore.getState().emitEvent(
            'agent.approval.required',
            `T3 шаг 1 подтверждён — ожидается второй клик: ${curr.action}`,
            { meta: { action: curr.action, step: 2 } },
          );
          return false;
        }
      } catch (err) {
        console.error('Confirmation error:', err);
        const msg = err instanceof Error ? err.message : String(err);
        useAgentStore.getState().emitEvent('agent.approval.resolved', `Ошибка подтверждения: ${msg}`, {
          meta: { action: curr.action, status: 'error' },
        });
        curr.onOutcome?.({ status: 'denied', reason: msg });
        set({ pending: null, lastError: msg });
        return false;
      }
    } else {
      set({ pending: null, lastError: 'Подтверждение системных действий доступно только в настольной версии.' });
      return false;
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
      useAgentStore.getState().emitEvent('agent.approval.resolved', `Отклонено пользователем: ${curr.action}`, {
        meta: { action: curr.action, status: 'cancelled' },
      });
      curr.onOutcome?.({ status: 'denied', reason: 'Действие отменено пользователем', code: 'APPROVAL_CANCELLED' });
    }
    set({ pending: null, lastError: null });
  },
}));
