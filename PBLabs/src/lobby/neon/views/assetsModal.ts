import { openAssetDownload, type AssetDownloadOptions } from "../../../cache/assetDownload.ts";

export function openNeonAssetDownload(host: HTMLElement, opts?: AssetDownloadOptions): () => void {
  return openAssetDownload(host, opts);
}
