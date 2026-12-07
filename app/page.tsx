"use client";
import { LoxiApp } from "./loxi-app";
// LOXI40/41 must explicitly install a trusted host in this composition root.
// No default transport, fetch, extension messages or fixture.
export default function Page() { return <LoxiApp host={null} />; }
