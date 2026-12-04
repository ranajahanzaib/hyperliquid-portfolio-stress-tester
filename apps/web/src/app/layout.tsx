import type { Metadata } from "next";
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
      <body>{children}</body>
    </html>
  );
}
