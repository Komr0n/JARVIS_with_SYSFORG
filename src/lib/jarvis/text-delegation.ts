import type { ConversationMessage, OrchestratorResult } from './orchestrator';

export type TextRole = 'researcher' | 'developer' | 'coordinator';
export interface TextAssignment { role: TextRole; goal: string }
export interface TextReport {
  role: TextRole;
  goal: string;
  status: 'completed' | 'failed' | 'cancelled' | 'timed_out';
  summary: string;
  durationMs: number;
}

/** Sequential text-only delegation, sharing one model at a time. */
export async function runTextAssignments(
  assignments: TextAssignment[], context: string,
  ask: (prompt: string, history: ConversationMessage[], signal: AbortSignal) => Promise<OrchestratorResult>,
  signal: AbortSignal, timeoutMs = 60_000,
): Promise<TextReport[]> {
  if (assignments.length > 3) throw new Error('Допускается до трёх подзадач');
  const reports: TextReport[] = [];
  for (const task of assignments) {
    if (signal.aborted) break;
    const started = Date.now();
    const controller = new AbortController();
    const abort = () => controller.abort();
    signal.addEventListener('abort', abort, { once: true });
    const timer = setTimeout(abort, Math.max(1, timeoutMs));
    let status: TextReport['status'] = 'completed';
    let summary = '';
    let rejectOnAbort: (() => void) | undefined;
    try {
      const interrupted = new Promise<never>((_, reject) => {
        rejectOnAbort = () => reject(new Error('Ожидание прервано'));
        controller.signal.addEventListener('abort', rejectOnAbort, { once: true });
      });
      const result = await Promise.race([ask(`Роль: ${task.role}. Подзадача: ${task.goal.slice(0, 1000)}. Ответь текстом.`,
        context ? [{ role: 'user', content: `Контекст подзадачи: ${context.slice(0, 4000)}` }] : [], controller.signal), interrupted]);
      summary = result.response;
      if (!summary.trim()) { status = 'failed'; summary = 'Модель не вернула текстовый ответ.'; }
    } catch (e) {
      status = signal.aborted ? 'cancelled' : controller.signal.aborted ? 'timed_out' : 'failed';
      summary = e instanceof Error ? e.message : String(e);
    } finally {
      clearTimeout(timer);
      if (rejectOnAbort) controller.signal.removeEventListener('abort', rejectOnAbort);
      signal.removeEventListener('abort', abort);
    }
    reports.push({ role: task.role, goal: task.goal, status, summary, durationMs: Date.now() - started });
  }
  return reports;
}
