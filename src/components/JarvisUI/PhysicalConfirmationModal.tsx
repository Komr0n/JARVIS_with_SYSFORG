import React from 'react';
import { useConfirmationStore } from '../../store/confirmationStore';

export const PhysicalConfirmationModal: React.FC = () => {
  const { pending, confirmAction, cancelAction } = useConfirmationStore();

  if (!pending) return null;

  const isT3 = pending.tier === 'T3';
  const isStep2 = isT3 && pending.firstConfirmed;

  return (
    <div
      style={{
        position: 'fixed',
        inset: 0,
        zIndex: 9999,
        background: 'rgba(0, 0, 0, 0.82)',
        backdropFilter: 'blur(8px)',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
        fontFamily: 'var(--font-mono, monospace)',
      }}
    >
      <div
        style={{
          background: '#0d1117',
          border: `2px solid ${isT3 ? '#ef4444' : '#f59e0b'}`,
          boxShadow: isT3 ? '0 0 35px rgba(239, 68, 68, 0.45)' : '0 0 35px rgba(245, 158, 11, 0.35)',
          borderRadius: 10,
          padding: 24,
          maxWidth: 520,
          width: '90%',
          color: '#e6edf3',
        }}
      >
        {/* Header */}
        <div style={{ display: 'flex', alignItems: 'center', gap: 10, marginBottom: 16 }}>
          <span style={{ fontSize: 24 }}>{isT3 ? '🚨' : '🛡️'}</span>
          <div>
            <div
              style={{
                fontSize: 14,
                fontWeight: 700,
                color: isT3 ? '#ef4444' : '#f59e0b',
                letterSpacing: 1,
              }}
            >
              {isT3
                ? isStep2
                  ? 'ДВОЙНОЕ ПОДТВЕРЖДЕНИЕ (ШАГ 2 ИЗ 2)'
                  : 'КРИТИЧЕСКОЕ ДЕЙСТВИЕ T3 (ШАГ 1 ИЗ 2)'
                : 'ПОДТВЕРЖДЕНИЕ ДЕЙСТВИЯ T2'}
            </div>
            <div style={{ fontSize: 11, color: '#8b949e' }}>
              Физическая верификация безопасности Jarvis
            </div>
          </div>
        </div>

        {/* Warning alert about voice forgery prevention */}
        <div
          style={{
            background: 'rgba(239, 68, 68, 0.1)',
            border: '1px solid rgba(239, 68, 68, 0.3)',
            borderRadius: 6,
            padding: '8px 12px',
            fontSize: 11,
            color: '#f87171',
            marginBottom: 16,
            lineHeight: 1.4,
          }}
        >
          🔒 <strong>Внимание:</strong> Голосовые команды заблокированы для защиты от подделки звука через динамики.
          Подтверждение принимается <strong>только физическим кликом мыши</strong>.
        </div>

        {/* Action Description */}
        <div style={{ marginBottom: 16 }}>
          <div style={{ fontSize: 12, color: '#8b949e', marginBottom: 4 }}>Действие:</div>
          <div style={{ fontSize: 13, fontWeight: 600, color: '#ffffff' }}>
            {pending.description || pending.action}
          </div>
          {pending.args && Object.keys(pending.args).length > 0 && (
            <pre
              style={{
                background: '#161b22',
                padding: '8px 12px',
                borderRadius: 6,
                fontSize: 11,
                overflowX: 'auto',
                marginTop: 8,
                color: '#58a6ff',
                border: '1px solid #30363d',
              }}
            >
              {JSON.stringify(pending.args, null, 2)}
            </pre>
          )}
        </div>

        {/* Actions buttons */}
        <div style={{ display: 'flex', gap: 10, justifyContent: 'flex-end', marginTop: 20 }}>
          <button
            onClick={() => cancelAction()}
            style={{
              padding: '8px 18px',
              borderRadius: 6,
              background: '#21262d',
              border: '1px solid #30363d',
              color: '#c9d1d9',
              cursor: 'pointer',
              fontSize: 12,
              fontWeight: 600,
            }}
          >
            ❌ Отклонить
          </button>
          <button
            onClick={() => confirmAction()}
            style={{
              padding: '8px 20px',
              borderRadius: 6,
              background: isT3 ? '#dc2626' : '#d97706',
              border: 'none',
              color: '#ffffff',
              cursor: 'pointer',
              fontSize: 12,
              fontWeight: 700,
              boxShadow: '0 2px 8px rgba(0,0,0,0.5)',
            }}
          >
            {isStep2 ? '⚠️ Окончательно подтвердить (клик)' : '✅ Подтвердить кликом'}
          </button>
        </div>
      </div>
    </div>
  );
};
