// The one toast of the app. ToastProvider sits inside the app frame; useToast().show(text) replaces any toast on
// screen. With `ms` the toast clears itself after that long; without it the toast stays until the X is pressed or another replaces it.

import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { IconClose } from './icons';
import './Toast.css';

export interface ToastApi {
  show(text: string, opts?: { ms?: number }): void;
}

const ToastContext = createContext<ToastApi | null>(null);

export function ToastProvider({ children }: { children: ReactNode }) {
  const [text, setText] = useState<string | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);

  const dismiss = useCallback(() => {
    clearTimeout(timer.current);
    setText(null);
  }, []);
  const show = useCallback((next: string, opts?: { ms?: number }) => {
    clearTimeout(timer.current);
    setText(next);
    if (opts?.ms !== undefined) timer.current = setTimeout(() => setText(null), opts.ms);
  }, []);
  useEffect(() => () => clearTimeout(timer.current), []);

  const api = useMemo<ToastApi>(() => ({ show }), [show]);
  return (
    <ToastContext.Provider value={api}>
      {children}
      {text !== null && (
        <div className="toast" role="status">
          <span>{text}</span>
          <button type="button" className="tx" aria-label="Dismiss" onClick={dismiss}><IconClose /></button>
        </div>
      )}
    </ToastContext.Provider>
  );
}

export function useToast(): ToastApi {
  const api = useContext(ToastContext);
  if (!api) throw new Error('useToast needs a ToastProvider above it');
  return api;
}
