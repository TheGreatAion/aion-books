// Builds the Windows installer, and the latest.yml that installed copies read
// to find out about a new version. Both end up in OUT, ready for a release.
const { createHash } = require('crypto');
const { execSync } = require('child_process');
const fs = require('fs');
const path = require('path');

const ROOT = path.join(__dirname, '..');
const OUT = path.join(ROOT, 'src-tauri/target/release/bundle/nsis');
const { version } = require('../package.json');

execSync('npx tauri build --bundles nsis', { cwd: ROOT, stdio: 'inherit' });

const name = `AionBooks-Setup-${version}.exe`;
fs.renameSync(path.join(OUT, `AionBooks_${version}_x64-setup.exe`), path.join(OUT, name));
const data = fs.readFileSync(path.join(OUT, name));
const sha512 = createHash('sha512').update(data).digest('base64');
fs.writeFileSync(
  path.join(OUT, 'latest.yml'),
  `version: ${version}
files:
  - url: ${name}
    sha512: ${sha512}
    size: ${data.length}
path: ${name}
sha512: ${sha512}
releaseDate: '${new Date().toISOString()}'
`
);
console.log(`${path.join(OUT, name)} (${(data.length / 1e6).toFixed(1)} MB)`);
