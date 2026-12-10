// project-filter — the one rule for "show these projects" on the Questions and Mentions pages. An empty list means every project;
// a name no item carries matches nothing. The address holds the choice as repeated `project` parameters.
//
//   projectList(value)             -> the distinct, non-empty names from a query value (string, array or anything else)
//   projectFits(list, name)        -> true when the list is empty or holds `name`
//   filterMentions(data, projects) -> the mentions payload cut to those projects, with its unread count recounted

export function projectList(value) {
  const raw = Array.isArray(value) ? value : [value];
  return [...new Set(raw.filter((v) => typeof v === 'string').map((v) => v.trim()).filter(Boolean))];
}

export const projectFits = (list, name) => !list.length || list.includes(name);

export function filterMentions(data, projects) {
  const wanted = projectList(projects);
  if (!wanted.length) return data;
  const mentions = data.mentions.filter((m) => projectFits(wanted, m.projectKey));
  return { ...data, mentions, unreadCount: mentions.filter((m) => m.unread).length };
}
