import { ExplorerDetail } from "../../../components/explorer-pages";
export default async function Page({ params }: { params: Promise<{ market: string }> }) {
  const { market } = await params;
  return <ExplorerDetail kind="market" id={ market } />;
}
