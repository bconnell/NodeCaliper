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
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), action === 'model-validate' ? 90000 : action === 'model-summary' ? 45000 : 30000);
  try {
    const result = await fetch('/api/' + action, {
      method: 'POST',
      headers: {'Content-Type': 'application/json', 'X-NodeCaliper-Token': token},
      cache: 'no-store', body: JSON.stringify(data), signal: controller.signal
    });
    const payload = await result.json();
    if (!result.ok) throw new Error(payload.error || 'Local request failed (' + result.status + ')');
    if (!payload || payload.schema_version !== 1) throw new Error('Unexpected local engine response');
    return payload;
  } catch (error) {
    if (error.name === 'AbortError') throw new Error('The local engine did not respond. Retry this action.');
    throw error;
  } finally {
    clearTimeout(timer);
  }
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
function clearHardware() {
  put('cpu-count', '—');
  put('ram-free', 'Unavailable');
  put('ram-total', 'No current physical RAM reading');
  put('gpu-count', '—');
  put('gpu-status', 'Inventory unavailable');
  put('platform', '—');
  put('architecture', 'No current OS reading');
  deviceList({status: 'unavailable', source: 'not observed', adapters: []});
}
function clearEstimate(tag, title, description, style = 'muted') {
  put('estimate-tag', tag);
  byId('estimate-tag').className = 'pill ' + style;
  put('estimate-status', title);
  put('estimate-description', description);
  put('memory-required', 'Required: —');
  put('memory-available', 'Available: —');
  byId('memory-bar').style.width = '0%';
  byId('memory-bar').className = 'meter-fill';
}
function clearModel(tag, title, description, style = 'muted') {
  put('model-tag', tag);
  byId('model-tag').className = 'pill ' + style;
  put('model-status', title);
  put('model-description', description);
  put('model-output', 'No current model findings.');
}
function clearProbe(message, detail) {
  put('probe-time', '—');
  put('probe-iterations', '—');
  put('probe-checksum', '—');
  put('probe-visual-value', message);
  put('probe-visual-detail', detail);
}
async function refresh() {
  const button = byId('refresh');
  busy(button, true, 'Reading hardware…', '↻   Refresh hardware');
  clearHardware();
  put('updated', 'Reading current hardware…');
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
    return true;
  } catch (error) {
    clearHardware();
    put('connection', 'ENGINE ERROR'); byId('connection').className = 'chip chip-error';
    put('updated', 'Hardware reading failed: ' + error.message);
    toast(error.message);
    return false;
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
  } catch (error) { clearEstimate('ERROR', 'Invalid assessment input', error.message, 'negative'); toast(error.message); return; }
  const modelBytes = Math.round(gib * 1024 ** 3);
  if (!Number.isSafeInteger(modelBytes) || modelBytes < 1) {
    clearEstimate('ERROR', 'Invalid model size', 'Model size is outside supported range', 'negative');
    toast('Model size is outside supported range'); return;
  }
  busy(button, true, 'Assessing…', 'Run assessment →');
  const inputs = ['model-gib', 'overhead', 'reserve'].map(byId);
  for (const input of inputs) input.disabled = true;
  clearEstimate('WORKING', 'Assessment in progress', 'Reading current available physical memory.');
  try {
    const result = await request('evaluate', {model_bytes: modelBytes, overhead_mib: overhead, reserve_mib: reserve});
    const available = result.available_bytes;
    const required = result.required_bytes;
    if (result.inference_verified !== false ||
        !['within_estimated_budget', 'exceeds_estimated_budget', 'unverified'].includes(result.status)) {
      throw new Error('The memory estimator returned an inconsistent result');
    }
    const unknown = result.status === 'unverified';
    const feasible = result.status === 'within_estimated_budget';
    if (!unknown && (typeof available !== 'number' || typeof required !== 'number')) {
      throw new Error('The memory estimator did not supply the expected measurements');
    }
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
  } catch (error) {
    clearEstimate('ERROR', 'Assessment failed', error.message, 'negative');
    toast(error.message);
  } finally {
    for (const input of inputs) input.disabled = false;
    busy(button, false, 'Assessing…', 'Run assessment →');
  }
}
async function probe(event) {
  event.preventDefault();
  const button = byId('probe-button');
  let iterations;
  try {
    iterations = validNumber('iterations');
    if (!Number.isInteger(iterations)) throw new Error('Iterations must be a whole number');
  } catch (error) { clearProbe('Invalid input', error.message); toast(error.message); return; }
  byId('iterations').disabled = true;
  busy(button, true, 'Running…', 'Run CPU probe →');
  clearProbe('Measuring…', 'Waiting for the selected native CPU diagnostic to finish.');
  try {
    const data = await request('cpu-probe', {iterations: iterations});
    if (data.inference_benchmark !== false || data.iterations !== iterations ||
        !Number.isSafeInteger(data.elapsed_nanoseconds) || data.elapsed_nanoseconds < 0) {
      throw new Error('The CPU diagnostic returned inconsistent measurements');
    }
    // Raw JSON u64 checksums can lose bits in JavaScript's Number type.
    // A hex string preserves every bit without unsafe numeric conversion.
    const exactChecksum = typeof data.checksum_hex === 'string' &&
      /^[0-9a-f]{16}$/.test(data.checksum_hex) ? data.checksum_hex : null;
    put('probe-time', typeof data.elapsed_nanoseconds === 'number'
      ? (data.elapsed_nanoseconds / 1e6).toFixed(3) + ' ms' : 'Unavailable');
    put('probe-iterations', num(data.iterations));
    put('probe-checksum', exactChecksum ? '0x' + exactChecksum : 'Exact value unavailable');
    put('probe-visual-value', (data.elapsed_nanoseconds / 1e6).toFixed(3) + ' ms');
    put('probe-visual-detail', num(iterations) + ' integer iterations · actual local execution time · not AI inference');
    if (!exactChecksum) {
      toast('CPU measurement completed. Exact checksum requires a current NodeCaliper executable.');
    } else {
      toast('CPU diagnostic completed. Not an inference benchmark.');
    }
  } catch (error) {
    put('probe-time', 'Error');
    put('probe-iterations', '—');
    put('probe-checksum', '—');
    put('probe-visual-value', 'Measurement failed');
    put('probe-visual-detail', error.message);
    toast(error.message);
  } finally { byId('iterations').disabled = false; busy(button, false, 'Running…', 'Run CPU probe →'); }
}
async function inspectModel(event) {
  event.preventDefault();
  const path = byId('model-path').value.trim();
  if (!path || path.length > 1024) {
    clearModel('ERROR', 'A valid local path is required',
      'Enter an absolute path to a GGUF file that already exists on this computer.', 'negative');
    return;
  }
  const action = event.submitter?.dataset.modelAction || 'model-header';
  if (!['model-header', 'model-summary', 'model-validate'].includes(action)) {
    toast('Unsupported model inspection operation');
    return;
  }
  const buttons = document.querySelectorAll('#model-form button');
  for (const button of buttons) button.disabled = true;
  byId('model-path').disabled = true;
  clearModel('WORKING', 'Inspecting selected model…', 'Reading only the requested GGUF information on this computer.');
  try {
    const result = await request(action, {path});
    const lines = [];
    let summary;
    if (action === 'model-header' && result.kind === 'model_header') {
      summary = 'GGUF header read';
      lines.push('Format: GGUF v' + result.format_version);
      lines.push('Declared tensors: ' + result.tensor_count);
      lines.push('Metadata entries: ' + result.metadata_entry_count);
      lines.push('Parsed header bytes: ' + result.parsed_header_bytes);
    } else if (action === 'model-summary' && result.kind === 'model_metadata_summary') {
      summary = result.metadata_scan_complete ? 'Metadata summary complete' : 'Partial metadata summary';
      lines.push('Architecture: ' + (result.architecture ?? 'Not reported'));
      lines.push('File type code: ' + (result.file_type ?? 'Not reported'));
      lines.push('Metadata scanned: ' + result.metadata_entries_scanned + ' / ' + result.metadata_entries_declared);
      lines.push('Metadata scan complete: ' + (result.metadata_scan_complete === true ? 'Yes' : 'No'));
    } else if (action === 'model-validate' && result.kind === 'gguf_structure_validation') {
      if (result.structure_validated !== true || result.tensor_payloads_read !== false ||
          result.contents_validated !== false || result.runtime_compatibility_verified !== false) {
        throw new Error('GGUF validation returned inconsistent verification claims');
      }
      summary = 'GGUF structure validated';
      lines.push('Metadata scanned: ' + result.metadata_entries_scanned);
      lines.push('Tensor entries scanned: ' + result.tensor_entries_scanned);
      lines.push('Alignment: ' + result.alignment_bytes + ' bytes');
      lines.push('Tensor contents verified: No');
      lines.push('Runtime compatibility verified: No');
    } else {
      throw new Error('Unexpected model inspection result');
    }
    put('model-status', summary);
    put('model-description', 'Read-only local inspection. Model authenticity, weight integrity, runtime compatibility and actual inference are not verified.');
    put('model-output', lines.join('\n'));
    put('model-tag', 'REPORT READY');
    byId('model-tag').className = 'pill positive';
  } catch (error) {
    put('model-status', 'Model inspection failed');
    put('model-description', error.message);
    put('model-output', 'No verified model findings for this attempt.');
    put('model-tag', 'ERROR');
    byId('model-tag').className = 'pill negative';
    toast(error.message);
  } finally {
    for (const button of buttons) button.disabled = false;
    byId('model-path').disabled = false;
  }
}

byId('refresh').addEventListener('click', refresh);
byId('estimate-form').addEventListener('submit', estimate);
byId('probe-form').addEventListener('submit', probe);
byId('model-form').addEventListener('submit', inspectModel);
for (const id of ['model-gib', 'overhead', 'reserve']) {
  byId(id).addEventListener('input', () => clearEstimate('NOT RUN', 'Assessment pending',
    'Inputs changed. Run the estimator for these values.'));
}
byId('model-path').addEventListener('input', () => clearModel('NOT RUN', 'No model inspected',
  'The selected path changed. Inspect this file to see its findings.'));
byId('iterations').addEventListener('input', () => clearProbe('Not measured', 'Run the CPU probe for the changed iteration count.'));
const navLinks = Array.from(document.querySelectorAll('.nav-item'));
function setActiveNavigation(active) {
  for (const link of navLinks) {
    const selected = link === active;
    link.classList.toggle('active', selected);
    if (selected) link.setAttribute('aria-current', 'location');
    else link.removeAttribute('aria-current');
  }
  const crumb = document.querySelector('.breadcrumb strong');
  if (crumb && active) {
    const icon = active.querySelector('.nav-symbol')?.textContent || '';
    const label = active.textContent.trim();
    crumb.textContent = label.startsWith(icon) ? label.slice(icon.length).trim() : label;
  }
}
function syncNavigationToScroll() {
  // The sidebar stays fixed while the document scrolls. Select the most
  // recently reached section; do not leave Overview active throughout.
  const threshold = 115;
  let selected = navLinks[0];
  let selectedTop = -Infinity;
  for (const link of navLinks) {
    const targetId = link.getAttribute('href')?.slice(1);
    const target = targetId ? document.getElementById(targetId) : null;
    if (!target) continue;
    const top = target.getBoundingClientRect().top;
    if (top > threshold) continue;
    if (top > selectedTop + 1) {
      selectedTop = top;
      selected = link;
    } else if (Math.abs(top - selectedTop) <= 1 && link.classList.contains('active')) {
      // Estimate and Diagnostics share a row; preserve the explicitly selected tab.
      selected = link;
    }
  }
  if (selected) setActiveNavigation(selected);
}
let pendingNavigationFrame = false;
function scheduleNavigationSync() {
  if (pendingNavigationFrame) return;
  pendingNavigationFrame = true;
  window.requestAnimationFrame(() => {
    pendingNavigationFrame = false;
    syncNavigationToScroll();
  });
}
for (const link of navLinks) {
  link.addEventListener('click', () => {
    setActiveNavigation(link);
  });
}
window.addEventListener('scroll', scheduleNavigationSync, {passive: true});
window.addEventListener('resize', scheduleNavigationSync);
window.addEventListener('hashchange', () => {
  const active = navLinks.find(link => link.getAttribute('href') === location.hash);
  if (active) setActiveNavigation(active);
});
scheduleNavigationSync();
refresh().then(success => {
  if (success) byId('estimate-form').requestSubmit();
});
