// What the JavaScript answers when git cannot read what it is asked about (argv[2]: the repository, argv[3]: a sha
// it does not hold).
import { commitState, isPushed } from '../../../../../hooks/lib/landed-commits.mjs';

const [root, sha] = [process.argv[2], process.argv[3]];

process.stdout.write(JSON.stringify({ commitState: commitState(root, sha), isPushed: isPushed(root) }));
