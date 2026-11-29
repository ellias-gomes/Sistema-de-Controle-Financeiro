import React, { createContext, useContext, useState, useCallback } from 'react';
import { CheckCircle2, AlertTriangle, Info, X, ArrowRight } from 'lucide-react';

const UIFeedbackContext = createContext(null);

export function UIFeedbackProvider({ children }) {
  const [toasts, setToasts] = useState([]);
  const [confirmState, setConfirmState] = useState(null);

  const removeToast = useCallback((id) => {
    setToasts((prev) => prev.filter((t) => t.id !== id));
  }, []);

  const addToast = useCallback(
    (message, options = {}) => {
      const id = `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
      const type = options.type || 'success';
      const duration = options.duration ?? (options.action ? 8000 : 4200);
      const newToast = {
        id,
        message,
        title: options.title || null,
        type,
        action: options.action || null, // { label, onClick }
      };
      setToasts((prev) => [...prev.slice(-3), newToast]);

      if (duration > 0) {
        setTimeout(() => {
          removeToast(id);
        }, duration);
      }
      return id;
    },
    [removeToast]
  );

  const toast = {
    success: (msg, opts = {}) => addToast(msg, { ...opts, type: 'success' }),
    error: (msg, opts = {}) => addToast(msg, { ...opts, type: 'error', duration: 6000 }),
    warning: (msg, opts = {}) => addToast(msg, { ...opts, type: 'warning', duration: 5000 }),
    info: (msg, opts = {}) => addToast(msg, { ...opts, type: 'info' }),
    smart: (msg, opts = {}) => addToast(msg, { ...opts, type: 'smart', duration: 9000 }),
  };

  const confirm = useCallback(
    ({
      title = 'Confirmar ação',
      message = 'Tem certeza que deseja continuar?',
      confirmText,
      confirmLabel,
      cancelText = 'Cancelar',
      variant = 'danger',
    }) => {
      const resolvedConfirmText = confirmText || confirmLabel || 'Confirmar';
      return new Promise((resolve) => {
        setConfirmState({
          title,
          message,
          confirmText: resolvedConfirmText,
          cancelText,
          variant,
          onConfirm: () => {
            setConfirmState(null);
            resolve(true);
          },
          onCancel: () => {
            setConfirmState(null);
            resolve(false);
          },
        });
      });
    },
    []
  );

  return (
    <UIFeedbackContext.Provider value={{ toast, confirm }}>
      {children}

      {/* Toast Container */}
      <div className="fixed bottom-4 right-4 z-[70] flex flex-col gap-2.5 max-w-sm w-full pointer-events-none px-4 sm:px-0">
        {toasts.map((t) => {
          const isError = t.type === 'error';
          const isWarning = t.type === 'warning';
          const isSmart = t.type === 'smart';
          const isInfo = t.type === 'info';

          const barColor = isError
            ? 'bg-danger'
            : isWarning
            ? 'bg-warn'
            : isSmart || isInfo
            ? 'bg-ink'
            : 'bg-ledger';

          const labelText = isError
            ? 'ERRO'
            : isWarning
            ? 'ATENÇÃO'
            : isSmart
            ? 'SUGESTÃO'
            : isInfo
            ? 'NOTA'
            : 'REGISTRADO';

          const labelColor = isError
            ? 'text-danger'
            : isWarning
            ? 'text-warn'
            : isSmart || isInfo
            ? 'text-ink-muted'
            : 'text-ledger';

          return (
            <div
              key={t.id}
              className="pointer-events-auto bg-surface border border-line-strong rounded-md shadow-lg overflow-hidden flex items-stretch transition-all duration-200"
            >
              <div className={`w-[3px] flex-shrink-0 ${barColor}`} />

              <div className="flex-1 p-3.5 flex items-start gap-2.5 min-w-0">
                <div className={`mt-0.5 flex-shrink-0 ${labelColor}`}>
                  {isError || isWarning ? (
                    <AlertTriangle className="w-4 h-4" />
                  ) : isSmart || isInfo ? (
                    <Info className="w-4 h-4" />
                  ) : (
                    <CheckCircle2 className="w-4 h-4" />
                  )}
                </div>

                <div className="flex-1 min-w-0">
                  <div className="flex items-center gap-2 mb-0.5">
                    <span className={`font-mono text-[10px] font-medium uppercase tracking-[0.12em] ${labelColor}`}>
                      {labelText}
                    </span>
                    {t.title && (
                      <span className="text-xs font-semibold text-ink truncate">
                        · {t.title}
                      </span>
                    )}
                  </div>
                  <p className="text-xs text-ink-secondary leading-relaxed">
                    {t.message}
                  </p>
                  {t.action && (
                    <button
                      type="button"
                      onClick={() => {
                        t.action.onClick();
                        removeToast(t.id);
                      }}
                      className="mt-2.5 btn-ink h-7 px-2.5 text-[11px]"
                    >
                      <span>{t.action.label}</span>
                      <ArrowRight className="w-3 h-3" />
                    </button>
                  )}
                </div>

                <button
                  type="button"
                  onClick={() => removeToast(t.id)}
                  className="p-1 rounded-[4px] text-ink-muted hover:text-ink hover:bg-subtle transition-colors"
                >
                  <X className="w-3.5 h-3.5" />
                </button>
              </div>
            </div>
          );
        })}
      </div>

      {/* Confirm Dialog Modal */}
      {confirmState && (
        <div className="fixed inset-0 z-[80] flex items-center justify-center p-4 bg-black/50 backdrop-blur-[2px]">
          <div className="bg-surface border border-line-strong rounded-lg max-w-md w-full p-5 shadow-2xl space-y-4">
            <div className="flex items-start gap-3">
              <div
                className={`w-9 h-9 rounded-[5px] border flex items-center justify-center flex-shrink-0 ${
                  confirmState.variant === 'danger'
                    ? 'bg-danger-soft border-danger/30 text-danger'
                    : 'bg-ledger-soft border-ledger/30 text-ledger'
                }`}
              >
                <AlertTriangle className="w-4 h-4" />
              </div>
              <div className="flex-1 min-w-0">
                <span className="ledger-label block mb-0.5">CONFIRMAÇÃO</span>
                <h3 className="font-serif text-lg font-medium text-ink leading-snug">
                  {confirmState.title}
                </h3>
                <p className="mt-1.5 text-xs text-ink-secondary leading-relaxed whitespace-pre-line">
                  {confirmState.message}
                </p>
              </div>
            </div>

            <div className="flex items-center justify-end gap-2 pt-3 border-t border-line">
              <button
                type="button"
                onClick={confirmState.onCancel}
                className="btn-hairline"
              >
                {confirmState.cancelText}
              </button>
              <button
                type="button"
                onClick={confirmState.onConfirm}
                className={
                  confirmState.variant === 'danger'
                    ? 'inline-flex items-center justify-center gap-1.5 h-8 px-4 rounded-[5px] text-xs font-semibold bg-danger text-white hover:opacity-90 transition-opacity'
                    : 'btn-ink px-4'
                }
              >
                {confirmState.confirmText}
              </button>
            </div>
          </div>
        </div>
      )}
    </UIFeedbackContext.Provider>
  );
}

export function useUIFeedback() {
  const ctx = useContext(UIFeedbackContext);
  if (!ctx) {
    throw new Error('useUIFeedback must be used inside UIFeedbackProvider');
  }
  return ctx;
}
