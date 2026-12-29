import type { Metadata } from "next";
import "./globals.css";

export const metadata: Metadata = {
  title: "Numera Gen Studio",
  description: "Local AI media router and live preview studio",
};

export default function RootLayout({
  children,
}: Readonly<{
  children: React.ReactNode;
}>) {
  return (
    <html lang="en" data-theme="dark" suppressHydrationWarning>
      <head>
        <link rel="icon" href="/__NUMERA_BASE__/logo.png" type="image/png" />
        <link rel="stylesheet" href="/__NUMERA_BASE__/font.css" />
      </head>
      <body className="min-h-screen antialiased">{children}</body>
    </html>
  );
}
