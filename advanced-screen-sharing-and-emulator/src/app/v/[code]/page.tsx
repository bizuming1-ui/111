import { notFound } from "next/navigation";
import Viewer from "@/components/Viewer";
import { findRoom } from "@/lib/rooms";

export const dynamic = "force-dynamic";

export async function generateMetadata({ params }: { params: Promise<{ code: string }> }) {
  const { code } = await params;
  const row = await findRoom(code);
  return { title: row ? `${row.title} · 正在共享` : "房间不存在" };
}

export default async function ViewPage({ params }: { params: Promise<{ code: string }> }) {
  const { code } = await params;
  const row = await findRoom(code);
  if (!row) notFound();
  return (
    <main>
      <Viewer code={row.code} title={row.title} mode={row.mode} ended={!!row.endedAt} />
    </main>
  );
}
