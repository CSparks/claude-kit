// file-name-words — the words of a hyphenated file name are no write verbs (KIT-T2177).
//
//   maskFileNames(text) -> `text` with each hyphenated file name's stem blanked, every other character in place
//
// For a line whose pipes feed only readers (pipesOnlyIntoReaders, inert-spans.mjs): where code is fed to an interpreter
// or a shell, a file name may be the only sign of what it writes, and the text is judged as written.

import { SOURCE_EXT } from './source-path.mjs';

// `committed-copy.mjs`, `copy-landing.mjs`: two or more name parts joined by hyphens, then a file extension. A lone verb
// (`cp.sh`) and a verb with no extension (`remove-item`) are left as written.
const HYPHENATED_FILE = new RegExp(String.raw`(?<![\w.-])\w+(?:-\w+)+(?=\.(?:${SOURCE_EXT}|md|txt|json)(?![\w.-]))`, 'gi');

export const maskFileNames = (text) => String(text).replace(HYPHENATED_FILE, (stem) => '_'.repeat(stem.length));
