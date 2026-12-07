export const dynamic = "force-dynamic";

/**
 * ICE servers for WebRTC. STUN is enough for LAN / most home networks.
 * Set TURN_URL (comma separated), TURN_USERNAME and TURN_CREDENTIAL on the
 * server to add a relay for strict cellular/enterprise NATs.
 */
export async function GET() {
  const iceServers: { urls: string | string[]; username?: string; credential?: string }[] = [
    { urls: ["stun:stun.l.google.com:19302", "stun:stun.cloudflare.com:3478"] },
  ];
  const turn = process.env.TURN_URL;
  if (turn) {
    iceServers.push({
      urls: turn.split(",").map((u) => u.trim()).filter(Boolean),
      username: process.env.TURN_USERNAME,
      credential: process.env.TURN_CREDENTIAL,
    });
  }
  return Response.json({ iceServers, relay: Boolean(turn) }, { headers: { "Cache-Control": "no-store" } });
}
