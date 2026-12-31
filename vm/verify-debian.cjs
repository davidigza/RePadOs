const pgp = require('../logs/rmc1b/verify/node_modules/openpgp');
const fs = require('node:fs');
const {createHash} = require('node:crypto');
const assert = require('node:assert/strict');

(async () => {
  process.chdir(__dirname + '/../logs/rmc2a-vm');
  const key = await pgp.readKey({armoredKey: fs.readFileSync('cd-key.asc', 'utf8')});
  assert.equal(key.getFingerprint(), 'df9b9c49eaa9298432589d76da87e80d6294be9b');
  const data = fs.readFileSync('SHA512SUMS');
  const result = await pgp.verify({
    message: await pgp.createMessage({binary: data}),
    signature: await pgp.readSignature({armoredSignature: fs.readFileSync('SHA512SUMS.sign', 'utf8')}),
    verificationKeys: key,
  });
  await result.signatures[0].verified;
  console.log('Verified Debian CD signer', key.getFingerprint());
  const file = 'debian-13.8.0-arm64-netinst.iso';
  const expected = 'ae2dde2547b19238bab6f44e348c6e19880d9b4919a51839c488e63951170d3f50aaa6301e3e2c175664a9847c01d1a0f6374599449e6cbd712c755934b2766b';
  assert(data.toString().split('\n').includes(expected + '  ' + file));
  const sha = createHash('sha512');
  for await (const chunk of fs.createReadStream(file)) sha.update(chunk);
  assert.equal(sha.digest('hex'), expected);
  console.log('Verified', file, expected);
})().catch(err => { console.error(err.message); process.exitCode = 1; });
