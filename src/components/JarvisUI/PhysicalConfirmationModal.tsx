import React, { useEffect, useState } from 'react';
import { useConfirmationStore } from '../../store/confirmationStore';

function extractTargetResource(args: Record<string, unknown> | undefined): string | null {
  if (!args) return null;
  for (const key of ['path', 'exePath', 'item_id', 'pid', 'appName', 'url', 'target']) {
    const val = args[key];
    if (val !== undefined && val !== null && String(val).trim() !== '') {
      return `${key}: ${String(val)}`;
    }
  }
  return null;
}

export const PhysicalConfirmationModal: React.FC = () => {
  const { pending, lastError, confirmAction, cancelAction } = useConfirmationStore();
  const [nowSec, setNowSec] = useState(() => Math.floor(Date.now() / 1000));

  useEffect(() => {
    if (!pending?.expiresAtUnixSecs) return;
    setNowSec(Math.floor(Date.now() / 1000));
    const timer = window.setInterval(() => {
      setNowSec(Math.floor(Date.now() / 1000));
    }, 1000);
    return () => window.clearInterval(timer);
  }, [pending?.token, pending?.expiresAtUnixSecs]);

  if (!pending) return null;

  const isT3 = pending.tier === 'T3';
  const isStep2 = isT3 && pending.firstConfirmed;
  const remainingSecs = pending.expiresAtUnixSecs
    ? Math.max(0, pending.expiresAtUnixSecs - nowSec)
    : null;
  const isExpired = remainingSecs !== null && remainingSecs <= 0;
  const resource = extractTargetResource(pending.args);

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
          maxWidth: 540,
          width: '90%',
          color: '#e6edf3',
        }}
      >
        {/* Header */}
        <div style={{ display: 'flex', alignItems: 'center', gap: 10, marginBottom: 16 }}>
          <span style={{ fontSize: 24 }}>{isT3 ? '🚨' : '🛡️'}</span>
          <div style={{ flex: 1 }}>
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
          {remainingSecs !== null && (
            <div
              style={{
                fontSize: 11,
                fontWeight: 700,
                padding: '3px 8px',
                borderRadius: 5,
                background: isExpired ? 'rgba(239,68,68,0.2)' : 'rgba(255,255,255,0.06)',
                color: isExpired ? '#f87171' : remainingSecs <= 15 ? '#fbbf24' : '#7ee787',
                border: `1px solid ${isExpired ? 'rgba(239,68,68,0.4)' : 'rgba(255,255,255,0.1)'}`,
              }}
            >
              {isExpired ? 'ИСТЁК' : `${remainingSecs}с`}
            </div>
          )}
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

        {/* Explain Before Action: Structured Preview */}
        <div
          style={{
            background: 'rgba(255, 255, 255, 0.03)',
            border: '1px solid rgba(255, 255, 255, 0.08)',
            borderRadius: 8,
            padding: 14,
            marginBottom: 16,
          }}
        >
          <div style={{ fontSize: 11, fontWeight: 700, color: '#00d4ff', textTransform: 'uppercase', letterSpacing: 0.8, marginBottom: 8 }}>
            📊 Explain Before Action (Превью воздействия)
          </div>

          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 10, fontSize: 12, marginBottom: 12 }}>
            <div style={{ background: '#161b22', padding: '8px 10px', borderRadius: 6, border: '1px solid #30363d' }}>
              <span style={{ color: '#8b949e', fontSize: 10 }}>ОЦЕНКА БЕЗОПАСНОСТИ:</span>
              <div style={{ fontWeight: 600, color: isT3 ? '#f87171' : '#fbbf24', marginTop: 2 }}>
                {isT3 ? 'Высокий риск (T3 Критическое)' : 'Умеренный риск (T2 Обратимое)'}
              </div>
            </div>

            <div style={{ background: '#161b22', padding: '8px 10px', borderRadius: 6, border: '1px solid #30363d' }}>
              <span style={{ color: '#8b949e', fontSize: 10 }}>МЕХАНИЗМ ЗАЩИТЫ:</span>
              <div style={{ fontWeight: 600, color: '#38bdf8', marginTop: 2 }}>
                {pending.action.includes('recycle') && !pending.args?.permanent
                  ? 'Корзина Windows (обратимо)'
                  : pending.action.includes('quarantine')
                  ? 'Карантин IDLE + 5с пауза'
                  : 'Blake3 Ledger аудит'}
              </div>
            </div>
          </div>

          <div style={{ fontSize: 12, color: '#8b949e', marginBottom: 4 }}>
            Инструмент: <strong style={{ color: '#e6edf3' }}>{pending.action}</strong>
          </div>
          {resource && (
            <div style={{ fontSize: 12, color: '#fbbf24', marginBottom: 6, wordBreak: 'break-all' }}>
              Ресурс: <strong>{resource}</strong>
            </div>
          )}
          <div style={{ fontSize: 13, fontWeight: 600, color: '#ffffff', lineHeight: 1.4 }}>
            {pending.description || pending.action}
          </div>

          {pending.args && Object.keys(pending.args).length > 0 && (
            <div style={{ marginTop: 10 }}>
              <div style={{ fontSize: 10, color: '#8b949e', marginBottom: 4 }}>ПАРАМЕТРЫ ДЕЙСТВИЯ:</div>
              <pre
                style={{
                  background: '#0a0d12',
                  padding: '8px 10px',
                  borderRadius: 6,
                  fontSize: 11,
                  overflowX: 'auto',
                  margin: 0,
                  color: '#7ee787',
                  border: '1px solid rgba(255, 255, 255, 0.06)',
                }}
              >
                {JSON.stringify(pending.args, null, 2)}
              </pre>
            </div>
          )}
        </div>

        {lastError && (
          <div style={{ fontSize: 11, color: '#f87171', marginBottom: 12 }}>
            Ошибка: {lastError}
          </div>
        )}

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
            disabled={isExpired}
            style={{
              padding: '8px 20px',
              borderRadius: 6,
              background: isExpired ? '#30363d' : isT3 ? '#dc2626' : '#d97706',
              border: 'none',
              color: isExpired ? '#8b949e' : '#ffffff',
              cursor: isExpired ? 'not-allowed' : 'pointer',
              fontSize: 12,
              fontWeight: 700,
              boxShadow: '0 2px 8px rgba(0,0,0,0.5)',
            }}
          >
            {isExpired ? 'Срок токена истёк' : isStep2 ? '⚠️ Окончательно подтвердить (клик)' : '✅ Подтвердить кликом'}
          </button>
        </div>
      </div>
    </div>
  );
};
