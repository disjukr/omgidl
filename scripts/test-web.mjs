import { resolve } from 'node:path';
import { mkdtemp, cp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { runTests } from '@vscode/test-web';

const fixture = await mkdtemp(resolve(tmpdir(), 'omgidl-web-'));
try {
  await cp('examples', resolve(fixture, 'examples'), { recursive: true });
  await runTests({
    browserType: 'chromium', headless: true, quality: 'stable',
    commit: '661626d0e72f97806550790a98fb87116c9db825', // VS Code 1.148.0
    extensionDevelopmentPath: resolve('editors/vscode'),
    extensionTestsPath: resolve('editors/vscode/dist/test.js'),
    folderPath: fixture
  });
} finally {
  await rm(fixture, { recursive: true, force: true });
}
