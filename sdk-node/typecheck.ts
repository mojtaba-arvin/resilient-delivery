import {
  createResilientClient,
  type ResilientClientOptions,
  type ResilientFetch,
} from "resilient-delivery-node-sdk";

const options: ResilientClientOptions = {
  primaryOrigin: new URL("https://api.example.test"),
  fallbackOrigins: ["https://backup.example.test"],
  maxAttempts: 2,
  timeoutMs: 750,
  fetch: async (_input, _init) => new Response("ok", { status: 200 }),
};

const client: ResilientFetch = createResilientClient(options);
const response: Promise<Response> = client("/v1/items", {
  method: "GET",
  headers: { accept: "application/json" },
});
void response;
