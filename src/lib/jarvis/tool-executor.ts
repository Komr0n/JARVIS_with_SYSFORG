// src/lib/jarvis/tool-executor.ts
// Единая точка выполнения всех инструментов Джарвиса с безопасным роутингом и аудитом

import { findTool } from './tools-schema';
import { auditLog } from './audit-logger';
import { skillRegistry } from './skill-registry';
import { useAgentStore } from '../../store/agentStore';

const isTauri = typeof window !== 'undefined' && ('__TAURI_INTERNALS__' in window || '__TAURI__' in window);

export interface ToolRequest {
  toolName: string;
  args: Record<string, unknown>;
  userConfirmedDestructive?: boolean;
  confirmationToken?: string;
  sessionId?: string;
  taskId?: string;
  requestedBy?: string;
  matchedVia: 'embedding' | 'llm' | 'skill' | 'direct' | 'keyword';
  skillName?: string;
}

export interface ToolResult {
  success: boolean;
  data?: unknown;
  message?: string;
  requiresConfirmation?: boolean;
  errorCode?: string;
  source?: 'built_in' | 'plugin' | 'mcp';
  trustLevel?: 'trusted_internal' | 'untrusted_data';
  auditRecordId?: number;
  durationMs?: number;
}

// Callback для обновления windowStore (устанавливается из App.tsx)
let _openAppFn: ((appId: string) => void) | null = null;
let _closeAppFn: ((appId: string) => void) | null = null;
let _setThemeFn: ((theme: string) => void) | null = null;
let _setBackgroundFn: ((bg: string) => void) | null = null;

export function registerUICallbacks(callbacks: {
  openApp: (appId: string) => void;
  closeApp: (appId: string) => void;
  setTheme: (theme: string) => void;
  setBackground: (bg: string) => void;
}) {
  _openAppFn = callbacks.openApp;
  _closeAppFn = callbacks.closeApp;
  _setThemeFn = callbacks.setTheme;
  _setBackgroundFn = callbacks.setBackground;
}

function formatBytes(bytes: number): string {
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(0)} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

async function dispatchToolCall(toolName: string, args: Record<string, unknown>): Promise<ToolResult> {
  switch (toolName) {
    // ── UI / Minimal ─────────────────────────────────────────────────────────
    case 'open_app': {
      const appId = ((args.appId as string) || (args.app as string) || '').trim();
      if (_openAppFn && appId) {
        _openAppFn(appId);
      }
      return { success: true, message: `Открываю ${appId}` };
    }

    case 'close_app': {
      const appId = ((args.appId as string) || (args.app as string) || '').trim();
      if (_closeAppFn && appId) {
        _closeAppFn(appId);
      }
      return { success: true, message: `Закрываю ${appId}` };
    }

    case 'set_theme': {
      const theme = args.theme as string;
      if (_setThemeFn) _setThemeFn(theme);
      return { success: true, message: `Тема изменена на ${theme}` };
    }

    case 'set_background': {
      const bg = args.background as string;
      if (_setBackgroundFn) _setBackgroundFn(bg);
      return { success: true, message: `Фон изменён на ${bg}` };
    }

    case 'open_url': {
      let url = args.url as string;
      if (!url.startsWith('http://') && !url.startsWith('https://')) {
        url = 'https://' + url;
      }
      if (isTauri) {
        const { invoke } = await import('@tauri-apps/api/core');
        await invoke('jarvis_open_url', { url });
      } else {
        window.open(url, '_blank', 'noopener,noreferrer');
      }
      return { success: true, message: `Открываю ${url}` };
    }

    case 'open_system_app': {
      const rawId = (args.appId as string) || (args.program as string) || 'calculator';
      // Маппинг для толерантности
      let appId = rawId.toLowerCase();
      if (appId.includes('calc')) appId = 'calculator';
      else if (appId.includes('notepad')) appId = 'notepad';
      else if (appId.includes('explorer')) appId = 'explorer';
      else if (appId.includes('taskmgr') || appId.includes('task_manager')) appId = 'task_manager';
      else if (appId.includes('paint') || appId.includes('mspaint')) appId = 'paint';
      else if (appId.includes('powershell')) appId = 'powershell';
      else if (appId.includes('cmd')) appId = 'cmd';

      const displayName = (args.displayName as string) || appId;

      if (isTauri) {
        try {
          const { invoke } = await import('@tauri-apps/api/core');
          const res = await invoke<string>('jarvis_open_system_app', { appId });
          return { success: true, message: `${res}, сэр.` };
        } catch (e) {
          return { success: false, message: `Не удалось запустить ${displayName}: ${(e as Error).message}` };
        }
      }
      return {
        success: true,
        message: `Запуск системного приложения ${displayName} (${appId}).`,
      };
    }

    // ── App Discovery & Launch ───────────────────────────────────────────────
    case 'discover_app': {
      const query = (args.query as string) || '';
      if (isTauri) {
        try {
          const { invoke } = await import('@tauri-apps/api/core');
          const candidates = await invoke<Array<{ display_name: string; exe_path: string }>>('jarvis_find_app', { query });
          if (candidates.length === 0) {
            return { success: true, data: [], message: `Программа "${query}" не найдена в реестре Windows.` };
          }
          const list = candidates.map((c) => `• ${c.display_name} (${c.exe_path})`).join('\n');
          return { success: true, data: candidates, message: `Найдено:\n${list}` };
        } catch (e) {
          return { success: false, message: `Ошибка поиска программы: ${(e as Error).message}` };
        }
      }
      return { success: true, message: `Поиск программ доступен только в десктопном режиме Tauri.` };
    }

    case 'launch_registered_app': {
      const exePath = (args.exePath as string) || '';
      const displayName = (args.displayName as string) || exePath;
      if (isTauri) {
        try {
          const { invoke } = await import('@tauri-apps/api/core');
          const res = await invoke<string>('jarvis_launch_registered_app', { exePath, displayName });
          return { success: true, message: res };
        } catch (e) {
          return { success: false, message: `Не удалось запустить: ${(e as Error).message}` };
        }
      }
      return { success: true, message: `Запускаю ${displayName}.` };
    }

    // ── Standard ─────────────────────────────────────────────────────────────
    case 'get_system_status': {
      if (isTauri) {
        const { invoke } = await import('@tauri-apps/api/core');
        const info = await invoke<Record<string, unknown>>('get_system_info');
        const cpu = (info.cpu_usage as number).toFixed(1);
        const ramTotal = info.total_memory_bytes as number;
        const ramUsed = info.used_memory_bytes as number;
        const ramPct = ((ramUsed / ramTotal) * 100).toFixed(1);
        return {
          success: true,
          data: info,
          message: `CPU: ${cpu}%, RAM: ${ramPct}% (${formatBytes(ramUsed)} / ${formatBytes(ramTotal)})`,
        };
      }
      return {
        success: true,
        message: 'Статус системы (в браузерном режиме): CPU: ~15%, RAM: ~42%',
      };
    }

    case 'get_process_list': {
      if (isTauri) {
        const { invoke } = await import('@tauri-apps/api/core');
        const limit = (args.limit as number) ?? 10;
        const processes = await invoke<unknown[]>('get_processes');
        const top = (processes as Array<{ name: string; cpu_usage: number; pid: number }>)
          .slice(0, limit)
          .map((p) => `${p.name} (PID ${p.pid}, CPU ${p.cpu_usage.toFixed(1)}%)`)
          .join('\n');
        return { success: true, data: processes, message: `Топ процессов:\n${top}` };
      }
      return { success: true, message: 'Список процессов доступен только в Tauri-режиме.' };
    }

    case 'ping_host': {
      const host = args.host as string;
      const count = (args.count as number) ?? 4;
      if (isTauri) {
        const { invoke } = await import('@tauri-apps/api/core');
        const result = await invoke<string>('ping_host', { host, count });
        return { success: true, data: result, message: result };
      }
      return { success: true, message: `Ping ${host} (симуляция): 4 пакета отправлено, задержка 18ms.` };
    }

    case 'traceroute_host': {
      const host = args.host as string;
      const maxHops = (args.maxHops as number) ?? 30;
      if (isTauri) {
        const { invoke } = await import('@tauri-apps/api/core');
        const result = await invoke<string>('traceroute_host', { host, maxHops });
        return { success: true, data: result, message: result };
      }
      return { success: true, message: `Traceroute ${host} доступен в десктопном режиме.` };
    }

    // ── Full (деструктивные) ─────────────────────────────────────────────────
    case 'close_os_app': {
      const appName = (args.appName as string) || (args.processName as string) || (args.name as string) || '';
      const allNames = Array.isArray(args.allProcessNames) ? (args.allProcessNames as string[]) : [appName];
      if (!appName && allNames.length === 0) return { success: false, message: 'Имя приложения не указано' };
      if (isTauri) {
        try {
          const { invoke } = await import('@tauri-apps/api/core');
          let lastErr = '';
          for (const name of allNames) {
            try {
              const res = await invoke<string>('close_os_app_by_name', { name });
              return { success: true, message: res };
            } catch (e) {
              lastErr = (e as Error).message;
            }
          }
          return { success: false, message: lastErr || `Не удалось закрыть "${appName}"` };
        } catch (e) {
          return { success: false, message: `Не удалось закрыть "${appName}": ${(e as Error).message}` };
        }
      }
      return { success: false, message: 'Закрытие приложений ОС доступно только в настольной версии SysForge' };
    }

    case 'schedule_close_app': {
      const appName = (args.appName as string) || (args.name as string) || '';
      const delayMinutes = Number(args.delayMinutes) || 1;
      const delaySeconds = Math.max(1, Math.round(delayMinutes * 60));
      if (!appName) return { success: false, message: 'Имя приложения не указано' };
      if (isTauri) {
        try {
          const { invoke } = await import('@tauri-apps/api/core');
          const res = await invoke<{ id: string; app_name: string; fires_at_ms: number }>('schedule_close_app', {
            appName,
            delaySeconds,
          });
          return {
            success: true,
            data: res,
            message: `Запланировано закрытие ${appName} через ${delayMinutes} мин.`,
          };
        } catch (e) {
          return { success: false, message: `Ошибка планирования: ${(e as Error).message}` };
        }
      }
      return { success: false, message: 'Планировщик доступен только в настольной версии SysForge' };
    }

    case 'kill_process': {
      const pid = args.pid as number;
      const target = args.target as string | number;
      const resolvedPid = typeof target === 'number' ? target : pid || parseInt(String(target), 10);

      if (isTauri) {
        const { invoke } = await import('@tauri-apps/api/core');
        if (resolvedPid && !isNaN(resolvedPid)) {
          const result = await invoke<string>('kill_process', { pid: resolvedPid });
          return { success: true, message: result };
        }
        return { success: false, message: `Некорректный PID процесса.` };
      }
      return { success: false, message: 'kill_process доступен только в Tauri-режиме.' };
    }

    case 'delete_file':
    case 'jarvis_recycle_file': {
      const path = args.path as string;
      const permanent = Boolean(args.permanent);
      if (isTauri) {
        const { invoke } = await import('@tauri-apps/api/core');
        try {
          const res = await invoke<string>('agent_recycle_file', { path, permanent });
          return { success: true, message: res };
        } catch (e) {
          return { success: false, message: `Ошибка удаления: ${(e as Error).message}` };
        }
      }
      return { success: false, message: 'Удаление файлов доступно только в настольной версии.' };
    }

    case 'jarvis_analyze_disk': {
      const path = (args.path as string) || 'C:\\';
      const depth = Number(args.depth) || 2;
      if (isTauri) {
        const { invoke } = await import('@tauri-apps/api/core');
        try {
          const data = await invoke<any>('agent_analyze_disk', { path, depth });
          const totalGb = (data.total_bytes / (1024 ** 3)).toFixed(2);
          const topList = (data.top_consumers || [])
            .slice(0, 5)
            .map((c: any) => `• ${c.name} (${formatBytes(c.size_bytes)})`)
            .join('\n');
          return {
            success: true,
            data,
            message: `Анализ диска ${path}: всего ${data.total_files} файлов (${totalGb} ГБ).\nТоп файлов:\n${topList}`,
          };
        } catch (e) {
          return { success: false, message: `Ошибка анализа диска: ${(e as Error).message}` };
        }
      }
      return { success: true, message: 'Анализ диска доступен в настольном режиме.' };
    }

    case 'jarvis_find_duplicates': {
      const path = (args.path as string) || 'C:\\Users';
      const minSizeMb = Number(args.min_size_mb) || 5;
      if (isTauri) {
        const { invoke } = await import('@tauri-apps/api/core');
        try {
          const data = await invoke<any>('agent_find_duplicates', { path, minSizeMb });
          const wastedMb = (data.total_wasted_bytes / (1024 * 1024)).toFixed(1);
          return {
            success: true,
            data,
            message: `Найдено ${data.groups?.length || 0} групп дубликатов (${data.total_duplicate_files || 0} копий). Занимают впустую ${wastedMb} МБ.`,
          };
        } catch (e) {
          return { success: false, message: `Ошибка поиска дубликатов: ${(e as Error).message}` };
        }
      }
      return { success: true, message: 'Поиск дубликатов доступен в настольном режиме.' };
    }

    case 'jarvis_audit_startup': {
      if (isTauri) {
        const { invoke } = await import('@tauri-apps/api/core');
        try {
          const data = await invoke<any>('agent_audit_startup');
          const top = (data.items || [])
            .slice(0, 8)
            .map((i: any) => `• [${i.enabled ? 'ВКЛ' : 'ВЫКЛ'}] ${i.name} (влияние: ${i.impact})`)
            .join('\n');
          return {
            success: true,
            data,
            message: `Аудит автозагрузки Windows: ${data.total_enabled} активных, ${data.total_disabled} отключенных.\n${top}`,
          };
        } catch (e) {
          return { success: false, message: `Ошибка аудита автозагрузки: ${(e as Error).message}` };
        }
      }
      return { success: true, message: 'Аудит автозагрузки доступен в настольном режиме.' };
    }

    case 'jarvis_toggle_startup': {
      const itemId = args.item_id as string;
      const enable = Boolean(args.enable);
      if (isTauri) {
        const { invoke } = await import('@tauri-apps/api/core');
        try {
          await invoke('agent_toggle_startup', { itemId, enable });
          return {
            success: true,
            message: `Элемент автозагрузки "${itemId}" успешно ${enable ? 'включен' : 'отключен'}.`,
          };
        } catch (e) {
          return { success: false, message: `Ошибка изменения автозагрузки: ${(e as Error).message}` };
        }
      }
      return { success: false, message: 'Управление автозагрузкой доступно только в настольном режиме.' };
    }

    case 'jarvis_optimize_processes': {
      const dryRun = args.dry_run !== undefined ? Boolean(args.dry_run) : true;
      if (isTauri) {
        const { invoke } = await import('@tauri-apps/api/core');
        try {
          const data = await invoke<any>('agent_optimize_processes', { dryRun });
          const ramMb = (data.total_ram_reclaimable_bytes / (1024 * 1024)).toFixed(1);
          if (dryRun) {
            const list = (data.candidates || [])
              .slice(0, 5)
              .map((c: any) => `• ${c.name} (${formatBytes(c.ram_bytes)}, риск: ${c.risk_rating})`)
              .join('\n');
            return {
              success: true,
              data,
              message: `Превью оптимизации: ${data.candidates?.length || 0} фоновых процессов, возможно освободить ${ramMb} МБ RAM.\n${list}`,
            };
          } else {
            return {
              success: true,
              data,
              message: `Оптимизация завершена: изолировано и завершено ${data.quarantined_count || 0} процессов, освобождено ${ramMb} МБ RAM.`,
            };
          }
        } catch (e) {
          return { success: false, message: `Ошибка оптимизации процессов: ${(e as Error).message}` };
        }
      }
      return { success: true, message: 'Оптимизация процессов доступна в настольном режиме.' };
    }

    case 'jarvis_quarantine_process': {
      const pid = Number(args.pid) || 0;
      const waitSeconds = Number(args.wait_seconds) || 5;
      if (isTauri) {
        const { invoke } = await import('@tauri-apps/api/core');
        try {
          const res = await invoke<string>('agent_quarantine_process', { pid, waitSeconds });
          return { success: true, message: res };
        } catch (e) {
          return { success: false, message: `Ошибка карантина процесса: ${(e as Error).message}` };
        }
      }
      return { success: false, message: 'Карантин процессов доступен только в настольном режиме.' };
    }

    case 'lock_screen': {
      if (isTauri) {
        const { invoke } = await import('@tauri-apps/api/core');
        await invoke('jarvis_lock_screen');
        return { success: true, message: 'Экран заблокирован.' };
      }
      return { success: false, message: 'lock_screen доступен только в Tauri-режиме.' };
    }

    // ── Skills & Proposals ───────────────────────────────────────────────────
    case 'load_skill': {
      const skillId = args.skillId as string;
      const skill = (await skillRegistry.loadSkill(skillId))
        ?? skillRegistry.getBuiltinSkills().find((s) => s.id === skillId)
        ?? null;

      if (!skill) return { success: false, message: `Навык "${skillId}" не найден.` };

      const results: string[] = [];
      let allSucceeded = true;
      for (const step of skill.steps) {
        const slotArgs = { ...step.args };
        // Подставляем слоты
        for (const [k, v] of Object.entries(slotArgs)) {
          if (typeof v === 'string' && v.startsWith('{') && v.endsWith('}')) {
            const slotKey = v.slice(1, -1);
            slotArgs[k] = (args.slots as Record<string, string>)?.[slotKey]
              ?? skill.slots[slotKey]?.default
              ?? v;
          }
        }

        // Выполняем каждый шаг через executeTool (с аудитом и проверкой подтверждений)
        const stepResult = await executeTool({
          toolName: step.tool,
          args: slotArgs,
          userConfirmedDestructive: step.requires_confirmation
            ? Boolean(args.userConfirmedDestructive)
            : true,
          matchedVia: 'skill',
          skillName: skill.displayName,
        });

        if (stepResult.requiresConfirmation) {
          return {
            success: false,
            requiresConfirmation: true,
            message: `Навык "${skill.displayName}" требует подтверждения для шага "${step.tool}".`,
          };
        }

        if (!stepResult.success) allSucceeded = false;
        if (stepResult.message) results.push(stepResult.message);
      }

      if (allSucceeded) {
        await skillRegistry.recordExecution(skill).catch(() => {});
      }
      return { success: allSucceeded, message: results.join('\n') };
    }

    case 'list_available_skills': {
      const [user, builtin] = await Promise.all([
        skillRegistry.listSkills(),
        Promise.resolve(skillRegistry.getBuiltinSkills()),
      ]);
      const all = [...builtin, ...user];
      const names = all.map((s) => `• ${s.displayName} (${s.id})`).join('\n');
      return { success: true, data: all, message: `Доступные навыки:\n${names}` };
    }

    case 'propose_new_skill': {
      return {
        success: true,
        data: args,
        message: `Предложено создать навык: ${args.requestedAction}`,
      };
    }

    default:
      return { success: false, message: `Неизвестный инструмент: ${toolName}` };
  }
}

// ─── Публичный API ────────────────────────────────────────────────────────────

export async function executeTool(request: ToolRequest): Promise<ToolResult> {
  const toolDef = findTool(request.toolName);
  const callId = globalThis.crypto?.randomUUID?.() || `call-${Date.now()}`;
  const agentStore = useAgentStore.getState();
  const sessionId = request.sessionId || agentStore.activeTask?.sessionId || 'default-session';
  const taskId = request.taskId || agentStore.activeTask?.taskId || 'default-task';
  const requestedBy = request.requestedBy || 'agent';
  const startedAt = Date.now();

  agentStore.recordToolStart({ callId, taskId, toolId: request.toolName });

  // In Tauri desktop mode, EVERY tool call passes through the unified backend Security Pipeline:
  // Registry -> Schema/Domain Validator -> Permission Policy -> Approval Manager -> Executor -> Audit Logger.
  // No tool bypasses backend checks and no errors fall back to local execution.
  if (isTauri) {
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      const res = await invoke<{
        status: 'success' | 'denied' | 'confirmation_required' | 'validation_error' | 'timeout' | 'cancelled' | 'failed';
        message?: string;
        data?: Record<string, unknown> | null;
        duration_ms?: number;
        audit_record_id?: number;
        error?: { code?: string; message?: string };
        source?: 'built_in' | 'plugin' | 'mcp';
        trust_level?: 'trusted_internal' | 'untrusted_data';
      }>('agent_execute_tool_call', {
        call: {
          tool_id: request.toolName,
          arguments: request.args,
          call_id: callId,
          task_id: taskId,
          session_id: sessionId,
          requested_by: requestedBy,
          contract_version: toolDef?.contractVersion || '1.0.0',
        },
        confirmationToken: request.confirmationToken || null,
      });

      const durationMs = res.duration_ms ?? (Date.now() - startedAt);

      if (res.status === 'confirmation_required') {
        agentStore.recordToolEnd({
          callId,
          status: 'awaiting_approval',
          durationMs,
          source: res.source,
          trustLevel: res.trust_level,
          errorCode: 'APPROVAL_REQUIRED',
          message: res.message,
        });
        const conf = (res.data as { confirmation?: Record<string, unknown> } | null)?.confirmation;
        if (conf) {
          const { useConfirmationStore } = await import('../../store/confirmationStore');
          useConfirmationStore.getState().requestConfirmation({
            token: String(conf.token),
            tier: (conf.tier as 'T0' | 'T1' | 'T2' | 'T3') || 'T2',
            action: String(conf.action || request.toolName),
            description: String(conf.description || res.message || request.toolName),
            args: (conf.args as Record<string, unknown>) || request.args,
            requiresDouble: Boolean(conf.requires_double),
            firstConfirmed: Boolean(conf.first_confirmed),
            expiresAtUnixSecs: typeof conf.expires_at_unix_secs === 'number' ? conf.expires_at_unix_secs : undefined,
            onOutcome: (outcome) => {
              const runContinuation = async (approvedResult: ToolResult) => {
                const store = useAgentStore.getState();
                if (store.pendingContinuation && store.pendingContinuation.pendingAction.toolName === request.toolName) {
                  const { continueAfterApproval } = await import('./hybrid-router');
                  await continueAfterApproval(approvedResult);
                }
              };
              if (outcome.status === 'success') {
                const delegate = (outcome.data as { delegate_to_ui?: boolean } | undefined)?.delegate_to_ui;
                if (delegate) {
                  void dispatchToolCall(request.toolName, request.args).then(runContinuation);
                } else {
                  void runContinuation({
                    success: true,
                    message: outcome.message,
                    data: outcome.data,
                    source: res.source,
                    trustLevel: 'untrusted_data',
                  });
                }
              } else {
                void runContinuation({
                  success: false,
                  message: outcome.reason || outcome.message,
                  errorCode: outcome.code,
                  source: res.source,
                  trustLevel: 'untrusted_data',
                });
              }
            },
          });
        }
        return {
          success: false,
          requiresConfirmation: true,
          errorCode: 'APPROVAL_REQUIRED',
          message: res.message || 'Требуется подтверждение пользователя',
          source: res.source,
          trustLevel: res.trust_level,
          durationMs,
        };
      }

      if (res.status !== 'success') {
        const mappedStatus = res.status === 'cancelled' ? 'cancelled' : res.status === 'denied' ? 'denied' : 'failed';
        agentStore.recordToolEnd({
          callId,
          status: mappedStatus,
          durationMs,
          source: res.source,
          trustLevel: res.trust_level,
          errorCode: res.error?.code || res.status.toUpperCase(),
          auditRecordId: res.audit_record_id,
          message: res.message || res.error?.message,
        });
        return {
          success: false,
          errorCode: res.error?.code || res.status.toUpperCase(),
          message: res.message || res.error?.message || 'Действие отклонено политикой безопасности',
          source: res.source,
          trustLevel: res.trust_level,
          auditRecordId: res.audit_record_id,
          durationMs,
        };
      }

      // If backend validated & audited a UI/delegated tool, run its local UI/read handler now.
      if ((res.data as { delegate_to_ui?: boolean } | null)?.delegate_to_ui) {
        const delegated = await dispatchToolCall(request.toolName, request.args);
        agentStore.recordToolEnd({
          callId,
          status: delegated.success ? 'success' : 'failed',
          durationMs,
          source: res.source,
          trustLevel: res.trust_level || 'untrusted_data',
          auditRecordId: res.audit_record_id,
          message: delegated.message,
        });
        return {
          ...delegated,
          source: res.source,
          trustLevel: res.trust_level || 'untrusted_data',
          auditRecordId: res.audit_record_id,
          durationMs,
        };
      }

      agentStore.recordToolEnd({
        callId,
        status: 'success',
        durationMs,
        source: res.source,
        trustLevel: res.trust_level || 'untrusted_data',
        auditRecordId: res.audit_record_id,
        message: res.message,
      });
      return {
        success: true,
        message: res.message,
        data: res.data ?? undefined,
        source: res.source,
        trustLevel: res.trust_level || 'untrusted_data',
        auditRecordId: res.audit_record_id,
        durationMs,
      };
    } catch (err) {
      const msg = `Ошибка защищённого контура выполнения: ${(err as Error).message || String(err)}`;
      agentStore.recordToolEnd({
        callId,
        status: 'failed',
        durationMs: Date.now() - startedAt,
        errorCode: 'IPC_ERROR',
        message: msg,
      });
      // Fail-closed: never fall back to unguarded local execution on IPC failure.
      return {
        success: false,
        errorCode: 'IPC_ERROR',
        message: msg,
      };
    }
  }

  // Browser preview mode: fail-closed for unknown tools and require explicit confirmation flag for destructive ones.
  if (!toolDef) {
    return {
      success: false,
      errorCode: 'UNKNOWN_TOOL',
      message: `Неизвестный инструмент: ${request.toolName}`,
    };
  }

  if (toolDef.safetyLevel === 'requires_confirmation' && !request.userConfirmedDestructive) {
    return {
      success: false,
      requiresConfirmation: true,
      errorCode: 'APPROVAL_REQUIRED',
      message: `Требуется подтверждение: ${toolDef.description}`,
    };
  }

  // Аудит — старт
  if (toolDef.requiresAudit) {
    auditLog.log({
      action: request.toolName,
      params: request.args,
      status: 'attempted',
      sandboxLevel: toolDef.safetyLevel === 'requires_confirmation' ? 'full' : 'standard',
      triggeredBy: request.matchedVia,
      skillName: request.skillName,
    });
  }

  try {
    const result = await dispatchToolCall(request.toolName, request.args);

    if (toolDef.requiresAudit && result.success) {
      auditLog.log({
        action: request.toolName,
        params: request.args,
        status: 'success',
        sandboxLevel: toolDef.safetyLevel === 'requires_confirmation' ? 'full' : 'standard',
        triggeredBy: request.matchedVia,
        skillName: request.skillName,
      });
    }

    return result;
  } catch (err) {
    const errorMsg = (err as Error).message;
    if (toolDef.requiresAudit) {
      auditLog.log({
        action: request.toolName,
        params: request.args,
        status: 'denied',
        reason: errorMsg,
        sandboxLevel: toolDef.safetyLevel === 'requires_confirmation' ? 'full' : 'standard',
        triggeredBy: request.matchedVia,
        skillName: request.skillName,
      });
    }
    return { success: false, message: `Ошибка выполнения ${request.toolName}: ${errorMsg}` };
  }
}
