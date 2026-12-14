// SPDX-License-Identifier: MPL-2.0
'use strict';
const token = document.querySelector('meta[name="nc-token"]').content;
const byId = id => document.getElementById(id);
const num = value => Number.isFinite(value) ? value.toLocaleString('en-US') : '—';
const bytes = value => typeof value === 'number' && Number.isFinite(value) && value >= 0
  ? (value / (1024 ** 3)).toFixed(2) + ' GiB' : 'Unavailable';
function put(id, value) { byId(id).textContent = value; }
function toast(message) {
  const node = byId('toast');
  node.textContent = message; node.classList.add('visible');
  clearTimeout(toast.timer);
  toast.timer = setTimeout(() => node.classList.remove('visible'), 4500);
}
async function request(action, data) {
  const result = await fetch('/api/' + action, {
    method: 'POST',
    headers: {'Content-Type': 'application/json', 'X-NodeCaliper-Token': token},
    cache: 'no-store', body: JSON.stringify(data)
  });
  const payload = await result.json();
  if (!result.ok) throw new Error(payload.error || 'Local request failed');
  return payload;
}
function busy(button, running, active, idle) {
  button.disabled = running;
  button.textContent = running ? active : idle;
}
function deviceList(inventory) {
  const container = byId('gpu-list');
  container.replaceChildren();
  const adapters = Array.isArray(inventory.adapters) ? inventory.adapters : [];
  put('device-source', ((inventory.status || 'unknown') + ' · ' + (inventory.source || 'unknown')).toUpperCase());
  if (!adapters.length) {
    const empty = document.createElement('div');
    empty.className = 'empty-state';
    empty.textContent = 'No GPU adapter details were reported by the operating system.';
    container.append(empty);
    return;
  }
  for (const adapter of adapters) {
    const card = document.createElement('article'); card.className = 'device-card';
    const name = document.createElement('div'); name.className = 'device-name';
    name.textContent = adapter.name || 'Unnamed GPU adapter'; card.append(name);
    const meta = document.createElement('div'); meta.className = 'device-meta';
    const vendor = typeof adapter.vendor_id === 'number' ? '0x' + adapter.vendor_id.toString(16) : 'unknown';
    const device = typeof adapter.device_id === 'number' ? '0x' + adapter.device_id.toString(16) : 'unknown';
    meta.textContent = 'Vendor ' + vendor + '  ·  Device ' + device; card.append(meta);
    const values = Array.isArray(adapter.memory_observations) ? adapter.memory_observations : [];
    for (const observation of values) {
      if (typeof observation.bytes !== 'number' || !/capacity/.test(observation.kind)) continue;
      const row = document.createElement('div'); row.className = 'device-memory';
      row.textContent = observation.kind.replace(/_/g, ' ') + ': ' + bytes(observation.bytes);
      card.append(row);
    }
    container.append(card);
  }
}
async function refresh() {
  const button = byId('refresh');
  busy(button, true, 'Reading hardware…', '↻   Refresh hardware');
  try {
    const data = await request('inspect', {});
    put('cpu-count', data.logical_processors == null ? 'Unavailable' : num(data.logical_processors));
    put('ram-free', bytes(data.memory_available_bytes));
    put('ram-total', 'of ' + bytes(data.memory_total_bytes) + ' physical RAM');
    const gpu = data.gpu_inventory || {};
    put('gpu-count', Array.isArray(gpu.adapters) ? num(gpu.adapters.length) : '—');
    put('gpu-status', (gpu.status || 'unknown') + ' inventory');
    put('platform', (data.os || 'Unknown').toUpperCase());
    put('architecture', data.architecture || 'Unknown architecture');
    deviceList(gpu);
    put('connection', 'ENGINE CONNECTED'); byId('connection').className = 'chip chip-connected';
    put('updated', 'Refreshed at ' + new Date().toLocaleTimeString());
  } catch (error) {
    put('connection', 'ENGINE ERROR'); byId('connection').className = 'chip chip-error';
    toast(error.message);
  } finally {
    busy(button, false, 'Reading hardware…', '↻   Refresh hardware');
  }
}
function validNumber(id) {
  const input = byId(id);
  if (!input.value.trim() || !input.checkValidity()) throw new Error('Enter a valid number in the supported range');
  return Number(input.value);
}
async function estimate(event) {
  event.preventDefault();
  const button = byId('assess-button');
  let gib, overhead, reserve;
  try {
    gib = validNumber('model-gib');
    overhead = validNumber('overhead');
    reserve = validNumber('reserve');
    if (!Number.isFinite(gib) || gib <= 0 || !Number.isInteger(overhead) || !Number.isInteger(reserve)) throw new Error('Invalid model or memory parameters');
  } catch (error) { toast(error.message); return; }
  const modelBytes = Math.round(gib * 1024 ** 3);
  if (!Number.isSafeInteger(modelBytes) || modelBytes < 1) {
    toast('Model size is outside supported range'); return;
  }
  busy(button, true, 'Assessing…', 'Run assessment →');
  try {
    const result = await request('evaluate', {model_bytes: modelBytes, overhead_mib: overhead, reserve_mib: reserve});
    const available = result.available_bytes;
    const required = result.required_bytes;
    const unknown = typeof available !== 'number';
    const feasible = !unknown && typeof required === 'number' && required <= available;
    put('estimate-tag', unknown ? 'INSUFFICIENT DATA' : feasible ? 'WITHIN ESTIMATE' : 'OVER BUDGET');
    byId('estimate-tag').className = 'pill ' + (unknown ? 'unknown' : feasible ? 'positive' : 'negative');
    put('estimate-status', unknown ? 'Available RAM is unknown' : feasible ? 'Estimated budget available' : 'Estimated memory exceeds budget');
    put('estimate-description', unknown
      ? 'NodeCaliper could not observe available physical memory. No model compatibility claim is possible.'
      : feasible
      ? 'The size-based requirement is within observed RAM. Actual runtime, model compatibility and GPU fit are not verified.'
      : 'The size-based requirement exceeds observed available RAM. This is not a tested model launch or an absolute incompatibility verdict.');
    put('memory-required', 'Required: ' + bytes(required));
    put('memory-available', 'Available: ' + bytes(available));
    const share = !unknown && available > 0 && typeof required === 'number'
      ? Math.min(100, Math.round(required / available * 100)) : 0;
    byId('memory-bar').style.width = share + '%';
    byId('memory-bar').className = 'meter-fill ' + (!unknown && !feasible ? 'over' : '');
  } catch (error) { toast(error.message); }
  finally { busy(button, false, 'Assessing…', 'Run assessment →'); }
}
async function probe(event) {
  event.preventDefault();
  const button = byId('probe-button');
  let iterations;
  try {
    iterations = validNumber('iterations');
    if (!Number.isInteger(iterations)) throw new Error('Iterations must be a whole number');
  } catch (error) { toast(error.message); return; }
  busy(button, true, 'Running…', 'Run CPU probe →');
  try {
    const data = await request('cpu-probe', {iterations: iterations});
    put('probe-time', typeof data.elapsed_nanoseconds === 'number'
      ? (data.elapsed_nanoseconds / 1e6).toFixed(3) + ' ms' : 'Unavailable');
    put('probe-iterations', num(data.iterations));
    put('probe-checksum', String(data.checksum == null ? 'Unavailable' : data.checksum));
    toast('CPU diagnostic completed. Not an inference benchmark.');
  } catch (error) { toast(error.message); }
  finally { busy(button, false, 'Running…', 'Run CPU probe →'); }
}
byId('refresh').addEventListener('click', refresh);
byId('estimate-form').addEventListener('submit', estimate);
byId('probe-form').addEventListener('submit', probe);
for (const item of document.querySelectorAll('.nav-item')) {
  item.addEventListener('click', () => {
    const old = document.querySelector('.nav-item.active');
    if (old) old.classList.remove('active');
    item.classList.add('active');
  });
}
refresh().then(() => byId('estimate-form').requestSubmit());
