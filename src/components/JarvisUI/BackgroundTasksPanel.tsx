import { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { backgroundTasks, BackgroundTask, CreateTaskInput } from '../../lib/jarvis/tasks';

interface ToolOption {
  tool_id: string;
  name: string;
  description: string;
  required_scopes: string[];
  risk_level: string;
  side_effects: boolean;
  availability: string;
}

export function BackgroundTasksPanel() {
  const [tasks, setTasks] = useState<BackgroundTask[]>([]);
  const [tools, setTools] = useState<ToolOption[]>([]);
  const [toolId, setToolId] = useState('');
  const [name, setName] = useState('');
  const [argsText, setArgsText] = useState('{}');
  const [scheduleType, setScheduleType] = useState<'immediate' | 'once' | 'interval'>('immediate');
  const [scheduleValue, setScheduleValue] = useState('60');
  const [message, setMessage] = useState('');
  const [busy, setBusy] = useState(false);
  const refresh = async () => setTasks(await backgroundTasks.list());

  useEffect(() => {
    let active = true;
    Promise.all([backgroundTasks.list(), invoke<ToolOption[]>('tools_list')])
      .then(([items, availableTools]) => {
        if (!active) return;
        setTasks(items);
        const runnable = availableTools.filter((tool) =>
          tool.availability === 'available'
          && tool.risk_level === 'R0'
          && !tool.side_effects
          && tool.required_scopes.length === 0
        );
        setTools(runnable);
        if (runnable.length) setToolId(runnable[0].tool_id);
      })
      .catch((error: unknown) => { if (active) setMessage(String(error)); });
    return () => { active = false; };
  }, []);

  const run = async (action: () => Promise<unknown>) => {
    setBusy(true);
    setMessage('');
    try {
      await action();
      await refresh();
      setMessage('Готово');
    } catch (error) {
      setMessage(String(error));
    } finally {
      setBusy(false);
    }
  };

  const selectedTool = tools.find((tool) => tool.tool_id === toolId);
  const createTask = () => void run(async () => {
    let args: Record<string, unknown>;
    try {
      const parsed: unknown = JSON.parse(argsText);
      if (!parsed || Array.isArray(parsed) || typeof parsed !== 'object') {
        throw new Error('Аргументы должны быть JSON object');
      }
      args = parsed as Record<string, unknown>;
    } catch (error) {
      throw new Error(`Некорректные аргументы: ${String(error)}`);
    }
    if (!selectedTool) throw new Error('Выберите доступный инструмент');
    const numeric = Number(scheduleValue);
    let schedule: CreateTaskInput['schedule'] = { type: 'immediate' };
    if (scheduleType === 'once') {
      if (!Number.isFinite(numeric) || numeric <= 0) throw new Error('Укажите время запуска в Unix seconds');
      schedule = { type: 'once', run_at_unix_secs: Math.floor(numeric) };
    } else if (scheduleType === 'interval') {
      if (!Number.isFinite(numeric) || numeric < 1) throw new Error('Интервал должен быть не меньше 1 секунды');
      schedule = { type: 'interval', interval_secs: Math.floor(numeric) };
    }
    await backgroundTasks.create({
      name, tool_id: toolId, arguments: args, schedule,
      allowed_scopes: selectedTool.required_scopes,
    });
    setName('');
    await refresh();
  });

  return <section style={{ display: 'grid', gap: 10, fontSize: 12 }}>
    <h3>Фоновые задачи</h3>
    <form onSubmit={(event) => { event.preventDefault(); createTask(); }} style={{ display: 'grid', gap: 8 }}>
      <strong>Создать задачу</strong>
      {!tools.length && <p role="status">Нет доступных инструментов чтения R0 без scopes. Для этой задачи требования безопасности не позволяют назначить их автоматически.</p>}
      <input value={name} maxLength={120} onChange={(event) => setName(event.target.value)} placeholder="Название задачи" required />
      <select value={toolId} onChange={(event) => setToolId(event.target.value)}>
        {tools.map((tool) => <option key={tool.tool_id} value={tool.tool_id}>{tool.name} · {tool.tool_id}</option>)}
      </select>
      {selectedTool && <div>Безопасная задача чтения R0. Требуемые scopes: нет</div>}
      <textarea value={argsText} onChange={(event) => setArgsText(event.target.value)} aria-label="Аргументы JSON" rows={4} />
      <select value={scheduleType} onChange={(event) => setScheduleType(event.target.value as typeof scheduleType)}>
        <option value="immediate">При запуске планировщика</option>
        <option value="once">Один раз, Unix seconds</option>
        <option value="interval">Повторять через интервал, секунды</option>
      </select>
      {scheduleType !== 'immediate' && <input type="number" min="1" value={scheduleValue} onChange={(event) => setScheduleValue(event.target.value)} />}
      <button type="submit" disabled={busy || !name.trim() || !toolId}>Создать задачу</button>
    </form>
    <button disabled={busy} onClick={() => void run(refresh)}>Обновить список</button>
    {!tasks.length && <p>Задач пока нет.</p>}
    {tasks.map((task) => <article key={task.id} style={{ border: '1px solid var(--border-color)', padding: 8 }}>
      <strong>{task.name}</strong> · {task.state}
      <div>Расписание: {task.schedule.type}</div>
      {task.next_run_at != null && <div>Следующий запуск: {new Date(task.next_run_at * 1000).toLocaleString()}</div>}
      <details>
        <summary>История запусков ({task.history.length})</summary>
        {task.history.map((entry, index) => <p key={index}>
          {new Date(entry.started_at * 1000).toLocaleString()} · {entry.status} · {entry.message}
        </p>)}
      </details>
      <div style={{ display: 'flex', gap: 6, marginTop: 6 }}>
        {task.state === 'paused'
          ? <button disabled={busy} onClick={() => void run(() => backgroundTasks.resume(task.id))}>Продолжить</button>
          : !['cancelled', 'completed', 'needs_approval'].includes(task.state) &&
            <button disabled={busy} onClick={() => void run(() => backgroundTasks.pause(task.id))}>Пауза</button>}
        {!['cancelled', 'completed'].includes(task.state) && <button disabled={busy} onClick={() => {
          if (window.confirm('Отменить задачу?')) void run(() => backgroundTasks.cancel(task.id));
        }}>Отменить</button>}
      </div>
    </article>)}
    <div role="status">{message}</div>
  </section>;
}
