/* The repo files (core `mc`, layers v12 - v15, the restored Aurora HD pack) travel INSIDE this page: the simulator needs no GitHub to run the game. */
import auroraUrl from '../repo/v12/packs/aurora.mkp?url';

const texts = import.meta.glob(['../repo/**/*', '!../repo/v12/packs/*', '!../repo/**/*.py'], {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

export interface MirrorData {
  texts: Record<string, string>;
  bins: Record<string, ArrayBuffer>;
}

export async function buildMirror(): Promise<MirrorData> {
  const t: Record<string, string> = {};
  for (const [k, v] of Object.entries(texts)) t[k.replace('../repo/', '')] = v;
  const bins: Record<string, ArrayBuffer> = {};
  try {
    bins['v12/packs/aurora.mkp'] = await (await fetch(auroraUrl)).arrayBuffer();
  } catch {
    /* the loader then re-bakes / falls back to the v9 materials by itself */
  }
  return { texts: t, bins };
}
