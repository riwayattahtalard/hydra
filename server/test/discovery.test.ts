import { createSocket } from "node:dgram";
import { once } from "node:events";
import test from "node:test";
import assert from "node:assert/strict";
import { answerDiscovery, canBeFound, isHome, QUESTION } from "../src/discovery.ts";

test("a server says where it listens, to the right question only", async () => {
  const server = answerDiscovery({ port: 3123, id: "abc123", listenOn: 0, address: "127.0.0.1" });
  await once(server, "listening");
  const app = createSocket("udp4");
  const answers: string[] = [];
  app.on("message", (message) => answers.push(message.toString()));
  const ask = (text: string) => app.send(text, server.address().port, "127.0.0.1");
  ask("something else?");
  ask(`${QUESTION} `);
  ask(QUESTION);
  await once(app, "message");
  await new Promise((resolve) => setTimeout(resolve, 100));
  assert.equal(answers.length, 1);
  const { host, ...rest } = JSON.parse(answers[0]!);
  assert.deepEqual(rest, { name: "marelle-server", id: "abc123", port: 3123 });
  assert.equal(typeof host, "string");
  // A flood gets a few answers, not one each
  for (let i = 0; i < 200; i++) ask(QUESTION);
  await new Promise((resolve) => setTimeout(resolve, 300));
  assert.ok(answers.length < 62, `${answers.length} answers`);
  app.close();
  server.close();
});

test("only the home network is answered, by a server it can reach", () => {
  for (const address of ["192.168.1.20", "10.1.2.3", "172.20.0.4", "100.101.102.103", "127.0.0.1"]) assert.ok(isHome(address), address);
  for (const address of ["8.8.8.8", "172.32.0.1", "100.128.0.1", "::1"]) assert.ok(!isHome(address), address);
  assert.ok(canBeFound("0.0.0.0"));
  assert.ok(!canBeFound("127.0.0.1"));
});
