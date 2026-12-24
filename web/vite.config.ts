import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [react()],
  server: {
    // Must match HERMES_PUBLIC_ORIGIN, or the API refuses every change as cross-site.
    host: "localhost",
    port: 5173,
    strictPort: true,
    // Same address for page and API, as in production, so the session cookie just works.
    proxy: { "/api": process.env.HERMES_API_URL ?? "http://127.0.0.1:8080" },
  },
});
