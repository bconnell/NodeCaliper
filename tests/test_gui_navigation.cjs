// SPDX-License-Identifier: MPL-2.0
// Exercise the production navigation code in a dependency-free DOM test seam.
'use strict';
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

const source = fs.readFileSync(path.join(__dirname, '..', 'gui', 'app.js'), 'utf8');
const begin = source.indexOf('const navLinks = Array.from(');
const end = source.indexOf('refresh().then(', begin);
assert.ok(begin >= 0 && end > begin, 'Production navigation boundaries must remain explicit');
const navigationCode = source.slice(begin, end);

const names = [
  ['overview', '◫', 'Overview', 20],
  ['estimate', '◈', 'Model feasibility', 500],
  ['diagnostics', '⌁', 'Diagnostics', 500],
  ['devices', '▦', 'GPU inventory', 930],
  ['model-files', '▤', 'GGUF inspector', 1320],
  ['methodology', 'ⓘ', 'Methodology', 1830],
];
let scrollY = 0;
const targets = Object.fromEntries(names.map(([id, , , y]) => [id, {
  getBoundingClientRect() { return {top: y - scrollY}; },
}]));
const events = {};
const classSet = current => {
  const classes = new Set(current ? ['active'] : []);
  return {
    contains(name) { return classes.has(name); },
    toggle(name, enabled) { if (enabled) classes.add(name); else classes.delete(name); },
  };
};
const links = names.map(([id, icon, label], index) => {
  const attrs = new Map([['href', '#' + id]]);
  const handlers = {};
  return {
    classList: classSet(index === 0),
    textContent: icon + ' ' + label,
    getAttribute(name) { return attrs.get(name) ?? null; },
    setAttribute(name, value) { attrs.set(name, value); },
    removeAttribute(name) { attrs.delete(name); },
    querySelector(selector) {
      return selector === '.nav-symbol' ? {textContent: icon} : null;
    },
    addEventListener(name, handler) { handlers[name] = handler; },
    invoke(name) { assert.ok(handlers[name]); handlers[name](); },
  };
});
const breadcrumb = {textContent: ''};
const document = {
  querySelectorAll(selector) {
    assert.equal(selector, '.nav-item');
    return links;
  },
  querySelector(selector) {
    return selector === '.breadcrumb strong' ? breadcrumb : null;
  },
  getElementById(id) { return targets[id] ?? null; },
};
const window = {
  requestAnimationFrame(fn) { fn(); },
  addEventListener(event, handler) { events[event] = handler; },
};
const location = {hash: ''};
vm.runInNewContext(navigationCode, {document, window, location}, {timeout: 1000});

function activeId() {
  const found = links.filter(link => link.classList.contains('active'));
  assert.equal(found.length, 1, 'Exactly one navigation item must be selected');
  assert.equal(found[0].getAttribute('aria-current'), 'location');
  return found[0].getAttribute('href').slice(1);
}
assert.equal(activeId(), 'overview');
assert.equal(breadcrumb.textContent, 'Overview');

// Scroll into the model inspector without clicking the sidebar.
scrollY = 1260;
events.scroll();
assert.equal(activeId(), 'model-files');
assert.equal(breadcrumb.textContent, 'GGUF inspector');
assert.equal(links[0].getAttribute('aria-current'), null);

// Two panels share a row. Explicit navigation choice should not flicker.
scrollY = 450;
links[2].invoke('click');
assert.equal(activeId(), 'diagnostics');
assert.equal(breadcrumb.textContent, 'Diagnostics');
events.scroll();
assert.equal(activeId(), 'diagnostics');

// Browser back/hash navigation and scrolling into the final section.
location.hash = '#devices';
events.hashchange();
assert.equal(activeId(), 'devices');
scrollY = 1750;
events.scroll();
assert.equal(activeId(), 'methodology');

process.stdout.write('Production sidebar scroll, click, hash and ARIA regression passed.\n');

// Production result-state regression. Failed or changed requests must never
// present the previous successful measurements as the current result.
(async () => {
  const uiCode = source.slice(0, begin);
  const nodes = new Map();
  const node = id => {
    if (!nodes.has(id)) nodes.set(id, {
      textContent: '', value: '', disabled: false, className: '', style: {},
      classList: {add() {}, remove() {}}, replaceChildren() {}, append() {},
      addEventListener() {}, checkValidity() { return true; }
    });
    return nodes.get(id);
  };
  const doc = {
    getElementById: node,
    querySelector() { return {content: 'synthetic-token'}; },
    querySelectorAll() { return []; },
    createElement() { return node('synthetic-element'); },
  };
  const sandbox = {document: doc, AbortController, fetch: async () => { throw new Error('Synthetic engine failure'); },
                   setTimeout, clearTimeout, Date, Number, Math};
  const ctx = vm.createContext(sandbox);
  vm.runInContext(uiCode, ctx, {timeout: 1000});
  node('ram-free').textContent = '6.00 GiB';
  node('cpu-count').textContent = '8';
  await vm.runInContext('refresh()', ctx);
  assert.notEqual(node('ram-free').textContent, '6.00 GiB');
  assert.notEqual(node('cpu-count').textContent, '8');
  node('model-gib').value = '4';
  node('overhead').value = '512';
  node('reserve').value = '1024';
  node('memory-required').textContent = 'Required: 6.00 GiB';
  node('memory-bar').style.width = '80%';
  await vm.runInContext('estimate({preventDefault(){}})', ctx);
  assert.equal(node('memory-required').textContent, 'Required: —');
  assert.equal(node('memory-bar').style.width, '0%');
  node('model-path').value = '';
  node('model-tag').textContent = 'REPORT READY';
  node('model-output').textContent = 'Old model report';
  await vm.runInContext('inspectModel({preventDefault(){}})', ctx);
  assert.notEqual(node('model-tag').textContent, 'REPORT READY');
  assert.notEqual(node('model-output').textContent, 'Old model report');
  clearTimeout(vm.runInContext('toast.timer', ctx));
  process.stdout.write('Production stale-result and failed-request regressions passed.\n');
})().catch(error => { console.error(error); process.exitCode = 1; });

const css = fs.readFileSync(path.join(__dirname, '..', 'gui', 'app.css'), 'utf8');
function color(selector, property) {
  const rule = css.match(new RegExp(selector.replace(/[.*+?^${}()|[\]\\]/g, '\\$&') + '\\{([^}]+)\\}'));
  assert.ok(rule, selector);
  const m = rule[1].match(new RegExp('(?:^|;)' + property + ':([^;]+)'));
  assert.ok(m, selector + ' ' + property);
  return m[1].trim() === 'white' ? '#ffffff' : m[1].trim();
}
function luminance(hex) {
  assert.match(hex, /^#[0-9a-f]{6}$/i);
  const channels = [1, 3, 5].map(offset => parseInt(hex.slice(offset, offset + 2), 16) / 255)
    .map(x => x <= 0.04045 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4);
  return channels[0] * 0.2126 + channels[1] * 0.7152 + channels[2] * 0.0722;
}
function contrast(foreground, background) {
  const a = luminance(foreground), b = luminance(background);
  return (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
}
for (const [selector, bg] of [
  ['.button-primary', color('.button-primary', 'background')],
  ['.button-primary', color('.button-primary:hover', 'background')],
  ['.nav-caption', color('.sidebar', 'background')],
  ['.sidebar-foot', color('.sidebar', 'background')],
  ['.fine-print', '#101824'],
  ['.breadcrumb', color('.topbar', 'background')],
  ['.footer', '#090e16'],
]) {
  assert.ok(contrast(color(selector, 'color'), bg) >= 4.5, selector + ' contrast below 4.5:1');
}
assert.match(css, /button:focus-visible,a:focus-visible,input:focus-visible/);
process.stdout.write('Actual stylesheet contrast and focus contract passed.\n');
