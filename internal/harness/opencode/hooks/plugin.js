// Kira agent hook plugin for OpenCode. Reports session activity to Kira over a unix socket.
// Every handler swallows its errors. Only a turn end and a compaction wait on Kira, bounded, for text to hand the agent: a hook must not slow or break the agent.
// Event names are assumptions pending a model-backed probe (P449, U12).
export const KiraHooks = async ({ client } = {}) => {
  const sock = process.env.KIRA_AGENT_HOOK_SOCKET;
  const token = process.env.KIRA_AGENT_HOOK_TOKEN;
  const terminal = process.env.KIRA_TERMINAL_ID;
  if (!sock || !token || !terminal) return {};
  const seenMessages = new Set();
  // Posts one event. With wait, resolves to the answer text Kira sends back ("" for none); an
  // answer is bounded so a slow desktop never holds the agent.
  const post = (body, wait) => {
    try {
      const sent = fetch('http://kira/hook', {
        unix: sock,
        method: 'POST',
        headers: {
          authorization: `Bearer ${token}`,
          'content-type': 'application/json',
          'x-kira-terminal': terminal,
        },
        body: JSON.stringify(body),
        signal: AbortSignal.timeout(wait ? 3000 : 2000),
      });
      if (!wait) {
        sent.catch(() => {});
        return Promise.resolve('');
      }
      return sent
        .then((res) => res.json())
        .then((out) => (out && typeof out.text === 'string' ? out.text : ''))
        .catch(() => '');
    } catch {
      return Promise.resolve('');
    }
  };
  const sessionOf = (props) =>
    (props && (props.sessionID || (props.info && (props.info.sessionID || props.info.id)))) || '';
  return {
    // Adds Kira's reminder to the compaction prompt, so the summary carries it. A version without
    // this hook never calls it.
    'experimental.session.compacting': async (input, output) => {
      try {
        const text = await post({ type: 'session.compacting', sessionID: sessionOf(input) }, true);
        if (text) output.context.push(text);
      } catch {}
    },
    event: async ({ event }) => {
      try {
        const props = event.properties || {};
        switch (event.type) {
          case 'session.idle': {
            // A turn end Kira answers continues the session with the answer as its next prompt; Kira
            // answers only with the owner's stop setting on.
            const sessionID = sessionOf(props);
            const text = await post({ type: event.type, sessionID }, true);
            if (text && client) {
              await client.session.prompt({
                path: { id: sessionID },
                body: { parts: [{ type: 'text', text }] },
              });
            }
            break;
          }
          case 'session.created':
          case 'session.deleted':
            post({ type: event.type, sessionID: sessionOf(props) });
            break;
          case 'permission.updated':
            post({
              type: event.type,
              sessionID: sessionOf(props),
              message: String(props.title || ''),
            });
            break;
          case 'message.updated': {
            const info = props.info || {};
            if (info.role !== 'user' || !info.id || seenMessages.has(info.id)) break;
            seenMessages.add(info.id);
            post({ type: event.type, sessionID: sessionOf(props) });
            break;
          }
        }
      } catch {}
    },
    'tool.execute.before': async (input) => {
      try {
        post({
          type: 'tool.execute.before',
          sessionID: input.sessionID || '',
          tool: input.tool || '',
        });
      } catch {}
    },
    'tool.execute.after': async (input) => {
      try {
        post({
          type: 'tool.execute.after',
          sessionID: input.sessionID || '',
          tool: input.tool || '',
        });
      } catch {}
    },
  };
};
