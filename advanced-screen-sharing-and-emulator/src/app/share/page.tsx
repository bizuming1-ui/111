import HostConsole from "@/components/HostConsole";

export const metadata = { title: "共享屏幕 · ScreenBeam" };

export default function SharePage() {
  return (
    <main className="min-h-screen">
      <div className="mx-auto max-w-6xl px-5 pt-6"><a href="/" className="text-xs text-slate-500 hover:text-cyan-300">← ScreenBeam</a></div>
      <HostConsole />
    </main>
  );
}
