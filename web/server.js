// The connection to the backend.

const { ConvexClient, anyApi } = globalThis.convex;
export const { game } = anyApi;
export const server = new ConvexClient(document.body.dataset.convex);

/** Run a mutation. The server's own refusals are written for the player. */
export async function call(mutation, args) {
  if (!server.connectionState().isWebSocketConnected) {
    throw new Error("Can’t reach the server. Check your connection and try again.");
  }
  try {
    return await server.mutation(mutation, args);
  } catch (error) {
    throw new Error(typeof error.data === "string" ? error.data : "That didn’t work. Try again.");
  }
}
