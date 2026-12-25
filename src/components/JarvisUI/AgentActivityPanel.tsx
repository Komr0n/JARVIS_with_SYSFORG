import { useState } from 'react';
import { useAgentStore, PlanStep, ToolExecutionEntry } from '../../store/agentStore';

interface AgentActivityPanelProps {
  onCancelActive?: () => void;
  onClose: () => void;
}

const isTauri =
  typeof window !== 'undefined' && ('__TAURI_INTERNALS__' in window || '__TAURI__' in window);

const STEP_BADGE: Record<PlanStep['status'], { icon: string; color: string; label: string }> = {
  pending: { icon: '○', color: '#8b949e', label: 'ожидание' },
  running: { icon: '◔', color: '#38bdf8', label: 'выполняется' },
  awaiting_approval: { icon: '🛡️', color: '#f59e0b', label: 'подтверждение' },
  completed: { icon: '✓', color: '#34d399', label: 'готово' },
  failed: { icon: '✕', color: '#f87171', label: 'ошибка' },
  cancelled: { icon: '⊘', color: '#94a3b8', label: 'отменено' },
};

const TOOL_STATUS_COLOR: Record<ToolExecutionEntry['status'], string> = {
  running: '#38bdf8',
  success: '#34d399',
  denied: '#f87171',
  awaiting_approval: '#f59e0b',
  cancelled: '#94a3b8',
  failed: '#ef4444',
};

export function AgentActivityPanel({ onCancelActive, onClose }: AgentActivityPanelProps) {
  const { activeTask, events, toolHistory, clearHistory } = useAgentStore((s) => ({
    activeTask: s.activeTask,
    events: s.events,
    toolHistory: s.toolHistory,
    clearHistory: s.clearHistory,
  }));

  const [tab, setTab] = useState<'plan' | 'tools' | 'events'>('plan');
  const [auditStatus, setAuditStatus] = useState<{
    valid: boolean;
    corrupted: boolean;
    entry_count: number;
    persistent: boolean;
  } | null>(null);
  const [auditError, setAuditError] = useState<string | null>(null);

  const checkAudit = async () => {
    setAuditError(null);
    if (!isTauri) {
      setAuditError('Проверка журнала доступна только в настольной версии.');
      return;
    }
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      const status = await invoke<{
        valid: boolean;
        corrupted: boolean;
        entry_count: number;
        persistent: boolean;
      }>('agent_get_audit_integrity_status');
      setAuditStatus(status);
    } catch (e) {
      setAuditError((e as Error).message);
    }
  };

  const isRunning = activeTask
    ? !['completed', 'failed', 'cancelled', 'timed_out'].includes(activeTask.stage)
    : false;

  return (
    <div
      style={{
        borderBottom: '1px solid var(--border-color)',
        background: 'rgba(6, 9, 15, 0.96)',
        padding: '8px 10px',
        fontSize: 10,
        display: 'flex',
        flexDirection: 'column',
        gap: 6,
        maxHeight: 220,
        flexShrink: 0,
      }}
    >
      {/* Panel header */}
      <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
        <span style={{ color: '#00d4ff', fontWeight: 700, letterSpacing: 0.6 }}>⚡ ОРКЕСТРАЦИЯ</span>
        <div style={{ display: 'flex', gap: 3, marginLeft: 4 }}>
          {(['plan', 'tools', 'events'] as const).map((t) => (
            <button
              key={t}
              onClick={() => setTab(t)}
              style={{
                background: tab === t ? 'rgba(0,212,255,0.18)' : 'transparent',
                border: `1px solid ${tab === t ? 'rgba(0,212,255,0.45)' : 'var(--border-color)'}`,
                color: tab === t ? '#00d4ff' : 'var(--text-muted)',
                borderRadius: 3,
                padding: '1px 6px',
                fontSize: 9,
                cursor: 'pointer',
              }}
            >
              {t === 'plan' ? `План (${activeTask?.steps.length ?? 0})` : t === 'tools' ? `Tools (${toolHistory.length})` : `События (${events.length})`}
            </button>
          ))}
        </div>
        <div style={{ flex: 1 }} />
        <button
          onClick={checkAudit}
          style={{
            background: 'transparent',
            border: '1px solid var(--border-color)',
            color: auditStatus ? (auditStatus.valid ? '#34d399' : '#f87171') : 'var(--text-muted)',
            borderRadius: 3,
            padding: '1px 5px',
            fontSize: 9,
            cursor: 'pointer',
          }}
          title="Проверить целостность Blake3-журнала аудита"
        >
          {auditStatus ? (auditStatus.valid ? `Аудит ✓ (${auditStatus.entry_count})` : 'Аудит ⚠') : 'Аудит'}
        </button>
        <button
          onClick={clearHistory}
          style={{ background: 'transparent', border: 'none', color: 'var(--text-muted)', fontSize: 10, cursor: 'pointer' }}
          title="Очистить историю событий"
        >
          🧹
        </button>
        <button
          onClick={onClose}
          style={{ background: 'transparent', border: 'none', color: 'var(--text-muted)', fontSize: 11, cursor: 'pointer' }}
        >
          ✕
        </button>
      </div>

      {auditError && (
        <div style={{ color: '#f87171', fontSize: 9 }}>{auditError}</div>
      )}

      {/* Active task bar */}
      {activeTask && (
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            gap: 6,
            padding: '4px 6px',
            borderRadius: 4,
            background: 'rgba(255,255,255,0.03)',
            border: '1px solid rgba(255,255,255,0.08)',
          }}
        >
          <span style={{ color: isRunning ? '#38bdf8' : 'var(--text-muted)', fontWeight: 700 }}>
            {activeTask.stage}
          </span>
          <span style={{ color: 'var(--text-muted)' }}>· шаг {activeTask.round + 1}</span>
          <span
            style={{
              flex: 1,
              overflow: 'hidden',
              textOverflow: 'ellipsis',
              whiteSpace: 'nowrap',
              color: 'var(--text-primary)',
            }}
          >
            {activeTask.prompt}
          </span>
          {isRunning && (
            <button
              onClick={onCancelActive}
              style={{
                background: 'rgba(239,68,68,0.18)',
                border: '1px solid rgba(239,68,68,0.45)',
                color: '#f87171',
                borderRadius: 3,
                padding: '1px 6px',
                fontSize: 9,
                cursor: 'pointer',
              }}
            >
              Стоп
            </button>
          )}
        </div>
      )}

      {/* Content area */}
      <div style={{ overflowY: 'auto', display: 'flex', flexDirection: 'column', gap: 3, maxHeight: 130 }}>
        {tab === 'plan' && (
          activeTask && activeTask.steps.length > 0 ? (
            activeTask.steps.map((step) => {
              const badge = STEP_BADGE[step.status];
              return (
                <div
                  key={step.id}
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    gap: 6,
                    padding: '2px 4px',
                    borderRadius: 3,
                    background: 'rgba(255,255,255,0.02)',
                  }}
                >
                  <span style={{ color: badge.color, fontWeight: 700 }}>{badge.icon}</span>
                  <span style={{ color: 'var(--text-primary)', fontWeight: 600 }}>{step.toolName}</span>
                  <span style={{ color: badge.color, fontSize: 9 }}>{badge.label}</span>
                  {step.detail && (
                    <span
                      style={{
                        flex: 1,
                        overflow: 'hidden',
                        textOverflow: 'ellipsis',
                        whiteSpace: 'nowrap',
                        color: 'var(--text-muted)',
                        fontSize: 9,
                      }}
                    >
                      {step.detail}
                    </span>
                  )}
                </div>
              );
            })
          ) : (
            <div style={{ color: 'var(--text-muted)', fontSize: 9.5, padding: '4px 2px' }}>
              Шаги плана появятся при вызове инструментов.
            </div>
          )
        )}

        {tab === 'tools' && (
          toolHistory.length > 0 ? (
            [...toolHistory].reverse().map((entry) => (
              <div
                key={entry.callId}
                style={{
                  display: 'flex',
                  flexDirection: 'column',
                  gap: 1,
                  padding: '3px 5px',
                  borderRadius: 3,
                  background: 'rgba(255,255,255,0.02)',
                  borderLeft: `2px solid ${TOOL_STATUS_COLOR[entry.status]}`,
                }}
              >
                <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                  <span style={{ color: 'var(--text-primary)', fontWeight: 600 }}>{entry.toolId}</span>
                  <span style={{ color: TOOL_STATUS_COLOR[entry.status], fontSize: 9 }}>{entry.status}</span>
                  {entry.durationMs !== undefined && (
                    <span style={{ color: 'var(--text-muted)', fontSize: 8.5 }}>{entry.durationMs}ms</span>
                  )}
                  {entry.auditRecordId !== undefined && (
                    <span style={{ color: '#a78bfa', fontSize: 8.5 }}>#{entry.auditRecordId}</span>
                  )}
                  {entry.trustLevel && (
                    <span style={{ color: '#fbbf24', fontSize: 8.5, marginLeft: 'auto' }}>{entry.trustLevel}</span>
                  )}
                </div>
                {(entry.errorCode || entry.message) && (
                  <div
                    style={{
                      color: 'var(--text-muted)',
                      fontSize: 9,
                      overflow: 'hidden',
                      textOverflow: 'ellipsis',
                      whiteSpace: 'nowrap',
                    }}
                  >
                    {entry.errorCode ? `[${entry.errorCode}] ` : ''}{entry.message}
                  </div>
                )}
              </div>
            ))
          ) : (
            <div style={{ color: 'var(--text-muted)', fontSize: 9.5, padding: '4px 2px' }}>
              История вызовов инструментов пуста.
            </div>
          )
        )}

        {tab === 'events' && (
          events.length > 0 ? (
            [...events].reverse().slice(0, 30).map((evt) => (
              <div
                key={evt.id}
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  gap: 6,
                  fontSize: 9,
                  color: 'var(--text-muted)',
                }}
              >
                <span>{new Date(evt.timestamp).toLocaleTimeString('en-US', { hour12: false })}</span>
                <span style={{ color: '#38bdf8', flexShrink: 0 }}>{evt.type}</span>
                <span style={{ flex: 1, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', color: 'var(--text-primary)' }}>
                  {evt.message}
                </span>
              </div>
            ))
          ) : (
            <div style={{ color: 'var(--text-muted)', fontSize: 9.5, padding: '4px 2px' }}>
              Событий пока нет.
            </div>
          )
        )}
      </div>
    </div>
  );
}
