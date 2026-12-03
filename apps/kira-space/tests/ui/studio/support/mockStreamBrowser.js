// A plain-JS file read with `fs.readFileSync`, not `import`, never meets that compiler. Requests
// are JSON text.
(init) => {
  var CONNECTING = 0;
  var OPEN = 1;
  var CLOSED = 3;

  function defineHandlerProperty(target, type) {
    var current = null;
    Object.defineProperty(target, `on${type}`, {
      get: () => current,
      set: (fn) => {
        if (current) target.removeEventListener(type, current);
        current = typeof fn === 'function' ? fn : null;
        if (current) target.addEventListener(type, current);
      },
      configurable: true,
      enumerable: true,
    });
  }

  function createMockStreamSocket() {
    var socket = Object.assign(new EventTarget(), {
      readyState: CONNECTING,
      binaryType: 'arraybuffer',
      send: (value) => {
        onSend(String(value));
      },
      close: () => {
        socket.readyState = CLOSED;
        socket.dispatchEvent(new Event('close'));
      },
    });
    ['open', 'message', 'close', 'error'].forEach((type) => {
      defineHandlerProperty(socket, type);
    });
    return socket;
  }

  function fromBase64(base64) {
    var binary = atob(base64);
    var bytes = new Uint8Array(binary.length);
    var i;
    for (i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i);
    return bytes;
  }

  // Decoded once per template frame (not per request) — `patchedCopy` below clones it fresh for
  // every request, since each one needs a different id burned into the same `idOffset`.
  function decodeTemplate(frame) {
    return { bytes: fromBase64(frame.base64), idOffset: frame.idOffset };
  }

  function patchedCopy(template, id) {
    var copy = template.bytes.slice();
    new DataView(copy.buffer).setInt32(template.idOffset, id, true);
    return copy.buffer;
  }

  // opId/tabId are renderer-generated per request and must not gate the match — mirrors
  // mockPort.ts's own matchKey exactly.
  function matchKey(op, payload) {
    var rest;
    if (payload && typeof payload === 'object') {
      rest = Object.assign({}, payload);
      // JSON.stringify below drops undefined-valued keys same as it would a missing key, so
      // this keeps matchKey's own normalisation without the `delete` operator's deopt.
      rest.opId = undefined;
      rest.tabId = undefined;
      if (rest.refresh === false) rest.refresh = undefined;
      return `${op}:${JSON.stringify(rest)}`;
    }
    return `${op}:${JSON.stringify(payload)}`;
  }

  var pingTemplate = decodeTemplate(init.ping);
  var missTemplates = {};
  Object.keys(init.miss).forEach((op) => {
    missTemplates[op] = decodeTemplate(init.miss[op]);
  });

  var byKey = new Map();
  init.snapshots.forEach((snap) => {
    var key = matchKey(snap.op, snap.payload);
    var group = byKey.get(key) || [];
    group.push(Object.assign({}, snap, { template: decodeTemplate(snap.frame) }));
    byKey.set(key, group);
  });
  var cursors = new Map();
  var seen = [];
  var held = [];
  var socket;

  function onSend(raw) {
    var req = JSON.parse(raw);
    seen.push({
      op: req.op,
      payload: req.payload,
      opId: req.payload && typeof req.payload === 'object' ? req.payload.opId : undefined,
    });
    function respond(buf) {
      socket.dispatchEvent(new MessageEvent('message', { data: buf }));
    }
    if (req.op === 'ping') {
      respond(patchedCopy(pingTemplate, req.id));
      return;
    }
    var key = matchKey(req.op, req.payload);
    var group = byKey.get(key);
    var miss;
    if (!group) {
      miss = missTemplates[req.op];
      if (miss) respond(patchedCopy(miss, req.id));
      return;
    }
    var at = cursors.get(key) || 0;
    cursors.set(key, at + 1);
    var snap = group[Math.min(at, group.length - 1)];
    var replied = false;
    function reply() {
      if (replied) return;
      replied = true;
      respond(patchedCopy(snap.template, req.id));
    }
    // The timeout is a safety net: a missing cancel then fails on the spec's log assertion, not a
    // hang.
    if (snap.untilCancel) {
      held.push(reply);
      setTimeout(reply, 10000);
      return;
    }
    // Frontend-only (types.ts's PortSnapshot.delayMs) — see mockPort.ts's own comment.
    if (snap.delayMs) setTimeout(reply, snap.delayMs);
    else reply();
  }

  var g = globalThis;
  g._wails = g._wails || {};
  g._wails.streamFactory = () => {
    socket = createMockStreamSocket();
    queueMicrotask(() => {
      socket.readyState = OPEN;
      socket.dispatchEvent(new Event('open'));
    });
    return socket;
  };
  g.__kiraStreamSeen = seen;
  g.__kiraPushFrame = (base64) => {
    socket.dispatchEvent(new MessageEvent('message', { data: fromBase64(base64).buffer }));
  };
  g.__kiraReleaseCancelled = () => {
    held.splice(0).forEach((reply) => {
      reply();
    });
  };
};
