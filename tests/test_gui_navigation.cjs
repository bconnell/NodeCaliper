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
