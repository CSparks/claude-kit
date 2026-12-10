// One question in the feed, FAQ style: the words asked as a heading, a line saying who and when, then its answers.

import { Highlight } from '../../components/Highlight';
import type { Question } from '../../types';
import { QuestionBody } from './QuestionThread';

const asked = (iso: string) => new Date(iso).toLocaleString(undefined, { month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit' });

export function QuestionFaq({ question, needle, showProject }: { question: Question; needle: string; showProject: boolean }) {
  return (
    <article className={question.unseen ? 'faq unread' : 'faq'} id={question.id}>
      <h3 className="fq"><Highlight text={question.words} needle={needle} /></h3>
      <div className="fmeta">
        <span className={`stat ${question.status}`}>{question.status}</span>
        {question.unseen && <span className="mk new" role="img" aria-label="New answer" />}
        {showProject && <span className="proj">{question.projectName}</span>}
        <span>Asked {asked(question.asked)}</span>
      </div>
      <QuestionBody question={question} needle={needle} />
    </article>
  );
}
