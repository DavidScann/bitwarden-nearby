// Run the actual template against Polkit's synchronous helper contract.
const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

const template = fs.readFileSync(path.join(__dirname, '../packaging/10-bitwarden-nearby.rules'), 'utf8');
const action = { id: 'com.bitwarden.Bitwarden.unlock' };
const subject = { user: 'alex', active: true, local: true };
const Result = { YES: 'yes', NO: 'no', NOT_HANDLED: null };
const calls = [];
let decide;
let fail;
const polkit = {
    Result,
    addRule(rule) { decide = rule; },
    spawn(args) {
        calls.push(Array.from(args));
        if (fail) throw new Error(fail);
        return '';
    },
};
vm.runInNewContext(template.replaceAll('@USER@', subject.user), { polkit });

test('other actions and accounts retain their policy and never call Nearby', () => {
    calls.length = 0;
    for (const id of ['org.freedesktop.policykit.exec', action.id + '.other']) {
        assert.equal(decide({ id }, subject), Result.NOT_HANDLED);
    }
    assert.equal(decide(action, { ...subject, user: 'other' }), Result.NOT_HANDLED);
    assert.equal(calls.length, 0);
});

test('no fallback or phone prompt for an inactive or remote subject', () => {
    calls.length = 0;
    for (const flags of [{ active: false }, { local: false }, { active: false, local: false }]) {
        assert.equal(decide(action, { ...subject, ...flags }), Result.NO);
    }
    assert.equal(calls.length, 0);
});

test('only helper success authorizes, with no remembered success or password challenge', () => {
    calls.length = 0;
    fail = null;
    assert.equal(decide(action, subject), Result.YES);
    for (fail of ['denied', 'no phone', 'timeout', 'helper missing', 'daemon unavailable']) {
        assert.equal(decide(action, subject), Result.NO);
    }
    assert.equal(calls.length, 6);
    for (const args of calls) {
        assert.deepEqual(args, ['/usr/local/lib/bitwarden-nearby/nearbyd', 'ask', 'alex']);
    }
});
