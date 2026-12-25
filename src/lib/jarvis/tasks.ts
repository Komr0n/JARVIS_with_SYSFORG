export type TaskState =
  | 'queued'
  | 'scheduled'
  | 'running'
  | 'waiting'
  | 'paused'
  | 'completed'
  | 'failed'
  | 'cancelled'
  | 'needs_approval';

export type TaskSchedule =
  | { type: 'immediate' }
  | { type: 'once'; run_at_unix_secs: number }
  | { type: 'interval'; interval_secs: number };

export interface TaskRunRecord {
  started_at: number;
  finished_at: number;
  status: TaskState;
  message: string;
  side_effects: boolean;
  audit_record_id?: number | null;
}

export interface BackgroundTask {
  id: string;
  name: string;
  tool_id: string;
  arguments: Record<string, unknown>;
  args_hash: string;
  schedule: TaskSchedule;
  allowed_scopes: string[];
  state: TaskState;
  current_step: number;
  checkpoint?: string | null;
  history: TaskRunRecord[];
  next_run_at?: number | null;
  created_at: number;
  updated_at: number;
  version: number;
}

export interface CreateTaskInput {
  name: string;
  tool_id: string;
  arguments: Record<string, unknown>;
  schedule: TaskSchedule;
  allowed_scopes: string[];
}

const isTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

export const backgroundTasks = {
  list: async (): Promise<BackgroundTask[]> => {
    if (!isTauri) return [];
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<BackgroundTask[]>('tasks_list');
  },
  create: async (input: CreateTaskInput): Promise<BackgroundTask> => {
    if (!isTauri) throw new Error('Фоновые задачи доступны в настольном приложении');
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<BackgroundTask>('tasks_create', { input });
  },
  pause: async (taskId: string): Promise<BackgroundTask> => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<BackgroundTask>('tasks_pause', { taskId });
  },
  resume: async (taskId: string): Promise<BackgroundTask> => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<BackgroundTask>('tasks_resume', { taskId });
  },
  cancel: async (taskId: string): Promise<BackgroundTask> => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<BackgroundTask>('tasks_cancel', { taskId });
  },
  runNow: async (taskId: string): Promise<BackgroundTask> => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<BackgroundTask>('tasks_run_now', { taskId });
  },
  revokeScopes: async (taskId: string): Promise<BackgroundTask> => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<BackgroundTask>('tasks_revoke_scopes', { taskId });
  },
  recover: async (): Promise<number> => {
    if (!isTauri) return 0;
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<number>('tasks_recover');
  },
};
