// Asks why a card goes back to an earlier lane. Move stays off until the reason has text; Cancel, Escape and a click outside
// all leave the card where it was.

import { useState } from 'react';
import { Modal, ModalContent, ModalFooter, ModalHeader } from '../../components/Modal';

interface Props {
  ticketId: string;
  toLabel: string;
  onCancel(): void;
  onConfirm(text: string): void;
}

export function ReasonDialog({ ticketId, toLabel, onCancel, onConfirm }: Props) {
  const [text, setText] = useState('');
  return (
    <Modal isOpen onClose={onCancel} size="small">
      <div className="reason">
        <ModalHeader onClose={onCancel}>{`Send ${ticketId} back to ${toLabel}?`}</ModalHeader>
        <ModalContent>
          <label>
            <span>What needs to change</span>
            <textarea autoFocus value={text} onChange={(event) => setText(event.target.value)} />
          </label>
        </ModalContent>
        <ModalFooter>
          <button type="button" className="btn btn-secondary" onClick={onCancel}>Cancel</button>
          <button type="button" className="btn btn-primary" disabled={text.trim() === ''} onClick={() => onConfirm(text)}>Move</button>
        </ModalFooter>
      </div>
    </Modal>
  );
}
