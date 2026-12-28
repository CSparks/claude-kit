// under-test.mjs — whether this process runs under a test runner (KIT-T2514). Loading it in a test file marks the
// environment, so every process that file starts knows too.
//
//   underTestRunner(env?) -> true for a `*.test.mjs` file, a `node --test` run and the children of either

export const UNDER_TEST = 'CLAUDE_KIT_UNDER_TEST';
const TEST_FILE = /\.test\.[cm]?js$/;

if (TEST_FILE.test(process.argv[1] ?? '')) process.env[UNDER_TEST] = '1';

export const underTestRunner = (env = process.env) => Boolean(env[UNDER_TEST] || env.NODE_TEST_CONTEXT);
