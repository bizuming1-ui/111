import JoinApp from "@/components/JoinApp";

export default async function JoinPage({ params }: { params: Promise<{ id: string }> }) {
  const { id } = await params;
  return <JoinApp id={id} />;
}
