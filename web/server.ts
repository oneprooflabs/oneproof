// The connection to the backend.
import type { ConvexClient as Client } from "convex/browser";
import type { AnyApi, FunctionArgs, FunctionReference, FunctionReturnType } from "convex/server";
import type { api } from "../convex/_generated/api";

/** What /convex.js, the client's own bundle, leaves on the page. */
declare const convex: { ConvexClient: typeof Client; anyApi: AnyApi };

/** The functions in convex/game.ts, so a change there that breaks a page fails the check. */
export const game = convex.anyApi.game as unknown as typeof api.game;
export const server = new convex.ConvexClient(document.body.dataset.convex!);

export type View = FunctionReturnType<typeof game.view>;
export type Wallet = NonNullable<FunctionReturnType<typeof game.me>>;

/** Run a mutation. The server's own refusals are written for the player. */
export async function call<Mutation extends FunctionReference<"mutation">>(
  mutation: Mutation, args: FunctionArgs<Mutation>,
): Promise<FunctionReturnType<Mutation>> {
  if (!server.connectionState().isWebSocketConnected) {
    throw new Error("Can’t reach the server. It may be down, so try again in a few minutes.");
  }
  try {
    return await server.mutation(mutation, args);
  } catch (error) {
    const { data } = error as { data?: unknown };
    throw new Error(typeof data === "string" ? data : "That didn’t work. Try again.");
  }
}
