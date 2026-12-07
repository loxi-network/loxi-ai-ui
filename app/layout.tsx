import type { ReactNode } from "react";
import "./globals.css";
export const metadata = { title: "Loxi AI", description: "Misiones de IA con control del usuario" };
export default function RootLayout({ children }: { children: ReactNode }) {
  return <html lang="es"><body>{children}</body></html>;
}
