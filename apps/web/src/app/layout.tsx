import type { Metadata } from "next";
import { Suspense } from "react";
import { AppShell } from "../components/app-shell";
import "./globals.css";
export const metadata: Metadata = {
  title: "StressLab · Portfolio risk",
  description:
    "Historical exposure analysis and deterministic portfolio stress testing.",
};
export default function RootLayout({
  children,
}: Readonly<{ children: React.ReactNode }>) {
  return (
    <html lang="en">
      <body><Suspense fallback={<p>Loading workspace…</p>}><AppShell>{children}</AppShell></Suspense></body>
    </html>
  );
}
