#!/usr/bin/env node
import { existsSync } from 'node:fs';
import { registerHooks } from 'node:module';
import { dirname, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const binDir = dirname(fileURLToPath(import.meta.url));
const testingPkgRoot = resolve(binDir, '..');
const browserEntryUrl = pathToFileURL(resolve(testingPkgRoot, 'src', 'browser.ts')).href;
const gherkinSpecEntryUrl = pathToFileURL(resolve(testingPkgRoot, 'src', 'gherkin-spec.ts')).href;

registerHooks({
  resolve(specifier, context, nextResolve) {
    if (specifier === '@kit/testing/browser') {
      return { url: browserEntryUrl, shortCircuit: true };
    }
    if (specifier === '@kit/testing/gherkin-spec') {
      return { url: gherkinSpecEntryUrl, shortCircuit: true };
    }
    if (
      (specifier.startsWith('./') || specifier.startsWith('../')) &&
      specifier.endsWith('.js') &&
      context.parentURL?.startsWith('file://')
    ) {
      const parentDir = dirname(fileURLToPath(context.parentURL));
      const jsCandidate = resolve(parentDir, specifier);
      if (!existsSync(jsCandidate)) {
        const tsCandidate = resolve(parentDir, `${specifier.slice(0, -3)}.ts`);
        if (existsSync(tsCandidate)) {
          return { url: pathToFileURL(tsCandidate).href, shortCircuit: true };
        }
      }
    }
    return nextResolve(specifier, context);
  },
});

const targetScript = process.argv[2];
if (!targetScript) {
  process.stderr.write(
    'Usage: node <kit_root>/typescript/packages/testing/bin/run-verifier.mjs <path/to/runner.ts>\n',
  );
  process.exit(2);
}

const baseCwd = process.env.INIT_CWD || process.cwd();
const resolvedScript = resolve(baseCwd, targetScript);
if (!existsSync(resolvedScript)) {
  process.stderr.write(`run-verifier: script not found at "${resolvedScript}"\n`);
  process.exit(2);
}

await import(pathToFileURL(resolvedScript).href);
