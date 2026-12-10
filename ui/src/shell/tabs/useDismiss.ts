// Calls `onClose` on Escape and on a press outside every element in `inside`.

import { useEffect, useRef, type RefObject } from 'react';

export function useDismiss(onClose: () => void, inside: Array<RefObject<HTMLElement | null>>): void {
  const latest = useRef({ onClose, inside });
  useEffect(() => { latest.current = { onClose, inside }; });
  useEffect(() => {
    const onPress = (event: PointerEvent) => {
      const { onClose: close, inside: keep } = latest.current;
      if (!keep.some((ref) => ref.current?.contains(event.target as Node))) close();
    };
    const onKey = (event: KeyboardEvent) => { if (event.key === 'Escape') latest.current.onClose(); };
    document.addEventListener('pointerdown', onPress);
    document.addEventListener('keydown', onKey);
    return () => {
      document.removeEventListener('pointerdown', onPress);
      document.removeEventListener('keydown', onKey);
    };
  }, []);
}
