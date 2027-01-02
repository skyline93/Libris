/**
 * A scripted OpenAI-compatible endpoint for the end-to-end tests.
 *
 * It answers the grounded pipeline deterministically so the assistant can be
 * exercised without a real model: embeddings separate texts by keyword, the
 * claim reply quotes the first passage it is shown, and the faithfulness
 * reply supports claim 0.
 */

import { createServer } from "node:http";

function embed(text) {
  const lower = text.toLowerCase();
  if (lower.includes("regression")) {
    return [1, 0, 0, 0];
  }
  if (lower.includes("unicorn")) {
    return [0, 0, 1, 0];
  }
  return [0, 1, 0, 0];
}

function chatReply(user) {
  // The claim request lists passages; the faithfulness request lists claims.
  if (user.includes("Passages:")) {
    const block = user.split("Passages:\n")[1] ?? "";
    const passageId = block.match(/^\[([^\]]+)\]/)?.[1] ?? "";
    const text = block.replace(/^\[[^\]]+\]\s*/, "").split("\n\n")[0] ?? "";
    const quote = text.split(/[.。]/)[0];
    return JSON.stringify({
      refused: false,
      reason: null,
      claims: [{ passage_id: passageId, quote, claim: `The passage opens with “${quote}”.` }],
    });
  }
  return JSON.stringify({ results: [{ index: 0, supported: true }] });
}

/** Start the mock on `port` and resolve once it listens. */
export function startMockLlm(port) {
  const server = createServer((request, response) => {
    let body = "";
    request.on("data", (chunk) => {
      body += chunk;
    });
    request.on("end", () => {
      const send = (value) => {
        response.writeHead(200, { "content-type": "application/json" });
        response.end(JSON.stringify(value));
      };
      if (request.url?.endsWith("/embeddings")) {
        const input = JSON.parse(body).input;
        send({
          model: "mock-embed",
          data: input.map((text, index) => ({ index, embedding: embed(text) })),
          usage: { prompt_tokens: 1 },
        });
        return;
      }
      if (request.url?.endsWith("/chat/completions")) {
        const messages = JSON.parse(body).messages;
        const user = messages.filter((message) => message.role === "user").pop()?.content ?? "";
        send({
          model: "mock-chat",
          choices: [{ message: { role: "assistant", content: chatReply(user) } }],
        });
        return;
      }
      response.writeHead(404);
      response.end();
    });
  });
  return new Promise((resolve) => {
    server.listen(port, "127.0.0.1", () => resolve(server));
  });
}
