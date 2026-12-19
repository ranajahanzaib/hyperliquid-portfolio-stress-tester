import { ExplorerDetail } from "../../../components/explorer-pages";
export default async function Page({ params }: { params: Promise<{ address: string }> }) {
  const { address } = await params;
  return <ExplorerDetail kind="account" id={ address } />;
}
