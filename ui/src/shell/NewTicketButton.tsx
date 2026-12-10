// The project head's New ticket button and the dialog it opens (the same form the board used). A created ticket opens
// its page and nudges the project list so the open counts follow. Icon only on a phone (CSS hides the label).

import { useState } from 'react';
import { useNavigate } from 'react-router-dom';
import { Modal, ModalContent, ModalHeader } from '../components/Modal';
import { NewTicketForm } from '../components/ticket/NewTicketForm';
import { announceProjectsChanged } from '../services/api';
import type { ProjectSummary } from '../types';
import { IconPlus } from './icons';

export function NewTicketButton({ project }: { project: ProjectSummary }) {
  const [creating, setCreating] = useState(false);
  const navigate = useNavigate();
  const name = project.displayName ?? project.name;
  return (
    <>
      <button type="button" className="btn" aria-label="New ticket" onClick={() => setCreating(true)}>
        <IconPlus />
        <span className="lbl">New ticket</span>
      </button>
      <Modal isOpen={creating} onClose={() => setCreating(false)}>
        <ModalHeader onClose={() => setCreating(false)}>New ticket in {name}</ModalHeader>
        <ModalContent>
          <NewTicketForm
            project={project}
            projectKey={project.key}
            onCancel={() => setCreating(false)}
            onCreated={(id) => { setCreating(false); announceProjectsChanged(); navigate(`/p/${project.key}/t/${id}`); }}
          />
        </ModalContent>
      </Modal>
    </>
  );
}
