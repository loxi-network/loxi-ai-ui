// Static presentation only. No server API, remote font, or external asset.
export default {
  output: 'export',
  images: { unoptimized: true },
  poweredByHeader: false,
  // Bound local build concurrency; no runtime service is generated.
  experimental: { cpus: 1 }
};
