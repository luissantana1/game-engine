// Khronos glTF validator. Setup once: npm install gltf-validator
// Usage: node validate.js character.glb   (exit code 1 on errors)
const validator = require('gltf-validator');
const fs = require('fs');
validator.validateBytes(new Uint8Array(fs.readFileSync(process.argv[2]))).then((r) => {
  const i = r.issues;
  console.log(`errors ${i.numErrors} warnings ${i.numWarnings} infos ${i.numInfos}`);
  i.messages.filter((m) => m.severity <= 1).slice(0, 20)
    .forEach((m) => console.log(m.severity === 0 ? 'ERROR' : 'WARN', m.code, m.pointer, m.message));
  process.exit(i.numErrors ? 1 : 0);
}).catch((e) => { console.error(e); process.exit(1); });
