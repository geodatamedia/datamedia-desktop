import { VideoCameraOutlined } from "@ant-design/icons";
import { useEffect, useState, type CSSProperties } from "react";

export default function Poster({
  src,
  alt = "",
  width = 120,
  height = 168,
  fluid = false,
  shadow = false,
  radius = 12,
}: {
  src: string;
  alt?: string;
  width?: number;
  height?: number;
  fluid?: boolean;
  shadow?: boolean;
  radius?: number;
}) {
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    setFailed(false);
  }, [src]);

  const frameStyle: CSSProperties = {
    width: fluid ? "100%" : width,
    height: fluid ? "100%" : height,
    borderRadius: fluid ? 0 : radius,
    background: "linear-gradient(155deg, var(--dm-surface-elevated) 0%, var(--dm-surface) 100%)",
    border: fluid ? "none" : "1px solid var(--dm-border-strong)",
    boxShadow: shadow ? "var(--dm-shadow-poster)" : undefined,
    display: "grid",
    placeItems: "center",
    flex: "none",
    overflow: "hidden",
  };

  if (!src || failed) {
    return (
      <span style={frameStyle} aria-hidden="true">
        <VideoCameraOutlined style={{ fontSize: fluid ? 28 : Math.max(18, Math.round(width * 0.22)), color: "var(--dm-text-muted)" }} />
      </span>
    );
  }

  return (
    <img
      src={src}
      alt={alt}
      loading="lazy"
      referrerPolicy="no-referrer"
      onError={() => setFailed(true)}
      style={{
        ...frameStyle,
        display: "block",
        objectFit: "cover",
      }}
    />
  );
}
