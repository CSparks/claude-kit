// The class of an Overview row: `over` marks a row past the narrow-screen cap, which the stylesheet hides below 900px.

export const rowClass = (over: boolean, ...extra: Array<string | false>) => ['row', ...extra, over && 'over'].filter(Boolean).join(' ');
