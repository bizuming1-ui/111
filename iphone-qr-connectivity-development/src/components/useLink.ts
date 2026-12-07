"use client";

import { useSyncExternalStore } from "react";
import type { PairLink, PeerState } from "@/lib/peer";

const IDLE: PeerState = {
  role: "host",
  phase: "idle",
  error: null,
  peerLabel: null,
  joinUrl: null,
  expiresAt: null,
  engine: null,
  sas: null,
  chat: [],
  transfers: [],
  rttMs: null,
  route: null,
  relayAvailable: false,
};

const noopSubscribe = () => () => {};
const getIdle = () => IDLE;

export function useLinkState(link: PairLink | null): PeerState {
  return useSyncExternalStore(link ? link.subscribe : noopSubscribe, link ? link.getSnapshot : getIdle, getIdle);
}
