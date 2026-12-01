import { useEffect, useRef } from "react";
import { mountLogo } from "./logo3d.js";

export default function Logo3D() {
  const canvas = useRef(null);
  useEffect(() => mountLogo(canvas.current), []);
  return <canvas id="logo3d" ref={canvas} aria-hidden="true"></canvas>;
}
