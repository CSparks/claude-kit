// One question's answers and notes (QuestionBody, shown under the chosen row on a narrow screen) and the thread pane that
// leads with the words asked (QuestionThread, shown beside the list on a wide screen). The newest answer comes first; older
// answers sit closed under "Earlier answers" unless the search matches one. Question and answer text is shown as text.

import { Highlight } from '../../components/Highlight';
import { Markdown } from '../../components/Markdown';
import type { Question } from '../../types';

const when = (iso: string) => new Date(iso).toLocaleString();

function Answer({ answer, needle }: { answer: Question['answers'][number]; needle: string }) {
  return (
    <div className="ans">
      {needle.trim()
        ? <p className="question-answer-text"><Highlight text={answer.text} needle={needle} /></p>
        : <Markdown className="question-answer-text" text={answer.text} />}
      <small>Answered {when(answer.at)}</small>
    </div>
  );
}

export function QuestionBody({ question, needle }: { question: Question; needle: string }) {
  const newest = question.answers[question.answers.length - 1];
  const earlier = question.answers.slice(0, -1).reverse();
  const word = needle.trim().toLowerCase();
  return (
    <>
      {newest && <Answer answer={newest} needle={needle} />}
      {earlier.length > 0 && (
        <details className="question-earlier" open={Boolean(word) && earlier.some((a) => a.text.toLowerCase().includes(word))}>
          <summary>Earlier answers ({earlier.length})</summary>
          {earlier.map((a) => <Answer key={a.at} answer={a} needle={needle} />)}
        </details>
      )}
      {question.status === 'open' && <div className="ans none"><p>No answer yet.</p></div>}
      {question.dismissed && <p className="note">Not a question: {question.dismissed.reason}</p>}
      {question.message !== question.words && (
        <details className="question-message">
          <summary>The whole message</summary>
          <p><Highlight text={question.message} needle={needle} /></p>
        </details>
      )}
    </>
  );
}

interface ThreadProps {
  question: Question | null;
  needle: string;
  showProject: boolean;
}

export function QuestionThread({ question, needle, showProject }: ThreadProps) {
  if (!question) return <section className="panel thread"><div className="empty">Nothing to show.</div></section>;
  return (
    <section className="panel thread">
      <p className="question-words"><Highlight text={question.words} needle={needle} /></p>
      <p className="full">{showProject && `${question.projectName} · `}Asked {when(question.asked)} · {question.status}</p>
      <QuestionBody question={question} needle={needle} />
    </section>
  );
}
