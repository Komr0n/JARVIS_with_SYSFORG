import { create } from 'zustand';
import type { AgentStage, ApprovalContinuation } from '../lib/jarvis/agent-loop';

export type AgentEventType =
  | 'agent.task.created'
  | 'agent.task.updated'
  | 'agent.plan.updated'
  | 'agent.tool.started'
  | 'agent.tool.completed'
  | 'agent.tool.failed'
  | 'agent.approval.required'
  | 'agent.approval.resolved'
  | 'agent.subagent.started'
  | 'agent.subagent.completed'
  | 'agent.task.cancelled';

export interface AgentEvent {
  id: string;
  type: AgentEventType;
  timestamp: number;
  taskId?: string;
  callId?: string;
  message: string;
  meta?: Record<string, unknown>;
}

export interface PlanStep {
  id: string;
  label: string;
  toolName: string;
  status: 'pending' | 'running' | 'awaiting_approval' | 'completed' | 'failed' | 'cancelled';
  detail?: string;
}

export interface ToolExecutionEntry {
  callId: string;
  taskId: string;
  toolId: string;
  status: 'running' | 'success' | 'denied' | 'awaiting_approval' | 'cancelled' | 'failed';
  startedAt: number;
  durationMs?: number;
  source?: string;
  trustLevel?: string;
  errorCode?: string;
  auditRecordId?: number;
  message?: string;
}

export interface ActiveTaskInfo {
  taskId: string;
  sessionId: string;
  prompt: string;
  stage: AgentStage;
  round: number;
  startedAt: number;
  finishedAt?: number;
  activeCallId?: string;
  steps: PlanStep[];
}

const MAX_EVENTS = 100;
const MAX_TOOL_HISTORY = 40;

interface AgentStore {
  activeTask: ActiveTaskInfo | null;
  events: AgentEvent[];
  toolHistory: ToolExecutionEntry[];
  pendingContinuation: ApprovalContinuation | null;
  lastContinuedResponse: { taskId: string; text: string; timestamp: number } | null;

  startTask: (taskId: string, sessionId: string, prompt: string) => void;
  updateTaskStage: (stage: AgentStage, round: number, message?: string) => void;
  updatePlan: (steps: PlanStep[]) => void;
  recordToolStart: (entry: { callId: string; taskId: string; toolId: string; message?: string }) => void;
  recordToolEnd: (entry: {
    callId: string;
    status: ToolExecutionEntry['status'];
    durationMs?: number;
    source?: string;
    trustLevel?: string;
    errorCode?: string;
    auditRecordId?: number;
    message?: string;
  }) => void;
  emitEvent: (type: AgentEventType, message: string, extra?: { taskId?: string; callId?: string; meta?: Record<string, unknown> }) => void;
  setPendingContinuation: (continuation: ApprovalContinuation | null) => void;
  setLastContinuedResponse: (payload: { taskId: string; text: string; timestamp: number } | null) => void;
  cancelActiveTask: () => string | undefined;
  clearHistory: () => void;
}

function makeId(prefix: string): string {
  return `${prefix}-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`;
}

export const useAgentStore = create<AgentStore>((set, get) => ({
  activeTask: null,
  events: [],
  toolHistory: [],
  pendingContinuation: null,
  lastContinuedResponse: null,

  emitEvent: (type, message, extra) => {
    const evt: AgentEvent = {
      id: makeId('evt'),
      type,
      timestamp: Date.now(),
      taskId: extra?.taskId ?? get().activeTask?.taskId,
      callId: extra?.callId,
      message,
      meta: extra?.meta,
    };
    set((s) => ({
      events: [...s.events.slice(-(MAX_EVENTS - 1)), evt],
    }));
  },

  startTask: (taskId, sessionId, prompt) => {
    set({
      activeTask: {
        taskId,
        sessionId,
        prompt: prompt.slice(0, 200),
        stage: 'created',
        round: 0,
        startedAt: Date.now(),
        steps: [],
      },
      pendingContinuation: null,
    });
    get().emitEvent('agent.task.created', `Задача создана: ${prompt.slice(0, 80)}`, { taskId });
  },

  updateTaskStage: (stage, round, message) => {
    const curr = get().activeTask;
    if (!curr) return;
    const isTerminal = stage === 'completed' || stage === 'failed' || stage === 'cancelled' || stage === 'timed_out';
    set({
      activeTask: {
        ...curr,
        stage,
        round,
        finishedAt: isTerminal ? Date.now() : curr.finishedAt,
        activeCallId: isTerminal ? undefined : curr.activeCallId,
      },
    });
    if (stage === 'cancelled') {
      get().emitEvent('agent.task.cancelled', message || 'Задача отменена пользователем', { taskId: curr.taskId });
    } else {
      get().emitEvent('agent.task.updated', message || `Этап: ${stage} (шаг ${round + 1})`, {
        taskId: curr.taskId,
        meta: { stage, round },
      });
    }
  },

  updatePlan: (steps) => {
    const curr = get().activeTask;
    if (!curr) return;
    set({ activeTask: { ...curr, steps } });
    get().emitEvent('agent.plan.updated', `План обновлён (${steps.length} шаг.)`, {
      taskId: curr.taskId,
      meta: { count: steps.length },
    });
  },

  recordToolStart: ({ callId, taskId, toolId, message }) => {
    const curr = get().activeTask;
    const entry: ToolExecutionEntry = {
      callId,
      taskId,
      toolId,
      status: 'running',
      startedAt: Date.now(),
      message,
    };
    const updatedSteps = curr
      ? [
          ...curr.steps.filter((st) => st.id !== callId),
          { id: callId, label: toolId, toolName: toolId, status: 'running' as const, detail: message },
        ]
      : [];
    set((s) => ({
      activeTask: curr ? { ...curr, activeCallId: callId, steps: updatedSteps } : null,
      toolHistory: [...s.toolHistory.slice(-(MAX_TOOL_HISTORY - 1)), entry],
    }));
    get().emitEvent('agent.tool.started', `Запуск инструмента: ${toolId}`, { taskId, callId });
  },

  recordToolEnd: ({ callId, status, durationMs, source, trustLevel, errorCode, auditRecordId, message }) => {
    const curr = get().activeTask;
    const stepStatus: PlanStep['status'] =
      status === 'success'
        ? 'completed'
        : status === 'awaiting_approval'
        ? 'awaiting_approval'
        : status === 'cancelled'
        ? 'cancelled'
        : 'failed';

    set((s) => ({
      activeTask: curr
        ? {
            ...curr,
            activeCallId: curr.activeCallId === callId ? undefined : curr.activeCallId,
            steps: curr.steps.map((st) =>
              st.id === callId ? { ...st, status: stepStatus, detail: message || errorCode } : st
            ),
          }
        : null,
      toolHistory: s.toolHistory.map((item) =>
        item.callId === callId
          ? { ...item, status, durationMs, source, trustLevel, errorCode, auditRecordId, message }
          : item
      ),
    }));

    const evtType: AgentEventType =
      status === 'success'
        ? 'agent.tool.completed'
        : status === 'awaiting_approval'
        ? 'agent.approval.required'
        : 'agent.tool.failed';

    get().emitEvent(
      evtType,
      message || `${callId}: ${status}`,
      {
        taskId: curr?.taskId,
        callId,
        meta: { status, durationMs, source, trustLevel, errorCode, auditRecordId },
      },
    );
  },

  setPendingContinuation: (continuation) => set({ pendingContinuation: continuation }),

  setLastContinuedResponse: (payload) => set({ lastContinuedResponse: payload }),

  cancelActiveTask: () => {
    const curr = get().activeTask;
    const callId = curr?.activeCallId;
    if (curr) {
      set({
        activeTask: {
          ...curr,
          stage: 'cancelled',
          finishedAt: Date.now(),
          activeCallId: undefined,
          steps: curr.steps.map((st) =>
            st.status === 'running' || st.status === 'awaiting_approval'
              ? { ...st, status: 'cancelled' }
              : st
          ),
        },
      });
      get().emitEvent('agent.task.cancelled', 'Запрос отмены отправлен', { taskId: curr.taskId, callId });
    }
    return callId;
  },

  clearHistory: () => set({ events: [], toolHistory: [], activeTask: null, pendingContinuation: null }),
}));
